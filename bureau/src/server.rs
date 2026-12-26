//! Serveur HTTPS local (section 5 de la conception) : état, inventaire, dépôt.

use crate::pairing::same_token;
use crate::state::Shared;
use crate::store::{safe_name, sha256_hex, Outcome, Source, Store};
use axum::body::Body;
use axum::extract::{Path, Query, Request, State};
use axum::http::{HeaderMap, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, put};
use axum::{Json, Router};
use futures_util::StreamExt;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::io::Write;
use std::sync::{Arc, RwLock};

#[derive(Clone)]
pub struct Ctx {
    pub store: Store,
    /// Jeton attendu (changé quand on rejumelle).
    pub token: Arc<RwLock<String>>,
    pub nom: Arc<RwLock<String>>,
    pub shared: Arc<Shared>,
    /// Heure du réveil quotidien (« 03:00 »), si programmé.
    pub wake: Arc<RwLock<Option<String>>>,
}

pub fn router(ctx: Ctx) -> Router {
    Router::new()
        .route("/v1/etat", get(etat))
        .route("/v1/inventaire/{source}", get(inventaire))
        .route("/v1/fichier/{source}/{nom}", get(fichier))
        .route("/v1/photos", get(photos_list))
        .route("/v1/photos/{nom}", put(photo_put))
        .route("/v1/stats/{source}", get(stats))
        .route("/v1/depot/{source}/{nom}", put(depot))
        .route("/v1/calendrier/modifs", get(calendrier_modifs))
        .route_layer(middleware::from_fn_with_state(ctx.clone(), auth))
        .with_state(ctx)
}

fn err(code: StatusCode, msg: &str) -> Response {
    (code, Json(json!({ "erreur": msg }))).into_response()
}

/// Seul le téléphone jumelé (qui connaît le jeton) peut parler à l'ordinateur.
async fn auth(State(ctx): State<Ctx>, req: Request, next: Next) -> Response {
    let given = req.headers().get("authorization").and_then(|v| v.to_str().ok()).and_then(|v| v.strip_prefix("Bearer ")).unwrap_or("");
    let ok = same_token(given, &ctx.token.read().unwrap());
    if !ok {
        return err(StatusCode::UNAUTHORIZED, "Téléphone non jumelé : scanne à nouveau le QR code de l'ordinateur.");
    }
    ctx.shared.update(|s| s.phone_seen = Some(chrono::Local::now()));
    next.run(req).await
}

async fn etat(State(ctx): State<Ctx>) -> Json<serde_json::Value> {
    let mut derniers = serde_json::Map::new();
    for s in Source::ALL {
        if let Some(p) = ctx.store.latest(s) {
            let date = std::fs::metadata(&p).and_then(|m| m.modified()).ok().map(|t| chrono::DateTime::<chrono::Local>::from(t).to_rfc3339());
            derniers.insert(s.id().into(), json!({ "nom": p.file_name().map(|n| n.to_string_lossy()), "date": date }));
        }
    }
    Json(json!({
        "nom": *ctx.nom.read().unwrap(),
        "version": env!("CARGO_PKG_VERSION"),
        "os": std::env::consts::OS,
        "espaceLibre": fs4::available_space(ctx.store.root()).ok(),
        "derniersDepots": derniers,
        "reveilProgramme": *ctx.wake.read().unwrap(),
        "wolPossible": false,
    }))
}

async fn inventaire(State(ctx): State<Ctx>, Path(source): Path<String>) -> Response {
    let Some(s) = Source::from_id(&source) else { return err(StatusCode::NOT_FOUND, "Appli inconnue") };
    let store = ctx.store.clone();
    let inv = tokio::task::spawn_blocking(move || store.inventory(s)).await.unwrap_or_default();
    Json(inv).into_response()
}

/// Une sauvegarde gardée sur l'ordinateur, renvoyée au téléphone (s'il l'a perdue).
async fn fichier(State(ctx): State<Ctx>, Path((source, nom)): Path<(String, String)>) -> Response {
    let Some(s) = Source::from_id(&source) else { return err(StatusCode::NOT_FOUND, "Appli inconnue") };
    let Some(name) = safe_name(&nom) else { return err(StatusCode::BAD_REQUEST, "Nom de fichier refusé") };
    let store = ctx.store.clone();
    let found = tokio::task::spawn_blocking(move || {
        let p = store.files(s).into_iter().find(|p| p.file_name().is_some_and(|f| f.to_string_lossy() == name))?;
        let data = std::fs::read(&p).ok()?;
        Some((sha256_hex(&data), data))
    }).await.ok().flatten();
    match found {
        Some((sha, data)) => {
            ctx.shared.log(format!("{} : sauvegarde renvoyée au téléphone ({nom})", s.label()));
            ([("content-type", "application/octet-stream".to_string()), ("x-sha256", sha)], data).into_response()
        }
        None => err(StatusCode::NOT_FOUND, "Cette sauvegarde n'est pas sur l'ordinateur"),
    }
}

/// Rendez-vous ajoutés, modifiés ou supprimés sur l'ordinateur, chiffrés pour Calendrimoi (204 : rien à prendre).
/// Le téléphone les passe à Calendrimoi ; sa sauvegarde suivante dit lesquels sont faits.
async fn calendrier_modifs(State(ctx): State<Ctx>) -> Response {
    let nom = ctx.nom.read().unwrap().clone();
    match tokio::task::spawn_blocking(move || crate::calendar::outgoing(&nom)).await.ok().flatten() {
        Some(blob) => ([("content-type", "application/octet-stream")], blob).into_response(),
        None => StatusCode::NO_CONTENT.into_response(),
    }
}

/// Les photos déjà reçues (noms d'origine), pour que le téléphone n'envoie que les nouvelles.
async fn photos_list(State(ctx): State<Ctx>) -> Response {
    let dir = ctx.store.photos_dir();
    let list = tokio::task::spawn_blocking(move || crate::photos::list(&dir)).await.unwrap_or_default();
    Json(list).into_response()
}

#[derive(serde::Deserialize)]
struct PhotoQuery {
    /// AAAA-MM-JJ : jour de la prise de vue (pour le rangement)
    date: Option<String>,
    /// « 1 » : renvoi demandé sur le téléphone, remplace la copie déjà là
    remplacer: Option<String>,
}

/// Une photo (ou vidéo) chiffrée par le téléphone. Refusée si elle n'est pas chiffrée.
async fn photo_put(State(ctx): State<Ctx>, Path(nom): Path<String>, Query(q): Query<PhotoQuery>, headers: HeaderMap, body: Body) -> Response {
    let Some(name) = safe_name(&nom) else { return err(StatusCode::BAD_REQUEST, "Nom de fichier refusé") };
    let Some(expected) = headers.get("x-sha256").and_then(|v| v.to_str().ok()).map(str::to_lowercase) else {
        return err(StatusCode::BAD_REQUEST, "Empreinte manquante");
    };
    let day = q.date.as_deref().and_then(|d| chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").ok()).unwrap_or_else(|| chrono::Local::now().date_naive());
    let dir = ctx.store.photos_dir().join(crate::photos::month_dir(day));
    if let Err(e) = std::fs::create_dir_all(&dir) {
        return err(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string());
    }
    let stored = format!("{name}{}", crate::photos::SUFFIX);
    let target = dir.join(&stored);
    if target.exists() && q.remplacer.as_deref() != Some("1") {
        // Déjà reçue (le téléphone a été réinstallé) : rien à faire
        drop(body);
        return (StatusCode::OK, Json(json!({ "nom": name, "resultat": "déjà présent" }))).into_response();
    }
    let part = dir.join(format!(".{stored}.{}.part", unique()));
    let mut file = match std::fs::File::create(&part) {
        Ok(f) => f,
        Err(e) => return err(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
    };
    let mut hasher = Sha256::new();
    let mut head: Vec<u8> = Vec::new();
    let mut stream = body.into_data_stream();
    let fail = |code: StatusCode, msg: &str| {
        let _ = std::fs::remove_file(&part);
        err(code, msg)
    };
    while let Some(chunk) = stream.next().await {
        let Ok(chunk) = chunk else { return fail(StatusCode::BAD_REQUEST, "envoi interrompu") };
        if head.len() < crate::photos::HEADER {
            head.extend_from_slice(&chunk[..chunk.len().min(crate::photos::HEADER - head.len())]);
        }
        hasher.update(&chunk);
        if let Err(e) = file.write_all(&chunk) {
            return if is_disk_full(&e) { fail(StatusCode::INSUFFICIENT_STORAGE, "Disque de l'ordinateur plein") } else { fail(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()) };
        }
    }
    if let Err(e) = file.sync_all() {
        return fail(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string());
    }
    drop(file);
    if hex::encode(hasher.finalize()) != expected {
        return fail(StatusCode::BAD_REQUEST, "fichier abîmé pendant l'envoi (empreinte différente) : il sera renvoyé");
    }
    if crate::photos::header(&head).is_err() {
        return fail(StatusCode::UNPROCESSABLE_ENTITY, "photo non chiffrée : refusée (mets à jour DomoTech sur le téléphone)");
    }
    if let Err(e) = std::fs::rename(&part, &target) {
        return fail(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string());
    }
    ctx.shared.photo_received();
    (StatusCode::CREATED, Json(json!({ "nom": name, "resultat": "reçu" }))).into_response()
}

#[derive(serde::Deserialize)]
struct StatsQuery {
    /// day, week, month, year
    periode: Option<String>,
    /// AAAA-MM-JJ : un jour de la période voulue (aujourd'hui par défaut)
    date: Option<String>,
    /// NutriFood : « oui » pour compter les journées incomplètes dans les moyennes
    incompletes: Option<String>,
}

/// Statistiques d'une appli pour une période, calculées comme dans la fenêtre de l'ordinateur.
async fn stats(State(ctx): State<Ctx>, Path(source): Path<String>, Query(q): Query<StatsQuery>) -> Response {
    use crate::stats::Period;
    let Some(src) = Source::from_id(&source) else { return err(StatusCode::NOT_FOUND, "Appli inconnue") };
    let today = chrono::Local::now().date_naive();
    let period = q.periode.as_deref().and_then(Period::from_id).unwrap_or(Period::Week);
    let anchor = q.date.as_deref().and_then(|d| chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").ok()).unwrap_or(today).min(today);
    let keep_partial = q.incompletes.as_deref() == Some("oui");
    let store = ctx.store.clone();
    let result = tokio::task::spawn_blocking(move || crate::datasets::latest(&store, src).map(|(data, file)| (crate::datasets::report(&data, period, anchor, today, keep_partial), file))).await;
    match result {
        Ok(Ok((report, file))) => {
            let (from, to) = period.range(anchor);
            Json(json!({
                "appli": src.id(),
                "fichier": file,
                "periode": period,
                "date": anchor,
                "du": from,
                "au": to,
                "titre": period.title(from, to),
                "precedent": period.previous_label(),
                "aujourdhui": today,
                "rapport": report,
            }))
            .into_response()
        }
        Ok(Err(why)) => {
            let code = match why {
                crate::datasets::Unavailable::NoBackup => StatusCode::NOT_FOUND,
                crate::datasets::Unavailable::NeedPassword => StatusCode::LOCKED,
                crate::datasets::Unavailable::Failed(_) => StatusCode::UNPROCESSABLE_ENTITY,
            };
            err(code, &why.message(src))
        }
        Err(_) => err(StatusCode::INTERNAL_SERVER_ERROR, "Calcul interrompu"),
    }
}

/// Nom à soi pour chaque réception : deux envois du même fichier en même temps ne se mélangent pas.
fn unique() -> String {
    let mut b = [0u8; 4];
    rand::fill(&mut b);
    hex::encode(b)
}

fn is_disk_full(e: &std::io::Error) -> bool {
    matches!(e.raw_os_error(), Some(28) | Some(112)) || e.kind() == std::io::ErrorKind::StorageFull
}

async fn depot(State(ctx): State<Ctx>, Path((source, nom)): Path<(String, String)>, headers: HeaderMap, body: Body) -> Response {
    let Some(src) = Source::from_id(&source) else { return err(StatusCode::NOT_FOUND, "Appli inconnue") };
    let Some(name) = safe_name(&nom) else { return err(StatusCode::BAD_REQUEST, "Nom de fichier refusé") };
    let expected = headers.get("x-sha256").and_then(|v| v.to_str().ok()).map(|s| s.trim().to_lowercase());
    let Some(expected) = expected.filter(|s| s.len() == 64) else { return err(StatusCode::BAD_REQUEST, "En-tête X-SHA256 manquant") };
    let dir = ctx.store.dir_for(src, &name);
    if let Err(e) = std::fs::create_dir_all(&dir) {
        return err(StatusCode::INTERNAL_SERVER_ERROR, &format!("Impossible de créer le dossier : {e}"));
    }
    // Assez de place ?
    let length = headers.get("content-length").and_then(|v| v.to_str().ok()).and_then(|v| v.parse::<u64>().ok());
    if let (Some(len), Ok(free)) = (length, fs4::available_space(&dir))
        && len + 50 * 1024 * 1024 > free {
            ctx.shared.log(format!("{} : disque plein, {name} refusé", src.label()));
            return err(StatusCode::INSUFFICIENT_STORAGE, "Disque de l'ordinateur plein");
        }

    // L'ordinateur ne s'endort pas pendant la réception
    let _awake = keepawake::Builder::default().idle(true).reason("Réception d'une sauvegarde").app_name("DomoTech").create().ok();
    ctx.shared.update(|s| s.receiving = Some(format!("{} : {name}", src.label())));
    let result = receive(&ctx, src, &name, &dir, &expected, body).await;
    ctx.shared.update(|s| s.receiving = None);

    match result {
        Ok(out) => {
            let stored = out.path().file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let (code, word) = match &out {
                Outcome::Created(_) => (StatusCode::CREATED, "reçu"),
                Outcome::AlreadyThere(_) => (StatusCode::OK, "déjà présent"),
                Outcome::Renamed(_) => (StatusCode::CONFLICT, "gardé sous un autre nom"),
                Outcome::Replaced(_) => (StatusCode::OK, "remplacé (version plus récente)"),
            };
            if !matches!(out, Outcome::AlreadyThere(_)) {
                ctx.shared.received(src, &stored);
                ctx.shared.log(format!("{} : {stored} {word}", src.label()));
            }
            (code, Json(json!({ "nom": stored, "resultat": word }))).into_response()
        }
        Err((code, msg)) => {
            ctx.shared.log(format!("{} : {name} refusé ({msg})", src.label()));
            err(code, &msg)
        }
    }
}

async fn receive(ctx: &Ctx, src: Source, name: &str, dir: &std::path::Path, expected: &str, body: Body) -> Result<Outcome, (StatusCode, String)> {
    let part = dir.join(format!(".{name}.{}.part", unique()));
    let cleanup = |p: &std::path::Path| {
        let _ = std::fs::remove_file(p);
    };
    let mut file = std::fs::File::create(&part).map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let mut hasher = Sha256::new();
    let mut head: Vec<u8> = Vec::new();
    let mut stream = body.into_data_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = match chunk {
            Ok(c) => c,
            Err(_) => {
                cleanup(&part);
                return Err((StatusCode::BAD_REQUEST, "envoi interrompu".into()));
            }
        };
        if head.len() < 4096 {
            head.extend_from_slice(&chunk[..chunk.len().min(4096 - head.len())]);
        }
        hasher.update(&chunk);
        if let Err(e) = file.write_all(&chunk) {
            cleanup(&part);
            return Err(if is_disk_full(&e) { (StatusCode::INSUFFICIENT_STORAGE, "Disque de l'ordinateur plein".into()) } else { (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()) });
        }
    }
    if let Err(e) = file.sync_all() {
        cleanup(&part);
        return Err((StatusCode::INTERNAL_SERVER_ERROR, e.to_string()));
    }
    drop(file);
    let sha = hex::encode(hasher.finalize());
    if sha != expected {
        cleanup(&part);
        return Err((StatusCode::BAD_REQUEST, "fichier abîmé pendant l'envoi (empreinte différente) : il sera renvoyé".into()));
    }
    // Un fichier d'une autre appli envoyé au mauvais endroit
    if let Some(other) = Source::detect(name, &head)
        && other != src {
            cleanup(&part);
            return Err((StatusCode::UNPROCESSABLE_ENTITY, format!("ce fichier est une sauvegarde de {}, pas de {}", other.label(), src.label())));
        }
    let store = ctx.store.clone();
    let (name, part2, sha2) = (name.to_string(), part.clone(), sha.clone());
    tokio::task::spawn_blocking(move || store.commit(src, &name, &part2, &sha2, true))
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
        .map_err(|e| {
            cleanup(&part);
            (StatusCode::INTERNAL_SERVER_ERROR, e.to_string())
        })
}

/// Pour les tests et le client de démonstration.
pub fn sha_of(data: &[u8]) -> String {
    sha256_hex(data)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::Request;
    use http_body_util::BodyExt;
    use tower::ServiceExt;

    fn ctx(root: &std::path::Path) -> Ctx {
        let store = Store::new(root);
        store.ensure().unwrap();
        Ctx { store, token: Arc::new(RwLock::new("secret".into())), nom: Arc::new(RwLock::new("Mac de test".into())), shared: Arc::new(Shared::new(None)), wake: Arc::new(RwLock::new(Some("03:00".into()))) }
    }

    async fn call(app: &Router, req: Request<Body>) -> (StatusCode, serde_json::Value) {
        let res = app.clone().oneshot(req).await.unwrap();
        let code = res.status();
        let bytes = res.into_body().collect().await.unwrap().to_bytes();
        (code, serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null))
    }

    /// Aucun fichier `.part` (réception interrompue) ne traîne dans l'Entrepôt.
    fn store_has_no_part(root: &std::path::Path) -> bool {
        fn walk(d: &std::path::Path) -> bool {
            std::fs::read_dir(d).map(|rd| rd.flatten().all(|e| { let p = e.path(); if p.is_dir() { walk(&p) } else { !p.to_string_lossy().ends_with(".part") } })).unwrap_or(true)
        }
        walk(root)
    }

    fn put(path: &str, data: &'static [u8], sha: &str, token: &str) -> Request<Body> {
        Request::put(path).header("authorization", format!("Bearer {token}")).header("x-sha256", sha).header("content-length", data.len()).body(Body::from(data)).unwrap()
    }

    #[tokio::test]
    async fn protocol() {
        let tmp = tempfile::tempdir().unwrap();
        let c = ctx(tmp.path());
        let app = router(c.clone());
        // Sans jeton : refusé
        let (code, _) = call(&app, Request::get("/v1/etat").body(Body::empty()).unwrap()).await;
        assert_eq!(code, StatusCode::UNAUTHORIZED);
        let (code, _) = call(&app, Request::get("/v1/etat").header("authorization", "Bearer faux").body(Body::empty()).unwrap()).await;
        assert_eq!(code, StatusCode::UNAUTHORIZED);
        // État
        let (code, v) = call(&app, Request::get("/v1/etat").header("authorization", "Bearer secret").body(Body::empty()).unwrap()).await;
        assert_eq!(code, StatusCode::OK);
        assert_eq!(v["nom"], "Mac de test");
        assert_eq!(v["reveilProgramme"], "03:00");
        // Dépôt
        let data: &'static [u8] = br#"{"type":"nutrifood-sauvegarde","version":1}"#;
        let sha = sha_of(data);
        let (code, v) = call(&app, put("/v1/depot/nutrifood/Nutrifood-2026-12-03.json", data, &sha, "secret")).await;
        assert_eq!(code, StatusCode::CREATED, "{v}");
        assert!(tmp.path().join("NutriFood/2026/12 - Décembre/Semaine 49 (30 nov. - 6 déc.)/Nutrifood-2026-12-03.json").exists());
        let (code, _) = call(&app, put("/v1/depot/nutrifood/Nutrifood-2026-12-03.json", data, &sha, "secret")).await;
        assert_eq!(code, StatusCode::OK);
        // Sauvegarde du jour rafraîchie sur le téléphone (même nom, contenu plus récent) : elle remplace l'ancienne
        let other: &'static [u8] = br#"{"type":"nutrifood-sauvegarde","version":1,"x":2}"#;
        let (code, v) = call(&app, put("/v1/depot/nutrifood/Nutrifood-2026-12-03.json", other, &sha_of(other), "secret")).await;
        assert_eq!(code, StatusCode::OK, "{v}");
        assert_eq!(v["nom"], "Nutrifood-2026-12-03.json");
        assert_eq!(std::fs::read(tmp.path().join("NutriFood/2026/12 - Décembre/Semaine 49 (30 nov. - 6 déc.)/Nutrifood-2026-12-03.json")).unwrap(), other);
        // Moni-vie : l'heure est dans le nom ; une sauvegarde plus récente du même jour remplace la précédente
        let mv = b"MONIVIE1 donnees chiffrees du matin";
        let (code, _) = call(&app, put("/v1/depot/monivie/Moni-vie-2026-12-03_08h30.monivie", mv, &sha_of(mv), "secret")).await;
        assert_eq!(code, StatusCode::CREATED);
        let mv2 = b"MONIVIE1 donnees chiffrees du soir";
        let (code, _) = call(&app, put("/v1/depot/monivie/Moni-vie-2026-12-03_20h30.monivie", mv2, &sha_of(mv2), "secret")).await;
        assert_eq!(code, StatusCode::CREATED);
        let week = tmp.path().join("Moni-vie/2026/12 - Décembre/Semaine 49 (30 nov. - 6 déc.)");
        assert!(!week.join("Moni-vie-2026-12-03_08h30.monivie").exists() && week.join("Moni-vie-2026-12-03_20h30.monivie").exists());
        // Empreinte fausse : refusé, rien ne reste
        let (code, _) = call(&app, put("/v1/depot/nutrifood/Nutrifood-2026-12-05.json", data, &"0".repeat(64), "secret")).await;
        assert_eq!(code, StatusCode::BAD_REQUEST);
        assert!(store_has_no_part(tmp.path()));
        // Mauvaise appli
        let melo: &'static [u8] = br#"{"format":"melodyx-backup"}"#;
        let (code, _) = call(&app, put("/v1/depot/monivie/a.monivie", melo, &sha_of(melo), "secret")).await;
        assert_eq!(code, StatusCode::UNPROCESSABLE_ENTITY);
        // Nom dangereux, appli inconnue
        let (code, _) = call(&app, put("/v1/depot/nutrifood/..%2F..%2Fx", data, &sha, "secret")).await;
        assert_eq!(code, StatusCode::BAD_REQUEST);
        let (code, _) = call(&app, put("/v1/depot/autre/x.json", data, &sha, "secret")).await;
        assert_eq!(code, StatusCode::NOT_FOUND);
        // Inventaire
        let (code, v) = call(&app, Request::get("/v1/inventaire/nutrifood").header("authorization", "Bearer secret").body(Body::empty()).unwrap()).await;
        assert_eq!(code, StatusCode::OK);
        assert_eq!(v.as_array().unwrap().len(), 1);
        assert!(v.as_array().unwrap().iter().any(|f| f["nom"] == "Nutrifood-2026-12-03.json" && f["sha256"] == sha_of(other).as_str()));
        // État : dernier dépôt connu, journal rempli
        let (_, v) = call(&app, Request::get("/v1/etat").header("authorization", "Bearer secret").body(Body::empty()).unwrap()).await;
        assert!(v["derniersDepots"]["nutrifood"]["nom"].is_string());
        assert!(c.shared.state.lock().unwrap().journal.len() >= 3);
        assert!(c.shared.state.lock().unwrap().phone_seen.is_some());
    }

    #[tokio::test]
    async fn receives_encrypted_photos_only() {
        let tmp = tempfile::tempdir().unwrap();
        let c = ctx(tmp.path());
        let app = router(c.clone());
        let send = |name: &str, data: Vec<u8>, token: &str| {
            let sha = sha256_hex(&data);
            Request::put(format!("/v1/photos/{name}?date=2026-12-04")).header("authorization", format!("Bearer {token}")).header("x-sha256", sha).body(Body::from(data)).unwrap()
        };
        let (code, _) = call(&app, send("IMG_1.jpg", b"JFIF en clair, pas chiffree du tout..............".to_vec(), "secret")).await;
        assert_eq!(code, StatusCode::UNPROCESSABLE_ENTITY);
        let enc = crate::photos::tests::encrypt(b"une photo", "pw", 1024);
        let (code, _) = call(&app, send("IMG_1.jpg", enc.clone(), "faux")).await;
        assert_eq!(code, StatusCode::UNAUTHORIZED);
        let (code, _) = call(&app, send("IMG_1.jpg", enc.clone(), "secret")).await;
        assert_eq!(code, StatusCode::CREATED);
        assert!(tmp.path().join("Photos/2026/12 - Décembre/IMG_1.jpg.chiffre").exists());
        let (code, v) = call(&app, send("IMG_1.jpg", enc, "secret")).await;
        assert_eq!(code, StatusCode::OK);
        assert_eq!(v["resultat"], "déjà présent");
        // Renvoi demandé sur le téléphone : la copie est remplacée
        let enc2 = crate::photos::tests::encrypt(b"la photo recadree", "pw", 1024);
        let sha = sha256_hex(&enc2);
        let req = Request::put("/v1/photos/IMG_1.jpg?date=2026-12-04&remplacer=1").header("authorization", "Bearer secret").header("x-sha256", sha).body(Body::from(enc2.clone())).unwrap();
        let (code, _) = call(&app, req).await;
        assert_eq!(code, StatusCode::CREATED);
        assert_eq!(std::fs::read(tmp.path().join("Photos/2026/12 - Décembre/IMG_1.jpg.chiffre")).unwrap(), enc2);
        let (_, v) = call(&app, Request::get("/v1/photos").header("authorization", "Bearer secret").body(Body::empty()).unwrap()).await;
        assert_eq!(v[0]["nom"], "IMG_1.jpg");
        assert!(store_has_no_part(tmp.path()));
        assert!(c.shared.state.lock().unwrap().journal.front().unwrap().1.starts_with("Photos : 2 reçues"));
    }

    #[tokio::test]
    async fn sends_back_a_backup() {
        let tmp = tempfile::tempdir().unwrap();
        let c = ctx(tmp.path());
        let app = router(c.clone());
        c.store.put_bytes(Source::NutriFood, "Nutrifood-2026-12-01.json", b"{\"type\":\"nutrifood-sauvegarde\"}", None).unwrap();
        let get = |path: &str, token: &str| Request::get(path).header("authorization", format!("Bearer {token}")).body(Body::empty()).unwrap();
        assert_eq!(app.clone().oneshot(get("/v1/fichier/nutrifood/Nutrifood-2026-12-01.json", "faux")).await.unwrap().status(), StatusCode::UNAUTHORIZED);
        let res = app.clone().oneshot(get("/v1/fichier/nutrifood/Nutrifood-2026-12-01.json", "secret")).await.unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let sha = res.headers()["x-sha256"].to_str().unwrap().to_string();
        let body = res.into_body().collect().await.unwrap().to_bytes();
        assert_eq!(sha, sha256_hex(&body));
        assert!(body.starts_with(b"{\"type\""));
        // Absent, ou nom dangereux : refusé
        let (code, _) = call(&app, get("/v1/fichier/nutrifood/Nutrifood-2020-01-01.json", "secret")).await;
        assert_eq!(code, StatusCode::NOT_FOUND);
        let (code, _) = call(&app, get("/v1/fichier/nutrifood/..%2F..%2Fsecret", "secret")).await;
        assert!(code == StatusCode::BAD_REQUEST || code == StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn stats_for_the_phone() {
        let tmp = tempfile::tempdir().unwrap();
        let c = ctx(tmp.path());
        let app = router(c.clone());
        let get = |path: &str, token: &str| Request::get(path).header("authorization", format!("Bearer {token}")).body(Body::empty()).unwrap();
        let (code, _) = call(&app, get("/v1/stats/melodyx", "faux")).await;
        assert_eq!(code, StatusCode::UNAUTHORIZED);
        let (code, v) = call(&app, get("/v1/stats/melodyx", "secret")).await;
        assert_eq!(code, StatusCode::NOT_FOUND);
        assert!(v["erreur"].as_str().unwrap().contains("MeloDyx"));
        let dir = tmp.path().join("MeloDyx/2026");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::copy(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/testdata/MeloDyx-auto-2026-12-01.json"), dir.join("MeloDyx-auto-2026-12-01.json")).unwrap();
        let (code, v) = call(&app, get("/v1/stats/melodyx?periode=month&date=2026-11-10", "secret")).await;
        assert_eq!(code, StatusCode::OK, "{v}");
        assert_eq!(v["periode"], "month");
        assert_eq!(v["du"], "2026-11-01");
        assert_eq!(v["titre"], "Novembre 2026");
        let r = &v["rapport"];
        assert_eq!(r["kpis"].as_array().unwrap().len(), 4);
        let chart = &r["charts"][0];
        assert_eq!(chart["kind"], "bars");
        assert_eq!(chart["kinds"][1], "line");
        assert_eq!(chart["bars"].as_array().unwrap().len(), 30);
        assert!(chart["bars"][0]["date"].is_string());
        assert!(r["sections"].as_array().unwrap().iter().any(|s| s["pie"] == true && s["rows"][0]["amount"].is_number()));
        // Période inconnue : la semaine
        let (_, v) = call(&app, get("/v1/stats/melodyx?periode=xx", "secret")).await;
        assert_eq!(v["periode"], "week");
    }
}

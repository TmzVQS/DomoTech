//! Réception de la santé envoyée par l'iPhone (Moni-vie pour iPhone, cible « DomoTech »), sur le Wi-Fi de la maison.
//!
//! **Jumelage** (seulement quand la personne l'a ouvert ici, 5 minutes) : échange de clés P-256 et code à 6 chiffres
//! comparé sur les deux écrans. L'iPhone s'engage d'abord sur sa clé (empreinte) et ne la montre qu'après avoir reçu
//! celle du Mac : quelqu'un placé entre les deux ne peut pas chercher des clés qui donneraient le même code.
//!
//! **Ensuite**, chaque message porte un numéro croissant et un sceau (HMAC de l'en-tête), vérifiés avant de lire le
//! corps ; le corps est compressé puis chiffré (AES-256-GCM, en-tête en données associées). Un message copié, modifié
//! ou rejoué est refusé.

use crate::sante::{Coffre, Iphone};
use anyhow::{anyhow, bail, Result};
use axum::body::Bytes;
use axum::extract::{Path, Request, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use base64::Engine;
use ring::{aead, agreement, digest, hkdf, hmac, rand::SystemRandom};
use serde_json::{json, Value};
use std::io::Read;
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

pub const PORT: u16 = 47823;
pub const SERVICE: &str = "_domotech._tcp.local.";
/// Plus gros envoi accepté (compressé) et plus grosse taille décompressée.
const MAX_CORPS: usize = 200 << 20;
const MAX_CLAIR: u64 = 1 << 30;
const SEL: &[u8] = b"domotech-jumelage-v1";
const B64: base64::engine::GeneralPurpose = base64::engine::general_purpose::STANDARD;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Etat { Cle, Attente, Accepte, Refuse }

/// Un iPhone qui demande à se relier.
pub struct Demande {
    id: String,
    pub nom: String,
    engagement: Vec<u8>,
    privee: Option<agreement::EphemeralPrivateKey>,
    publique: Vec<u8>,
    cle: Option<[u8; 32]>,
    pub code: String,
    pub etat: Etat,
    depuis: Instant,
}

#[derive(Default)]
pub struct Jumelage {
    jusqua: Option<Instant>,
    pub demande: Option<Demande>,
}

impl Jumelage {
    pub fn ouvre(&mut self) { *self = Jumelage { jusqua: Some(Instant::now() + Duration::from_secs(300)), demande: None }; }
    pub fn ferme(&mut self) {
        self.jusqua = None;
        if self.demande.as_ref().is_some_and(|d| d.etat != Etat::Accepte) { self.demande = None; }
    }
    pub fn ouvert(&self) -> bool { self.jusqua.is_some_and(|t| Instant::now() < t) }

    /// 1. L'iPhone donne son nom et l'empreinte de sa clé ; il reçoit la clé publique du Mac.
    fn commence(&mut self, nom: &str, engagement: Vec<u8>) -> Result<(String, Vec<u8>)> {
        if !self.ouvert() { bail!("Sur le Mac : DomoTech › Relier › « Relier l'iPhone »."); }
        if engagement.len() != 32 { bail!("demande illisible"); }
        // Une demande déjà affichée n'est pas remplacée sous les yeux de la personne
        if self.demande.as_ref().is_some_and(|d| d.etat == Etat::Attente && d.depuis.elapsed().as_secs() < 120) { bail!("Un autre iPhone attend déjà une réponse sur le Mac."); }
        let rng = SystemRandom::new();
        let privee = agreement::EphemeralPrivateKey::generate(&agreement::ECDH_P256, &rng).map_err(|_| anyhow!("clé"))?;
        let publique = privee.compute_public_key().map_err(|_| anyhow!("clé"))?.as_ref().to_vec();
        let mut b = [0u8; 16];
        rand::fill(&mut b);
        let id = hex::encode(b);
        let nom: String = nom.chars().filter(|c| !c.is_control()).take(60).collect();
        self.demande = Some(Demande { id: id.clone(), nom: if nom.trim().is_empty() { "iPhone".into() } else { nom }, engagement, privee: Some(privee), publique: publique.clone(),
            cle: None, code: String::new(), etat: Etat::Cle, depuis: Instant::now() });
        Ok((id, publique))
    }

    /// 2. L'iPhone montre sa clé : elle doit correspondre à l'empreinte donnée avant. Les deux côtés affichent le code.
    fn montre(&mut self, id: &str, publique: &[u8], sel: &[u8]) -> Result<()> {
        let d = self.demande.as_mut().filter(|d| d.id == id && d.etat == Etat::Cle).ok_or_else(|| anyhow!("demande inconnue"))?;
        let r = (|| {
            let h = digest::digest(&digest::SHA256, &[publique, sel].concat());
            if h.as_ref() != d.engagement || sel.len() < 16 { bail!("clé différente de celle annoncée"); }
            let privee = d.privee.take().ok_or_else(|| anyhow!("déjà fait"))?;
            let info = [publique, &d.publique].concat();
            agreement::agree_ephemeral(privee, &agreement::UnparsedPublicKey::new(&agreement::ECDH_P256, publique), |z| derive(z, &info)).map_err(|_| anyhow!("clé refusée"))?
        })();
        match r {
            Ok(k) => { d.code = code(&k); d.cle = Some(k); d.etat = Etat::Attente; Ok(()) }
            Err(e) => { self.demande = None; Err(e) }
        }
    }

    pub fn repond(&mut self, oui: bool) -> Option<Iphone> {
        let d = self.demande.as_mut().filter(|d| d.etat == Etat::Attente)?;
        self.jusqua = None;
        d.etat = if oui { Etat::Accepte } else { Etat::Refuse };
        oui.then(|| Iphone { nom: d.nom.clone(), cle: B64.encode(d.cle.unwrap()), compteur: 0 })
    }
}

struct L32;
impl hkdf::KeyType for L32 { fn len(&self) -> usize { 32 } }

fn derive(secret: &[u8], info: &[u8]) -> Result<[u8; 32]> {
    let mut k = [0u8; 32];
    hkdf::Salt::new(hkdf::HKDF_SHA256, SEL).extract(secret).expand(&[info], L32).and_then(|o| o.fill(&mut k)).map_err(|_| anyhow!("dérivation"))?;
    Ok(k)
}

pub fn code(cle: &[u8]) -> String {
    let h = digest::digest(&digest::SHA256, &[b"code", cle].concat());
    format!("{:06}", u32::from_be_bytes(h.as_ref()[..4].try_into().unwrap()) % 1_000_000)
}

// ---------- Messages ----------

pub fn scelle(cle: &[u8], clair: &[u8], aad: &str) -> Result<Vec<u8>> {
    let mut iv = [0u8; 12];
    rand::fill(&mut iv);
    let k = aead::LessSafeKey::new(aead::UnboundKey::new(&aead::AES_256_GCM, cle).map_err(|_| anyhow!("clé"))?);
    let mut m = clair.to_vec();
    k.seal_in_place_append_tag(aead::Nonce::assume_unique_for_key(iv), aead::Aad::from(aad.as_bytes()), &mut m).map_err(|_| anyhow!("chiffrement"))?;
    Ok([&iv[..], &m].concat())
}

pub fn descelle(cle: &[u8], boite: &[u8], aad: &str) -> Result<Vec<u8>> {
    if boite.len() < 28 { bail!("message trop court"); }
    let k = aead::LessSafeKey::new(aead::UnboundKey::new(&aead::AES_256_GCM, cle).map_err(|_| anyhow!("clé"))?);
    let mut m = boite[12..].to_vec();
    let n = k.open_in_place(aead::Nonce::try_assume_unique_for_key(&boite[..12]).map_err(|_| anyhow!("nonce"))?, aead::Aad::from(aad.as_bytes()), &mut m).map_err(|_| anyhow!("message refusé"))?.len();
    m.truncate(n);
    Ok(m)
}

/// En-tête d'un message, tel que l'iPhone l'a signé.
pub struct Entete { pub texte: String, pub compteur: i64, pub envoi: String, pub depuis: String, pub appareil: String }

impl Entete {
    pub fn new(chemin: &str, compteur: i64, envoi: &str, depuis: &str, appareil: &str, taille: usize) -> Entete {
        Entete { texte: format!("{chemin}\n{compteur}\n{envoi}\n{depuis}\n{appareil}\n{taille}"), compteur, envoi: envoi.into(), depuis: depuis.into(), appareil: appareil.into() }
    }
    fn lit(chemin: &str, h: &HeaderMap) -> Option<Entete> {
        let g = |k: &str| h.get(k).and_then(|v| v.to_str().ok()).unwrap_or("");
        Some(Entete::new(chemin, g("x-compteur").parse().ok()?, g("x-envoi"), g("x-depuis"), g("x-appareil"), g("content-length").parse().ok()?))
    }
}

pub fn sceau(cle: &[u8], e: &Entete) -> Vec<u8> {
    hmac::sign(&hmac::Key::new(hmac::HMAC_SHA256, cle), format!("sceau\n{}", e.texte).as_bytes()).as_ref().to_vec()
}

fn sceau_juste(cle: &[u8], e: &Entete, donne: &str) -> bool {
    B64.decode(donne).is_ok_and(|s| hmac::verify(&hmac::Key::new(hmac::HMAC_SHA256, cle), format!("sceau\n{}", e.texte).as_bytes(), &s).is_ok())
}

// ---------- Serveur ----------

#[derive(Clone)]
pub struct Ctx {
    /// `Err` : le trousseau refuse, la santé reste fermée.
    pub coffre: Arc<RwLock<Result<Coffre, String>>>,
    pub jumelage: Arc<Mutex<Jumelage>>,
    pub nom: Arc<RwLock<String>>,
    pub evenement: Arc<dyn Fn(&str) + Send + Sync>,
    /// Un seul envoi traité à la fois.
    pub file: Arc<tokio::sync::Mutex<()>>,
    /// Numéro du dernier message accepté depuis le lancement.
    pub compteur: Arc<Mutex<i64>>,
    /// Rendez-vous à montrer dans le calendrier de l'iPhone ; `None` : calendrier fermé (l'iPhone garde ce qu'il a).
    pub agenda: Arc<dyn Fn() -> Option<Value> + Send + Sync>,
    pub suivi: Arc<Mutex<Suivi>>,
}

/// Ce que l'iPhone a dit en dernier (millisecondes).
#[derive(Clone, Copy, Default)]
pub struct Suivi { pub agenda: Option<i64>, pub rendez_vous: usize, pub verrouille: Option<i64> }

/// Identifiant Bluetooth qui sert à réveiller l'iPhone relié : tiré de la clé commune, il ne veut rien dire pour les autres.
/// `quoi` : « service » ou « signal ».
pub fn uuid(cle: &[u8], quoi: &str) -> String {
    let h = hmac::sign(&hmac::Key::new(hmac::HMAC_SHA256, cle), format!("reveil\n{quoi}").as_bytes());
    let mut b: [u8; 16] = h.as_ref()[..16].try_into().unwrap();
    b[6] = b[6] & 0x0f | 0x40;
    b[8] = b[8] & 0x3f | 0x80;
    let x = hex::encode_upper(b);
    format!("{}-{}-{}-{}-{}", &x[..8], &x[8..12], &x[12..16], &x[16..20], &x[20..])
}

pub fn router(ctx: Ctx) -> Router {
    Router::new()
        .route("/v2/bonjour", get(async |State(c): State<Ctx>| Json(json!({ "appli": "DomoTech", "nom": *c.nom.read().unwrap(), "jumelage": c.jumelage.lock().unwrap().ouvert() }))))
        .route("/v2/jumelage", post(jumelage))
        .route("/v2/jumelage/{id}/cle", post(jumelage_cle))
        .route("/v2/jumelage/{id}", get(jumelage_etat))
        .layer(axum::extract::DefaultBodyLimit::max(8 << 10))
        .route("/v2/etat", post(message))
        .route("/v2/agenda", post(message))
        .route("/v2/envoi", post(message))
        .with_state(ctx)
}

fn erreur(c: StatusCode, t: impl std::fmt::Display) -> Response { (c, Json(json!({ "erreur": t.to_string() }))).into_response() }

async fn jumelage(State(c): State<Ctx>, Json(o): Json<Value>) -> Response {
    let r = c.jumelage.lock().unwrap().commence(o["nom"].as_str().unwrap_or("iPhone"), B64.decode(o["engagement"].as_str().unwrap_or("")).unwrap_or_default());
    match r {
        Ok((id, p)) => Json(json!({ "id": id, "pub": B64.encode(p), "nom": *c.nom.read().unwrap() })).into_response(),
        Err(e) => erreur(StatusCode::FORBIDDEN, e),
    }
}

async fn jumelage_cle(State(c): State<Ctx>, Path(id): Path<String>, Json(o): Json<Value>) -> Response {
    let d = |k: &str| B64.decode(o[k].as_str().unwrap_or("")).unwrap_or_default();
    let r = c.jumelage.lock().unwrap().montre(&id, &d("pub"), &d("sel"));
    match r {
        Ok(()) => { (c.evenement)("jumelage"); Json(json!({ "ok": true })).into_response() }
        Err(e) => erreur(StatusCode::BAD_REQUEST, e),
    }
}

async fn jumelage_etat(State(c): State<Ctx>, Path(id): Path<String>) -> Response {
    let j = c.jumelage.lock().unwrap();
    let Some(d) = j.demande.as_ref().filter(|d| d.id == id) else { return Json(json!({ "etat": "inconnu" })).into_response() };
    // Preuve que c'est bien ce Mac qui accepte : un message chiffré avec la clé commune
    let preuve = (d.etat == Etat::Accepte).then(|| d.cle.and_then(|k| scelle(&k, b"accepte", "/v2/jumelage").ok()).map(|b| B64.encode(b))).flatten();
    Json(json!({ "etat": match d.etat { Etat::Accepte => "accepte", Etat::Refuse => "refuse", _ => "attente" }, "preuve": preuve })).into_response()
}

pub fn cle_reliee(c: &Ctx) -> Option<Vec<u8>> {
    let g = c.coffre.read().unwrap();
    g.as_ref().ok()?.donnees.lien.as_ref().and_then(|l| B64.decode(&l.cle).ok()).filter(|k| k.len() == 32)
}

async fn message(State(c): State<Ctx>, req: Request) -> Response {
    let refuse = || erreur(StatusCode::UNAUTHORIZED, "iPhone non relié");
    let chemin = req.uri().path().to_string();
    let h = req.headers().clone();
    let (Some(cle), Some(e)) = (cle_reliee(&c), Entete::lit(&chemin, &h)) else { return refuse() };
    // Sceau et numéro vérifiés avant de lire le corps : un inconnu ne peut pas faire recevoir des mégaoctets
    if !sceau_juste(&cle, &e, h.get("x-sceau").and_then(|v| v.to_str().ok()).unwrap_or("")) { return refuse(); }
    let _un = c.file.lock().await;
    {
        let mut n = c.compteur.lock().unwrap();
        if e.compteur <= *n { return erreur(StatusCode::CONFLICT, "message déjà reçu"); }
        *n = e.compteur;
    }
    let corps: Bytes = match tokio::time::timeout(Duration::from_secs(900), axum::body::to_bytes(req.into_body(), MAX_CORPS)).await {
        Ok(Ok(b)) => b,
        _ => return erreur(StatusCode::PAYLOAD_TOO_LARGE, "envoi interrompu ou trop gros"),
    };
    let c2 = c.clone();
    let r = tokio::task::spawn_blocking(move || -> Result<Vec<u8>> {
        let clair = descelle(&cle, &corps, &e.texte)?;
        drop(corps);
        let rep = if chemin == "/v2/etat" { etat(&c2) } else if chemin == "/v2/agenda" { agenda(&c2, &clair) } else {
            (c2.evenement)("debut");
            let r = recoit(&c2, &clair, &e);
            match r {
                Ok(t) => { (c2.evenement)(&format!("recu:{t}")); json!({ "ok": true, "message": t }) }
                Err(x) => { (c2.evenement)(&format!("erreur:{x}")); json!({ "ok": false, "message": x.to_string() }) }
            }
        };
        scelle(&cle, rep.to_string().as_bytes(), &format!("reponse\n{}", e.texte))
    }).await;
    match r {
        Ok(Ok(b)) => ([("content-type", "application/octet-stream")], b).into_response(),
        _ => erreur(StatusCode::UNAUTHORIZED, "message refusé"),
    }
}

/// Séances qui ont déjà leur tracé : l'iPhone ne les renvoie pas.
fn etat(c: &Ctx) -> Value {
    let g = c.coffre.read().unwrap();
    let l: Vec<&String> = g.as_ref().map(|x| x.donnees.iphone.seances.values().filter(|s| s.trace.is_some()).map(|s| &s.id).collect()).unwrap_or_default();
    json!({ "avecTrace": l, "vide": g.as_ref().map(|x| x.donnees.iphone.jours.is_empty()).unwrap_or(true) })
}

/// Calendrier : l'iPhone dit l'empreinte de ce qu'il a déjà, et reçoit la liste complète si elle a changé.
fn agenda(c: &Ctx, clair: &[u8]) -> Value {
    let o: Value = serde_json::from_slice(clair).unwrap_or_default();
    let maintenant = chrono::Local::now().timestamp_millis();
    let l = (o["calendrier"] == true).then(|| (c.agenda)()).flatten();
    {
        let mut s = c.suivi.lock().unwrap();
        // Santé est illisible tant que l'iPhone est verrouillé : le Mac peut le dire au lieu de laisser attendre
        s.verrouille = (o["verrouille"] == true).then_some(maintenant);
        if let Some(l) = &l { s.agenda = Some(maintenant); s.rendez_vous = l.as_array().map_or(0, Vec::len); }
    }
    let r = match l {
        None => json!({ "etat": "indisponible" }),
        Some(l) => {
            let e = hex::encode(digest::digest(&digest::SHA256, l.to_string().as_bytes()));
            if o["empreinte"] == e { json!({ "etat": "pareil" }) } else { json!({ "etat": "pret", "empreinte": e, "evenements": l }) }
        }
    };
    (c.evenement)("agenda");
    r
}

fn recoit(c: &Ctx, clair: &[u8], e: &Entete) -> Result<String> {
    let mut zip = vec![];
    flate2::read::DeflateDecoder::new(clair).take(MAX_CLAIR + 1).read_to_end(&mut zip)?;
    if zip.len() as u64 > MAX_CLAIR { bail!("envoi trop volumineux"); }
    let fichiers = crate::export::archive(&zip, MAX_CLAIR)?;
    drop(zip);
    let xml = fichiers.iter().find(|f| f.0.ends_with("export.xml")).ok_or_else(|| anyhow!("export.xml absent"))?.1;
    let lu = crate::export::lit_xml(xml)?;
    let mut g = c.coffre.write().unwrap();
    let coffre = g.as_mut().map_err(|e| anyhow!(e.clone()))?;
    let avant = coffre.donnees.clone();
    let pl = |n: usize| if n > 1 { "s" } else { "" };
    let r = (|| {
        let texte = if e.envoi == "traces" {
            let n = coffre.recoit_traces(&lu, &fichiers)?;
            format!("{n} tracé{} GPS", pl(n))
        } else {
            let depuis = if e.depuis.is_empty() { None } else { Some(e.depuis.parse()?) };
            let jours: std::collections::HashSet<_> = lu.jeu.jours.values().flat_map(|l| l.keys().copied()).filter(|d| depuis.is_none_or(|x| *d >= x)).collect();
            let seances = lu.jeu.seances.len();
            // Un envoi complet mais vide (accès à Santé refusé sur l'iPhone) n'efface pas ce qui est là
            if jours.is_empty() && seances == 0 { bail!("rien à recevoir : l'accès à Santé est peut-être coupé sur l'iPhone (Réglages › Santé › Accès aux données)"); }
            coffre.donnees.recoit(lu, depuis);
            coffre.nettoie_traces();
            coffre.donnees.resume = format!("{} jour{} de mesures, {seances} séance{}", jours.len(), pl(jours.len()), pl(seances));
            coffre.donnees.resume.clone()
        };
        coffre.donnees.recu = Some(chrono::Local::now().timestamp_millis());
        if let Some(l) = coffre.donnees.lien.as_mut() { l.compteur = e.compteur; }
        coffre.garde()?;
        Ok(texte)
    })();
    if r.is_err() { coffre.donnees = avant; }
    r
}

// ---------- Écoute ----------

/// 32 connexions à la fois au plus, coupées après 3 min de silence (le temps de lire un très gros envoi) : un appareil du Wi-Fi qui en ouvre des centaines
/// sans rien dire ne peut pas épuiser l'appli.
pub struct Porte { pub ecoute: tokio::net::TcpListener, places: Arc<tokio::sync::Semaphore>, silence: Duration }

impl Porte {
    pub fn new(ecoute: tokio::net::TcpListener) -> Porte { Porte { ecoute, places: Arc::new(tokio::sync::Semaphore::new(32)), silence: Duration::from_secs(180) } }
}

pub struct Fil { io: tokio::net::TcpStream, _place: tokio::sync::OwnedSemaphorePermit, silence: Duration, reveil: std::pin::Pin<Box<tokio::time::Sleep>> }

impl axum::serve::Listener for Porte {
    type Io = Fil;
    type Addr = std::net::SocketAddr;
    async fn accept(&mut self) -> (Fil, Self::Addr) {
        let place = self.places.clone().acquire_owned().await.expect("jamais fermé");
        loop {
            match self.ecoute.accept().await {
                Ok((io, a)) => return (Fil { io, _place: place, silence: self.silence, reveil: Box::pin(tokio::time::sleep(self.silence)) }, a),
                Err(_) => tokio::time::sleep(Duration::from_millis(500)).await,
            }
        }
    }
    fn local_addr(&self) -> std::io::Result<Self::Addr> { self.ecoute.local_addr() }
}

impl Fil {
    /// Quelque chose a bougé : le délai repart ; sinon, coupe quand il est passé.
    fn surveille<T>(&mut self, cx: &mut std::task::Context<'_>, r: std::task::Poll<std::io::Result<T>>) -> std::task::Poll<std::io::Result<T>> {
        use std::{future::Future, task::Poll};
        if r.is_ready() {
            let t = tokio::time::Instant::now() + self.silence;
            self.reveil.as_mut().reset(t);
        } else if let Poll::Ready(()) = self.reveil.as_mut().poll(cx) {
            return Poll::Ready(Err(std::io::ErrorKind::TimedOut.into()));
        }
        r
    }
}

impl tokio::io::AsyncRead for Fil {
    fn poll_read(mut self: std::pin::Pin<&mut Self>, cx: &mut std::task::Context<'_>, b: &mut tokio::io::ReadBuf<'_>) -> std::task::Poll<std::io::Result<()>> {
        let r = std::pin::Pin::new(&mut self.io).poll_read(cx, b);
        self.surveille(cx, r)
    }
}

impl tokio::io::AsyncWrite for Fil {
    fn poll_write(mut self: std::pin::Pin<&mut Self>, cx: &mut std::task::Context<'_>, b: &[u8]) -> std::task::Poll<std::io::Result<usize>> {
        let r = std::pin::Pin::new(&mut self.io).poll_write(cx, b);
        self.surveille(cx, r)
    }
    fn poll_flush(mut self: std::pin::Pin<&mut Self>, cx: &mut std::task::Context<'_>) -> std::task::Poll<std::io::Result<()>> { std::pin::Pin::new(&mut self.io).poll_flush(cx) }
    fn poll_shutdown(mut self: std::pin::Pin<&mut Self>, cx: &mut std::task::Context<'_>) -> std::task::Poll<std::io::Result<()>> { std::pin::Pin::new(&mut self.io).poll_shutdown(cx) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use std::io::Write;

    fn ctx(dir: &std::path::Path) -> Ctx {
        Ctx { coffre: Arc::new(RwLock::new(Coffre::avec(dir.join("s"), [3; 32]).map_err(|e| e.to_string()))), jumelage: Default::default(), nom: Arc::new(RwLock::new("Mac".into())),
            evenement: Arc::new(|_| {}), file: Default::default(), compteur: Default::default(), suivi: Default::default(),
            agenda: Arc::new(|| Some(json!([{ "cle": "a|2026-12-26T09:30", "titre": "Dentiste" }]))) }
    }

    /// L'iPhone, joué ici : engagement, clé, code.
    fn telephone() -> (agreement::EphemeralPrivateKey, Vec<u8>, Vec<u8>, Vec<u8>) {
        let p = agreement::EphemeralPrivateKey::generate(&agreement::ECDH_P256, &SystemRandom::new()).unwrap();
        let publ = p.compute_public_key().unwrap().as_ref().to_vec();
        let sel = vec![9u8; 16];
        let eng = digest::digest(&digest::SHA256, &[&publ[..], &sel].concat()).as_ref().to_vec();
        (p, publ, sel, eng)
    }

    #[test]
    fn jumelage_complet_et_triches() {
        let mut j = Jumelage::default();
        let (p, publ, sel, eng) = telephone();
        assert!(j.commence("iPhone", eng.clone()).is_err(), "fermé tant qu'on ne l'a pas ouvert");
        j.ouvre();
        let (id, mac) = j.commence("iPhone\u{7}", eng.clone()).unwrap();
        // Une autre clé que celle annoncée : refusée, et la demande est abandonnée
        let (_, autre, sel2, _) = telephone();
        assert!(j.montre(&id, &autre, &sel2).is_err() && j.demande.is_none());
        let _ = mac;
        j.ouvre();
        let (id, mac) = j.commence("iPhone", eng).unwrap();
        assert!(j.repond(true).is_none(), "pas de code affiché : rien à accepter");
        j.montre(&id, &publ, &sel).unwrap();
        let k = agreement::agree_ephemeral(p, &agreement::UnparsedPublicKey::new(&agreement::ECDH_P256, &mac), |z| derive(z, &[&publ[..], &mac].concat())).unwrap().unwrap();
        assert_eq!(code(&k), j.demande.as_ref().unwrap().code);
        assert!(j.commence("Intrus", vec![0; 32]).is_err(), "la demande affichée n'est pas remplacée");
        let l = j.repond(true).unwrap();
        assert_eq!(B64.decode(l.cle).unwrap(), k);
        assert!(!j.ouvert() && j.repond(true).is_none());
    }

    const XML: &str = r#"<HealthData><DayStat type="HKQuantityTypeIdentifierStepCount" date="2026-12-20" unit="count" sum="8000"/>
<Workout workoutActivityType="HKWorkoutActivityTypeRunning" startDate="2026-12-20 10:00:00 +0000" endDate="2026-12-20 10:30:00 +0000"><WorkoutRoute><FileReference path="/r/1.gpx"/></WorkoutRoute></Workout></HealthData>"#;
    const GPX: &str = r#"<gpx><trkpt lat="45" lon="6"><ele>1</ele></trkpt><trkpt lat="45.01" lon="6"><ele>9</ele></trkpt></gpx>"#;

    fn paquet(xml: &str) -> Vec<u8> {
        let mut z = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
        for (n, d) in [("a/export.xml", xml), ("r/1.gpx", GPX)] { z.start_file(n, zip::write::SimpleFileOptions::default()).unwrap(); z.write_all(d.as_bytes()).unwrap(); }
        let mut f = flate2::write::DeflateEncoder::new(vec![], flate2::Compression::fast());
        f.write_all(&z.finish().unwrap().into_inner()).unwrap();
        f.finish().unwrap()
    }

    fn requete(chemin: &str, cle: &[u8], n: i64, envoi: &str, depuis: &str, clair: &[u8]) -> (Request, String) {
        let e = Entete::new(chemin, n, envoi, depuis, "iPhone", clair.len() + 28);
        let r = Request::post(chemin).header("x-compteur", n).header("x-envoi", envoi).header("x-depuis", depuis).header("x-appareil", "iPhone")
            .header("content-length", clair.len() + 28).header("x-sceau", B64.encode(sceau(cle, &e))).body(Body::from(scelle(cle, clair, &e.texte).unwrap())).unwrap();
        (r, e.texte)
    }

    async fn envoie(c: &Ctx, r: Request) -> (StatusCode, Vec<u8>) {
        let r = message(State(c.clone()), r).await;
        (r.status(), axum::body::to_bytes(r.into_body(), 1 << 20).await.unwrap().to_vec())
    }

    #[tokio::test]
    async fn envois_rejeux_et_faux_messages() {
        let t = tempfile::tempdir().unwrap();
        let c = ctx(t.path());
        let cle = [5u8; 32];
        let p = paquet(XML);
        // Personne n'est relié
        assert_eq!(envoie(&c, requete("/v2/envoi", &cle, 1, "complet", "", &p).0).await.0, StatusCode::UNAUTHORIZED);
        c.coffre.write().unwrap().as_mut().unwrap().donnees.lien = Some(Iphone { nom: "i".into(), cle: B64.encode(cle), compteur: 0 });
        let lit = |b: Vec<u8>, t: &str| -> Value { serde_json::from_slice(&descelle(&cle, &b, &format!("reponse\n{t}")).unwrap()).unwrap() };
        let (r, tx) = requete("/v2/envoi", &cle, 10, "complet", "", &p);
        let (s, b) = envoie(&c, r).await;
        assert_eq!(s, StatusCode::OK);
        assert_eq!(lit(b, &tx)["message"], "1 jour de mesures, 1 séance");
        // Rejoué à l'identique, ou plus ancien : refusé
        assert_eq!(envoie(&c, requete("/v2/envoi", &cle, 10, "complet", "", &p).0).await.0, StatusCode::CONFLICT);
        assert_eq!(envoie(&c, requete("/v2/envoi", &cle, 9, "complet", "", &p).0).await.0, StatusCode::CONFLICT);
        // Mauvaise clé, ou en-tête changé en route (« depuis »)
        assert_eq!(envoie(&c, requete("/v2/envoi", &[6; 32], 11, "complet", "", &p).0).await.0, StatusCode::UNAUTHORIZED);
        let (mut r, _) = requete("/v2/envoi", &cle, 12, "complet", "2026-12-20", &p);
        r.headers_mut().insert("x-depuis", "2020-01-01".parse().unwrap());
        assert_eq!(envoie(&c, r).await.0, StatusCode::UNAUTHORIZED);
        // Tracés
        let (r, tx) = requete("/v2/envoi", &cle, 13, "traces", "", &p);
        assert_eq!(lit(envoie(&c, r).await.1, &tx)["message"], "1 tracé GPS");
        let (r, tx) = requete("/v2/etat", &cle, 14, "", "", b"{}");
        assert_eq!(lit(envoie(&c, r).await.1, &tx)["avecTrace"].as_array().unwrap().len(), 1);
        // Envoi vide (accès à Santé coupé) : rien n'est effacé
        let (r, tx) = requete("/v2/envoi", &cle, 15, "complet", "", &paquet("<HealthData></HealthData>"));
        assert_eq!(lit(envoie(&c, r).await.1, &tx)["ok"], false);
        assert_eq!(c.coffre.read().unwrap().as_ref().unwrap().vue().jours["steps"].len(), 1);
    }

    #[tokio::test]
    async fn agenda_seulement_s_il_a_change() {
        let t = tempfile::tempdir().unwrap();
        let c = ctx(t.path());
        let cle = [5u8; 32];
        c.coffre.write().unwrap().as_mut().unwrap().donnees.lien = Some(Iphone { nom: "i".into(), cle: B64.encode(cle), compteur: 0 });
        let mut n = 0;
        let mut demande = async |o: Value| -> Value {
            n += 1;
            let (r, tx) = requete("/v2/agenda", &cle, n, "", "", o.to_string().as_bytes());
            serde_json::from_slice(&descelle(&cle, &envoie(&c, r).await.1, &format!("reponse\n{tx}")).unwrap()).unwrap()
        };
        let r = demande(json!({ "calendrier": true, "empreinte": "" })).await;
        assert_eq!((r["etat"].as_str(), r["evenements"][0]["titre"].as_str()), (Some("pret"), Some("Dentiste")));
        assert_eq!(demande(json!({ "calendrier": true, "empreinte": r["empreinte"] })).await["etat"], "pareil");
        assert_eq!(c.suivi.lock().unwrap().rendez_vous, 1);
        // Option coupée sur l'iPhone : rien n'est donné ; il peut quand même dire qu'il est verrouillé
        assert_eq!(demande(json!({ "calendrier": false, "verrouille": true })).await["etat"], "indisponible");
        assert!(c.suivi.lock().unwrap().verrouille.is_some());
    }

    /// Les mêmes valeurs sont vérifiées par MoniKit (iPhone) et Moni-vie (Android).
    #[test]
    fn valeurs_communes_aux_trois_applis() {
        let cle: Vec<u8> = (0..32).collect();
        let e = Entete::new("/v2/envoi", 42, "complet", "2026-12-20", "iPhone", 100);
        assert_eq!(hex::encode(sceau(&cle, &e)), "fd98d3766b8f59e37e449f2e2328fa3558b50cda2a7f974b721fc5df3871e33b");
        assert_eq!(uuid(&cle, "service"), "0FC17DDF-C3D5-48E6-9DA2-4DC2C4C6D877");
        assert_eq!(code(&cle), "558419");
        assert_eq!(hex::encode(derive(&[0x22; 32], &[1, 2, 3]).unwrap()), "ad4d3b07acf7116f79b327c4e976a59c5e06f7cfa6520bdc0593cecfbd76f0ad");
    }

    /// 40 connexions muettes : elles sont coupées, puis une vraie demande passe.
    #[tokio::test]
    async fn connexions_muettes_coupees() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let mut p = Porte::new(tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap());
        p.silence = Duration::from_millis(300);
        let a = p.ecoute.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(p, Router::new().route("/", get(|| async { "oui" }))).await });
        let mut muettes = vec![];
        for _ in 0..40 { muettes.push(tokio::net::TcpStream::connect(a).await.unwrap()); }
        let mut s = tokio::net::TcpStream::connect(a).await.unwrap();
        s.write_all(b"GET / HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n").await.unwrap();
        let mut r = String::new();
        tokio::time::timeout(Duration::from_secs(5), s.read_to_string(&mut r)).await.unwrap().unwrap();
        assert!(r.ends_with("oui"), "{r}");
    }
}

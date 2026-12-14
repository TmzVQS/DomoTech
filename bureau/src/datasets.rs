//! Lecture des sauvegardes reçues et calcul des statistiques, partagés entre la fenêtre
//! de l'ordinateur et le téléphone (qui les demande par `GET /v1/stats/...`).

use crate::stats::{melodyx, monivie, nutrifood, Period, Report};
use crate::store::{Source, Store};
use chrono::NaiveDate;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::SystemTime;

const KEYRING: &str = "Entrepot MacDroid";

/// Sauvegardes chiffrées (Moni-vie, Moni-sport) : il faut un mot de passe pour les lire.
pub fn encrypted(src: Source) -> bool {
    matches!(src, Source::MoniVie | Source::MoniSport)
}

/// Mot de passe retenu dans le trousseau de l'ordinateur (un par appli : Moni-vie et Moni-sport ont chacun le leur).
pub fn keyring_entry(src: Source) -> Option<keyring::Entry> {
    keyring::Entry::new(KEYRING, src.id()).ok()
}

/// Mot de passe connu (trousseau, ou variable d'essai en développement).
pub fn password(src: Source) -> Option<String> {
    let dev = if cfg!(debug_assertions) { std::env::var("ENTREPOT_MDP_TEST").ok() } else { None };
    dev.or_else(|| keyring_entry(src).and_then(|e| e.get_password().ok()))
}

/// Données lues dans la dernière sauvegarde d'une appli.
#[derive(Clone)]
pub enum Loaded {
    NutriFood(Arc<nutrifood::Data>),
    MeloDyx(Arc<melodyx::Data>),
    MoniVie(Arc<monivie::Data>),
}

pub enum ReadError {
    WrongPassword(String),
    Failed(String),
}

/// Lit une sauvegarde (déchiffre celles de Moni-vie et Moni-sport avec `password`).
pub fn read(src: Source, bytes: &[u8], password: Option<&str>) -> Result<Loaded, ReadError> {
    let failed = |e: String| ReadError::Failed(e);
    Ok(match src {
        Source::NutriFood => Loaded::NutriFood(Arc::new(nutrifood::parse(&String::from_utf8_lossy(bytes)).map_err(|e| failed(e.to_string()))?)),
        Source::MeloDyx => Loaded::MeloDyx(Arc::new(melodyx::parse(&String::from_utf8_lossy(bytes)).map_err(|e| failed(e.to_string()))?)),
        Source::MoniVie | Source::MoniSport => {
            let zip = monivie::decrypt(bytes, password.unwrap_or_default()).map_err(|e| match e {
                monivie::Error::WrongPassword => ReadError::WrongPassword(e.to_string()),
                other => failed(other.to_string()),
            })?;
            Loaded::MoniVie(Arc::new(monivie::read(&zip).map_err(|e| failed(e.to_string()))?))
        }
        Source::Medifiche | Source::Calendrimoi => return Err(failed(format!("pas de statistiques pour {}", src.label()))),
    })
}

/// [keep_partial] : NutriFood, compter les journées incomplètes dans les moyennes.
pub fn report(data: &Loaded, period: Period, anchor: NaiveDate, today: NaiveDate, keep_partial: bool) -> Report {
    match data {
        Loaded::NutriFood(d) => nutrifood::report(d, period, anchor, today, keep_partial),
        Loaded::MeloDyx(d) => melodyx::report(d, period, anchor, today),
        Loaded::MoniVie(d) => monivie::report(d, period, anchor, today),
    }
}

type Entry = (String, Option<SystemTime>, Loaded);

fn cache() -> &'static Mutex<HashMap<Source, Entry>> {
    static C: OnceLock<Mutex<HashMap<Source, Entry>>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Pourquoi les statistiques ne peuvent pas être données.
pub enum Unavailable {
    NoBackup,
    NeedPassword,
    Failed(String),
}

impl Unavailable {
    pub fn message(&self, src: Source) -> String {
        match self {
            Unavailable::NoBackup => format!("Aucune sauvegarde {} n'est encore arrivée sur l'ordinateur.", src.label()),
            Unavailable::NeedPassword => "Les sauvegardes Moni-vie sont chiffrées : sur l'ordinateur, ouvre Moni-vie dans DomoTech, entre le mot de passe de sauvegarde et coche « Le retenir ».".into(),
            Unavailable::Failed(e) => format!("La dernière sauvegarde n'a pas pu être lue : {e}"),
        }
    }
}

/// Dernière sauvegarde de l'appli, lue (une seule fois tant qu'elle ne change pas).
pub fn latest(store: &Store, src: Source) -> Result<(Loaded, String), Unavailable> {
    // MeloDyx : la dernière sauvegarde de chaque appareil (iPhone, Android…), fusionnées
    if src == Source::MeloDyx {
        let paths = store.latest_per_device(src);
        if paths.len() > 1 {
            return latest_merged(src, &paths);
        }
    }
    let path = store.latest(src).ok_or(Unavailable::NoBackup)?;
    let stamp = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
    let file = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    if let Some((f, st, data)) = cache().lock().unwrap().get(&src)
        && *f == file
        && *st == stamp
    {
        return Ok((data.clone(), file));
    }
    let password = if encrypted(src) { Some(password(src).ok_or(Unavailable::NeedPassword)?) } else { None };
    let bytes = std::fs::read(&path).map_err(|e| Unavailable::Failed(e.to_string()))?;
    let data = read(src, &bytes, password.as_deref()).map_err(|e| match e {
        ReadError::WrongPassword(_) => Unavailable::NeedPassword,
        ReadError::Failed(e) => Unavailable::Failed(e),
    })?;
    cache().lock().unwrap().insert(src, (file.clone(), stamp, data.clone()));
    Ok((data, file))
}

/// Plusieurs sauvegardes MeloDyx (une par appareil) réunies sans rien perdre.
fn latest_merged(src: Source, paths: &[std::path::PathBuf]) -> Result<(Loaded, String), Unavailable> {
    let names: Vec<String> = paths.iter().map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()).collect();
    let file = names.join(" + ");
    let stamp = paths.iter().filter_map(|p| std::fs::metadata(p).and_then(|m| m.modified()).ok()).max();
    if let Some((f, st, data)) = cache().lock().unwrap().get(&src)
        && *f == file
        && *st == stamp
    {
        return Ok((data.clone(), file));
    }
    let texts: Vec<String> = paths.iter().filter_map(|p| std::fs::read(p).ok()).map(|b| String::from_utf8_lossy(&b).into_owned()).collect();
    let merged = melodyx::merge_texts(&texts).map_err(|e| Unavailable::Failed(e.to_string()))?;
    let data = read(src, merged.as_bytes(), None).map_err(|e| match e {
        ReadError::WrongPassword(e) | ReadError::Failed(e) => Unavailable::Failed(e),
    })?;
    cache().lock().unwrap().insert(src, (file.clone(), stamp, data.clone()));
    Ok((data, file))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Rapports de référence pour l'appli Android (qui refait les mêmes calculs en Kotlin) :
    /// Une vraie sauvegarde Moni-sport (même format que Moni-vie, `"edition": "sport"`) : reconnue à son nom,
    /// déchiffrée avec son mot de passe, le sport en tête du rapport.
    #[test]
    fn reads_a_moni_sport_backup() {
        use aes_gcm::aead::{Aead, KeyInit, Payload};
        use std::io::{Read, Write};
        let pw = "motdepasse-test";
        let vie = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/testdata/Moni-vie-2026-12-03_08h30.monivie")).unwrap();
        // Rejoue l'appli : même zip, info.json avec l'édition sport, rechiffré
        let zip = monivie::decrypt(&vie, pw).unwrap();
        let mut archive = zip::ZipArchive::new(std::io::Cursor::new(zip)).unwrap();
        let mut out = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        for i in 0..archive.len() {
            let mut f = archive.by_index(i).unwrap();
            let name = f.name().unwrap().to_string();
            let mut bytes = Vec::new();
            f.read_to_end(&mut bytes).unwrap();
            if name == "info.json" {
                let mut info: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
                info["edition"] = "sport".into();
                bytes = serde_json::to_vec(&info).unwrap();
            }
            out.start_file(name, opts).unwrap();
            out.write_all(&bytes).unwrap();
        }
        let plain = out.finish().unwrap().into_inner();
        let (it, salt, iv) = (&vie[8..12], &vie[12..28], &vie[28..40]);
        let mut key = [0u8; 32];
        pbkdf2::pbkdf2_hmac::<sha2::Sha256>(pw.as_bytes(), salt, u32::from_be_bytes(it.try_into().unwrap()), &mut key);
        let cipher = aes_gcm::Aes256Gcm::new_from_slice(&key).unwrap();
        let nonce = aes_gcm::Nonce::<aes_gcm::aead::consts::U12>::try_from(iv).unwrap();
        let ct = cipher.encrypt(&nonce, Payload { msg: &plain, aad: b"MONIVIE1" }).unwrap();
        let sport = [&vie[..40], &ct[..]].concat();

        let name = "Moni-sport-2026-12-03_08h30.monivie";
        assert_eq!(Source::detect(name, &sport[..16]), Some(Source::MoniSport));
        assert!(encrypted(Source::MoniSport));
        assert!(matches!(read(Source::MoniSport, &sport, Some("mauvais")), Err(ReadError::WrongPassword(_))));
        let Ok(Loaded::MoniVie(d)) = read(Source::MoniSport, &sport, Some(pw)) else { panic!("lecture Moni-sport") };
        assert!(d.sport);
        let today = NaiveDate::from_ymd_opt(2026, 12, 3).unwrap();
        let r = monivie::report(&d, Period::Year, today, today);
        assert_eq!(r.kpis[0].label, "Séances", "{:?}", r.kpis.iter().map(|k| &k.label).collect::<Vec<_>>());
        // La même sauvegarde vue par Moni-vie : la santé reste en tête
        let Ok(Loaded::MoniVie(v)) = read(Source::MoniVie, &vie, Some(pw)) else { panic!("lecture Moni-vie") };
        assert!(!v.sport);
    }

    /// `ENTREPOT_REFERENCE=1 TZ=Europe/Paris cargo test reference_reports`.
    #[test]
    fn reference_reports() {
        if std::env::var("ENTREPOT_REFERENCE").is_err() {
            return;
        }
        let data_dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/testdata");
        let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../android/app/src/test/resources/reference");
        std::fs::create_dir_all(&out).unwrap();
        let today = NaiveDate::from_ymd_opt(2026, 12, 3).unwrap();
        let files = [
            (Source::NutriFood, "Nutrifood-2026-12-03.json", None),
            (Source::MeloDyx, "MeloDyx-auto-2026-12-01.json", None),
            (Source::MoniVie, "Moni-vie-2026-12-03_08h30.monivie", Some("motdepasse-test")),
        ];
        let days = ["2026-12-01", "2026-12-03", "2026-11-15", "2025-11-24"];
        for (src, file, pw) in files {
            let bytes = std::fs::read(format!("{data_dir}/{file}")).unwrap();
            let Ok(data) = read(src, &bytes, pw) else { panic!("lecture {file}") };
            for period in Period::ALL {
                for day in days {
                    let anchor = NaiveDate::parse_from_str(day, "%Y-%m-%d").unwrap();
                    let r = report(&data, period, anchor, today, false);
                    let name = format!("{}-{}-{day}.json", src.id(), period.id());
                    std::fs::write(out.join(name), serde_json::to_string_pretty(&r).unwrap()).unwrap();
                }
            }
        }
        // Journées incomplètes : objectif relevé pour qu'il y en ait ; écartées (partiel) ou gardées (garde)
        let mut d = nutrifood::parse(&std::fs::read_to_string(format!("{data_dir}/Nutrifood-2026-12-03.json")).unwrap()).unwrap();
        d.goals.kcal = 3000.0;
        for (period, day) in [(Period::Month, "2026-11-15"), (Period::Week, "2026-12-01"), (Period::Year, "2026-12-03")] {
            let anchor = NaiveDate::parse_from_str(day, "%Y-%m-%d").unwrap();
            for (variant, keep) in [("partiel", false), ("garde", true)] {
                let r = nutrifood::report(&d, period, anchor, today, keep);
                std::fs::write(out.join(format!("nutrifood_{variant}-{}-{day}.json", period.id())), serde_json::to_string_pretty(&r).unwrap()).unwrap();
            }
        }
    }
}

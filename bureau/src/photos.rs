//! Photos et vidéos du téléphone, reçues **déjà chiffrées** : l'ordinateur ne les voit jamais en clair.
//! Seul le mot de passe choisi sur le téléphone permet de les déchiffrer (vers un dossier choisi).
//!
//! Format d'un fichier `*.chiffre` (écrit par le téléphone, `android/.../data/PhotoCrypto.kt`) :
//! `ENTPHOT1` | itérations (4, gros-boutiste) | sel (16) | taille de bloc (4) | préfixe de nonce (8),
//! puis des blocs AES-256-GCM : le bloc n° i chiffre `taille de bloc` octets (le dernier en a moins,
//! éventuellement 0), avec le nonce `préfixe | i` (4 octets) et les données associées
//! `ENTPHOT1 | i | dernier (0 ou 1)`. Clé : PBKDF2-HMAC-SHA256(mot de passe, sel, itérations).
//! Un bloc retiré, déplacé ou tronqué est détecté (le dernier est marqué).

use aes_gcm::aead::{Aead, KeyInit, Payload};
use std::collections::HashMap;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

pub const MAGIC: &[u8; 8] = b"ENTPHOT1";
pub const HEADER: usize = 40;
pub const SUFFIX: &str = ".chiffre";
const TAG: usize = 16;

#[derive(Debug)]
pub enum Error {
    NotEncrypted,
    WrongPassword,
    Damaged(String),
    Io(io::Error),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::NotEncrypted => write!(f, "ce n'est pas une photo chiffrée par DomoTech"),
            Error::WrongPassword => write!(f, "mot de passe incorrect"),
            Error::Damaged(w) => write!(f, "fichier abîmé ({w})"),
            Error::Io(e) => write!(f, "{e}"),
        }
    }
}

impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        Error::Io(e)
    }
}

pub struct Header {
    pub iterations: u32,
    pub salt: [u8; 16],
    pub chunk: usize,
    pub prefix: [u8; 8],
}

pub fn header(b: &[u8]) -> Result<Header, Error> {
    if b.len() < HEADER || &b[..8] != MAGIC {
        return Err(Error::NotEncrypted);
    }
    let iterations = u32::from_be_bytes(b[8..12].try_into().unwrap());
    let chunk = u32::from_be_bytes(b[28..32].try_into().unwrap()) as usize;
    if !(1_000..=10_000_000).contains(&iterations) || !(1024..=16 << 20).contains(&chunk) {
        return Err(Error::Damaged("en-tête".into()));
    }
    Ok(Header { iterations, salt: b[12..28].try_into().unwrap(), chunk, prefix: b[32..40].try_into().unwrap() })
}

/// (sel, itérations) → clé
type KeyCache = HashMap<([u8; 16], u32), [u8; 32]>;

/// Clés déjà calculées (une par sel) : le calcul est volontairement lent, on ne le refait pas à chaque photo.
/// Partageable entre plusieurs fils (la galerie déchiffre plusieurs vignettes à la fois).
#[derive(Default)]
pub struct Keys {
    password: String,
    cache: std::sync::Mutex<KeyCache>,
}

impl Keys {
    pub fn new(password: &str) -> Keys {
        Keys { password: password.to_string(), cache: Default::default() }
    }

    fn get(&self, salt: [u8; 16], it: u32) -> [u8; 32] {
        // Calcul fait sous le verrou : deux fils ne refont pas le même calcul lent
        let mut cache = self.cache.lock().unwrap_or_else(|e| e.into_inner());
        *cache.entry((salt, it)).or_insert_with(|| {
            let mut k = [0u8; 32];
            pbkdf2::pbkdf2_hmac::<sha2::Sha256>(self.password.as_bytes(), &salt, it, &mut k);
            k
        })
    }
}

fn aad(i: u32, last: bool) -> [u8; 13] {
    let mut a = [0u8; 13];
    a[..8].copy_from_slice(MAGIC);
    a[8..12].copy_from_slice(&i.to_be_bytes());
    a[12] = last as u8;
    a
}

fn nonce(prefix: &[u8; 8], i: u32) -> [u8; 12] {
    let mut n = [0u8; 12];
    n[..8].copy_from_slice(prefix);
    n[8..].copy_from_slice(&i.to_be_bytes());
    n
}

/// Lit autant que possible (jusqu'à remplir [buf] ou la fin du fichier).
fn fill(r: &mut impl Read, buf: &mut [u8]) -> io::Result<usize> {
    let mut n = 0;
    while n < buf.len() {
        match r.read(&mut buf[n..])? {
            0 => break,
            k => n += k,
        }
    }
    Ok(n)
}

/// Déchiffre [input] vers [out], bloc par bloc (une vidéo de plusieurs Go ne tient pas en mémoire).
pub fn decrypt(input: &mut impl Read, out: &mut impl Write, keys: &Keys) -> Result<u64, Error> {
    let mut head = [0u8; HEADER];
    if fill(input, &mut head)? < HEADER {
        return Err(Error::NotEncrypted);
    }
    let h = header(&head)?;
    let cipher = aes_gcm::Aes256Gcm::new_from_slice(&keys.get(h.salt, h.iterations)).map_err(|e| Error::Damaged(e.to_string()))?;
    let size = h.chunk + TAG;
    // Un octet d'avance pour savoir si le bloc lu est le dernier
    let mut cur = vec![0u8; size];
    let mut next = vec![0u8; size];
    let mut n = fill(input, &mut cur)?;
    let mut total = 0u64;
    let mut i: u32 = 0;
    loop {
        if n < TAG {
            return Err(Error::Damaged("fichier tronqué".into()));
        }
        let m = if n == size { fill(input, &mut next)? } else { 0 };
        let last = m == 0;
        let nn = nonce(&h.prefix, i);
        let plain = cipher
            .decrypt(&aes_gcm::Nonce::<aes_gcm::aead::consts::U12>::try_from(&nn[..]).unwrap(), Payload { msg: &cur[..n], aad: &aad(i, last) })
            .map_err(|_| if i == 0 { Error::WrongPassword } else { Error::Damaged(format!("bloc {i}")) })?;
        out.write_all(&plain)?;
        total += plain.len() as u64;
        if last {
            return Ok(total);
        }
        std::mem::swap(&mut cur, &mut next);
        n = m;
        i = i.checked_add(1).ok_or_else(|| Error::Damaged("trop de blocs".into()))?;
    }
}

/// Le mot de passe ouvre-t-il ce fichier ? (seul le premier bloc est déchiffré)
pub fn check(path: &Path, keys: &Keys) -> Result<(), Error> {
    let mut f = fs::File::open(path)?;
    let mut head = [0u8; HEADER];
    if fill(&mut f, &mut head)? < HEADER {
        return Err(Error::NotEncrypted);
    }
    let h = header(&head)?;
    let mut first = vec![0u8; h.chunk + TAG + 1];
    let n = fill(&mut f, &mut first)?;
    let (n, last) = if n == first.len() { (n - 1, false) } else { (n, true) };
    let cipher = aes_gcm::Aes256Gcm::new_from_slice(&keys.get(h.salt, h.iterations)).map_err(|e| Error::Damaged(e.to_string()))?;
    let nn = nonce(&h.prefix, 0);
    cipher
        .decrypt(&aes_gcm::Nonce::<aes_gcm::aead::consts::U12>::try_from(&nn[..]).unwrap(), Payload { msg: &first[..n], aad: &aad(0, last) })
        .map(|_| ())
        .map_err(|_| Error::WrongPassword)
}

const MONTHS: [&str; 12] = ["Janvier", "Février", "Mars", "Avril", "Mai", "Juin", "Juillet", "Août", "Septembre", "Octobre", "Novembre", "Décembre"];

/// « 2026 / 12 - Décembre » : le dossier d'un jour.
pub fn month_dir(d: chrono::NaiveDate) -> PathBuf {
    use chrono::Datelike;
    PathBuf::from(format!("{:04}", d.year())).join(format!("{:02} - {}", d.month(), MONTHS[d.month0() as usize]))
}

/// Une photo gardée sur l'ordinateur.
#[derive(Clone, Debug, serde::Serialize)]
pub struct Stored {
    /// Nom d'origine (sans « .chiffre »)
    pub nom: String,
    pub taille: u64,
    #[serde(skip)]
    pub path: PathBuf,
}

/// Toutes les photos chiffrées sous [dir] (année / mois).
pub fn list(dir: &Path) -> Vec<Stored> {
    fn walk(d: &Path, depth: usize, out: &mut Vec<Stored>) {
        let Ok(rd) = fs::read_dir(d) else { return };
        for e in rd.flatten() {
            let p = e.path();
            let name = e.file_name().to_string_lossy().into_owned();
            if p.is_dir() {
                if depth < 3 && !name.starts_with('.') {
                    walk(&p, depth + 1, out);
                }
            } else if let Some(orig) = name.strip_suffix(SUFFIX) {
                out.push(Stored { nom: orig.to_string(), taille: e.metadata().map(|m| m.len()).unwrap_or(0), path: p });
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, 0, &mut out);
    out.sort_by(|a, b| a.path.cmp(&b.path));
    out
}

/// Déchiffre toutes les photos de [from] vers [to] (même rangement année / mois). Les photos déjà
/// déchiffrées (même nom, même dossier) sont passées. [progress] reçoit (fait, total).
pub fn export(from: &Path, to: &Path, password: &str, mut progress: impl FnMut(usize, usize)) -> Result<(usize, usize), Error> {
    let all = list(from);
    let keys = Keys::new(password);
    if let Some(first) = all.first() {
        check(&first.path, &keys)?;
    }
    let (mut done, mut failed) = (0, 0);
    for (i, s) in all.iter().enumerate() {
        progress(i, all.len());
        let rel = s.path.parent().and_then(|p| p.strip_prefix(from).ok()).map(Path::to_path_buf).unwrap_or_default();
        let dest_dir = to.join(rel);
        let dest = dest_dir.join(&s.nom);
        if dest.exists() {
            continue;
        }
        fs::create_dir_all(&dest_dir)?;
        let tmp = dest_dir.join(format!(".{}.part", s.nom));
        let r = (|| -> Result<(), Error> {
            let mut input = io::BufReader::new(fs::File::open(&s.path)?);
            let mut out = io::BufWriter::new(fs::File::create(&tmp)?);
            decrypt(&mut input, &mut out, &keys)?;
            out.flush()?;
            drop(out);
            fs::rename(&tmp, &dest)?;
            Ok(())
        })();
        match r {
            Ok(()) => done += 1,
            Err(_) => {
                let _ = fs::remove_file(&tmp);
                failed += 1;
            }
        }
    }
    progress(all.len(), all.len());
    Ok((done, failed))
}

/// Une vidéo (d'après l'extension du nom d'origine) : pas de vignette, lue par le lecteur de l'ordinateur.
pub fn is_video(name: &str) -> bool {
    let ext = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    matches!(ext.as_str(), "mp4" | "mov" | "3gp" | "3g2" | "mkv" | "webm" | "avi" | "m4v" | "mts" | "m2ts" | "wmv")
}

/// Toute la photo déchiffrée, en mémoire (pour l'afficher ; rien n'est écrit sur le disque).
pub fn decrypt_file(path: &Path, keys: &Keys) -> Result<Vec<u8>, Error> {
    let mut input = io::BufReader::new(fs::File::open(path)?);
    let mut out = Vec::with_capacity(fs::metadata(path).map(|m| m.len() as usize).unwrap_or(0));
    decrypt(&mut input, &mut out, keys)?;
    Ok(out)
}

/// Déchiffre [path] vers le fichier [dest] (écrit à côté puis renommé : jamais de fichier à moitié écrit).
pub fn decrypt_to(path: &Path, dest: &Path, keys: &Keys) -> Result<(), Error> {
    let dir = dest.parent().unwrap_or(Path::new("."));
    fs::create_dir_all(dir)?;
    let tmp = dir.join(format!(".{}.part", dest.file_name().unwrap_or_default().to_string_lossy()));
    let r = (|| -> Result<(), Error> {
        let mut input = io::BufReader::new(fs::File::open(path)?);
        let mut out = io::BufWriter::new(fs::File::create(&tmp)?);
        decrypt(&mut input, &mut out, keys)?;
        out.flush()?;
        drop(out);
        fs::rename(&tmp, dest)?;
        Ok(())
    })();
    if r.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    r
}

/// [dir]/[name], ou « nom (2).ext », « nom (3).ext »… si le nom est déjà pris.
pub fn free_name(dir: &Path, name: &str) -> PathBuf {
    let first = dir.join(name);
    if !first.exists() {
        return first;
    }
    let (stem, ext) = match name.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() => (s.to_string(), format!(".{e}")),
        _ => (name.to_string(), String::new()),
    };
    (2..).map(|i| dir.join(format!("{stem} ({i}){ext}"))).find(|p| !p.exists()).unwrap()
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// Chiffre comme le téléphone (pour les tests) ; le vrai code est en Kotlin.
    pub fn encrypt(plain: &[u8], password: &str, chunk: usize) -> Vec<u8> {
        let (salt, prefix, it) = ([7u8; 16], [9u8; 8], 1000u32);
        let mut key = [0u8; 32];
        pbkdf2::pbkdf2_hmac::<sha2::Sha256>(password.as_bytes(), &salt, it, &mut key);
        let cipher = aes_gcm::Aes256Gcm::new_from_slice(&key).unwrap();
        let mut out = MAGIC.to_vec();
        out.extend_from_slice(&it.to_be_bytes());
        out.extend_from_slice(&salt);
        out.extend_from_slice(&(chunk as u32).to_be_bytes());
        out.extend_from_slice(&prefix);
        let n = plain.len() / chunk + 1;
        for i in 0..n {
            let part = &plain[i * chunk..((i + 1) * chunk).min(plain.len())];
            let nn = nonce(&prefix, i as u32);
            out.extend(cipher.encrypt(&aes_gcm::Nonce::<aes_gcm::aead::consts::U12>::try_from(&nn[..]).unwrap(), Payload { msg: part, aad: &aad(i as u32, i == n - 1) }).unwrap());
        }
        out
    }

    #[test]
    fn round_trip_and_tampering() {
        for len in [0usize, 1, 1023, 1024, 1025, 5000] {
            let plain: Vec<u8> = (0..len).map(|i| (i * 31 % 251) as u8).collect();
            let enc = encrypt(&plain, "secret", 1024);
            let mut out = Vec::new();
            assert_eq!(decrypt(&mut &enc[..], &mut out, &Keys::new("secret")).unwrap(), len as u64);
            assert_eq!(out, plain, "longueur {len}");
            assert!(matches!(decrypt(&mut &enc[..], &mut Vec::new(), &Keys::new("faux")), Err(Error::WrongPassword)));
            if len > 1024 {
                // Dernier bloc retiré : détecté
                let cut = &enc[..HEADER + 1024 + TAG];
                assert!(decrypt(&mut &cut[..], &mut Vec::new(), &Keys::new("secret")).is_err());
            }
        }
        assert!(matches!(decrypt(&mut &b"pas chiffre du tout, non non non non non"[..], &mut Vec::new(), &Keys::new("x")), Err(Error::NotEncrypted)));
    }

    #[test]
    fn decrypts_what_the_phone_wrote() {
        // Écrit par le code Kotlin du téléphone (PhotoCryptoTest), mot de passe « photos-test »
        let enc = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/testdata/photo-telephone.jpg.chiffre")).unwrap();
        let mut out = Vec::new();
        decrypt(&mut &enc[..], &mut out, &Keys::new("photos-test")).unwrap();
        assert_eq!(out.len(), 3000);
        assert!(out.iter().enumerate().all(|(i, b)| *b == (i % 256) as u8));
    }

    #[test]
    fn exports_by_month() {
        let tmp = tempfile::tempdir().unwrap();
        let from = tmp.path().join("Photos");
        let d = from.join(month_dir(chrono::NaiveDate::from_ymd_opt(2026, 12, 4).unwrap()));
        fs::create_dir_all(&d).unwrap();
        fs::write(d.join("IMG_1.jpg.chiffre"), encrypt(b"photo une", "pw", 1024)).unwrap();
        fs::write(d.join("IMG_2.jpg.chiffre"), encrypt(b"photo deux", "pw", 1024)).unwrap();
        assert!(matches!(export(&from, &tmp.path().join("x"), "mauvais", |_, _| {}), Err(Error::WrongPassword)));
        let to = tmp.path().join("Clair");
        assert_eq!(export(&from, &to, "pw", |_, _| {}).unwrap(), (2, 0));
        assert_eq!(fs::read(to.join("2026/12 - Décembre/IMG_2.jpg")).unwrap(), b"photo deux");
        // Deuxième fois : rien à refaire
        assert_eq!(export(&from, &to, "pw", |_, _| {}).unwrap(), (0, 0));
    }

    #[test]
    fn single_file_helpers() {
        let tmp = tempfile::tempdir().unwrap();
        let enc = tmp.path().join("IMG_3.jpg.chiffre");
        fs::write(&enc, encrypt(b"photo trois", "pw", 1024)).unwrap();
        let keys = Keys::new("pw");
        assert_eq!(decrypt_file(&enc, &keys).unwrap(), b"photo trois");
        let out = tmp.path().join("sortie");
        let d1 = free_name(&out, "IMG_3.jpg");
        decrypt_to(&enc, &d1, &keys).unwrap();
        assert_eq!(free_name(&out, "IMG_3.jpg"), out.join("IMG_3 (2).jpg"));
        assert!(matches!(decrypt_to(&enc, &out.join("x.jpg"), &Keys::new("faux")), Err(Error::WrongPassword)));
        assert!(!out.join("x.jpg").exists() && !out.join(".x.jpg.part").exists());
        assert!(is_video("VID_1.MP4") && is_video("a.mov") && !is_video("IMG.jpg") && !is_video("sans"));
    }
}

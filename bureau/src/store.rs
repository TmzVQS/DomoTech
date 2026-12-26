//! Rangement des sauvegardes : reconnaître d'où vient un fichier, le ranger au
//! bon endroit, ne jamais garder un fichier à moitié reçu, garder tout l'historique.

use sha2::{Digest, Sha256};
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

/// Les applis dont on reçoit les sauvegardes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Source {
    MoniVie,
    /// Appli sport de Moni-vie : même format de sauvegarde, reconnue à son nom.
    MoniSport,
    MeloDyx,
    NutriFood,
    Medifiche,
    Calendrimoi,
}

impl Source {
    pub const ALL: [Source; 6] = [Source::MoniVie, Source::MoniSport, Source::MeloDyx, Source::NutriFood, Source::Medifiche, Source::Calendrimoi];

    /// Applis dont l'ordinateur sait calculer les statistiques (les autres sont seulement gardées).
    pub fn has_stats(self) -> bool {
        matches!(self, Source::MoniVie | Source::MoniSport | Source::MeloDyx | Source::NutriFood)
    }

    /// Identifiant dans les adresses (`/v1/depot/monivie/…`).
    pub fn id(self) -> &'static str {
        match self {
            Source::MoniVie => "monivie",
            Source::MoniSport => "monisport",
            Source::MeloDyx => "melodyx",
            Source::NutriFood => "nutrifood",
            Source::Medifiche => "medifiche",
            Source::Calendrimoi => "calendrimoi",
        }
    }

    /// Nom affiché, et nom du dossier.
    pub fn label(self) -> &'static str {
        match self {
            Source::MoniVie => "Moni-vie",
            Source::MoniSport => "Moni-sport",
            Source::MeloDyx => "MeloDyx",
            Source::NutriFood => "NutriFood",
            Source::Medifiche => "Medifiche",
            Source::Calendrimoi => "Calendrimoi",
        }
    }

    pub fn from_id(id: &str) -> Option<Source> {
        Source::ALL.into_iter().find(|s| s.id() == id)
    }

    /// Reconnaît une sauvegarde à son contenu (début du fichier), puis à son nom.
    pub fn detect(name: &str, head: &[u8]) -> Option<Source> {
        let lower = name.to_lowercase();
        // Moni-sport écrit le même format que Moni-vie : seul le nom les distingue
        if lower.starts_with("moni-sport") && lower.ends_with(".monivie") {
            return Some(Source::MoniSport);
        }
        if head.starts_with(b"MONIVIE1") {
            return Some(Source::MoniVie);
        }
        if head.starts_with(b"MEDIFIC1") {
            return Some(Source::Medifiche);
        }
        if head.starts_with(b"CALMOI01") {
            return Some(Source::Calendrimoi);
        }
        let text = String::from_utf8_lossy(&head[..head.len().min(4096)]);
        let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
        if compact.contains("\"format\":\"melodyx-backup\"") {
            return Some(Source::MeloDyx);
        }
        if compact.contains("\"type\":\"nutrifood-sauvegarde\"") {
            return Some(Source::NutriFood);
        }
        if lower.starts_with("moni-vie") && lower.ends_with(".monivie") {
            Some(Source::MoniVie)
        } else if lower.starts_with("melodyx") && lower.ends_with(".json") {
            Some(Source::MeloDyx)
        } else if lower.starts_with("nutrifood") && lower.ends_with(".json") {
            Some(Source::NutriFood)
        } else if lower.starts_with("medifiche") && lower.ends_with(".medifiche") {
            Some(Source::Medifiche)
        } else if lower.starts_with("calendrimoi") && lower.ends_with(".sauvegarde") {
            Some(Source::Calendrimoi)
        } else {
            None
        }
    }
}

/// Un nom de fichier sans danger : pas de dossier, pas de « .. », pas de caractère de contrôle.
pub fn safe_name(name: &str) -> Option<String> {
    let n = name.trim();
    if n.is_empty() || n.len() > 200 || n == "." || n == ".." || n.starts_with('.') {
        return None;
    }
    if n.chars().any(|c| c == '/' || c == '\\' || c == ':' || c.is_control()) {
        return None;
    }
    Some(n.to_string())
}

/// Date tirée du nom (`…2026-12-03…`), sinon aujourd'hui.
pub fn day_of(name: &str) -> chrono::NaiveDate {
    let b = name.as_bytes();
    for i in 0..b.len().saturating_sub(9) {
        let Some(s) = name.get(i..i + 10) else { continue };
        if let Ok(d) = chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d")
            && (2000..=2200).contains(&chrono::Datelike::year(&d))
        {
            return d;
        }
    }
    chrono::Local::now().date_naive()
}

const MONTHS: [&str; 12] = ["Janvier", "Février", "Mars", "Avril", "Mai", "Juin", "Juillet", "Août", "Septembre", "Octobre", "Novembre", "Décembre"];
const MONTHS_SHORT: [&str; 12] = ["janv.", "févr.", "mars", "avr.", "mai", "juin", "juil.", "août", "sept.", "oct.", "nov.", "déc."];

/// Dossiers année / mois / semaine d'un jour : « 2026 », « 12 - Décembre », « Semaine 49 (30 nov. - 6 déc.) ».
/// Le numéro devant le mois et la semaine garde les dossiers dans l'ordre.
pub fn calendar_dirs(d: chrono::NaiveDate) -> (String, String, String) {
    use chrono::Datelike;
    let monday = d - chrono::Days::new(d.weekday().num_days_from_monday() as u64);
    let sunday = monday + chrono::Days::new(6);
    let week = format!(
        "Semaine {:02} ({} {} - {} {})",
        d.iso_week().week(),
        monday.day(),
        MONTHS_SHORT[monday.month0() as usize],
        sunday.day(),
        MONTHS_SHORT[sunday.month0() as usize]
    );
    (format!("{:04}", d.year()), format!("{:02} - {}", d.month(), MONTHS[d.month0() as usize]), week)
}

/// Date (année, mois) tirée du nom (`…2026-12-03…`), sinon aujourd'hui.
pub fn date_of(name: &str) -> (i32, u32) {
    let b = name.as_bytes();
    for i in 0..b.len().saturating_sub(9) {
        let s = &name[i..i + 10];
        let ok = s.as_bytes().iter().enumerate().all(|(k, c)| if k == 4 || k == 7 { *c == b'-' } else { c.is_ascii_digit() });
        if ok
            && let (Ok(y), Ok(m)) = (s[0..4].parse::<i32>(), s[5..7].parse::<u32>())
                && (2000..=2200).contains(&y) && (1..=12).contains(&m) {
                    return (y, m);
                }
    }
    use chrono::Datelike;
    let now = chrono::Local::now();
    (now.year(), now.month())
}

pub fn sha256_hex(data: &[u8]) -> String {
    hex::encode(Sha256::digest(data))
}

pub fn sha256_file(path: &Path) -> io::Result<String> {
    let mut f = fs::File::open(path)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(hex::encode(h.finalize()))
}

/// Un fichier déjà rangé.
#[derive(Clone, Debug, serde::Serialize, PartialEq)]
pub struct Stored {
    #[serde(rename = "nom")]
    pub name: String,
    #[serde(rename = "taille")]
    pub size: u64,
    pub sha256: String,
}

/// Résultat d'un dépôt.
#[derive(Debug, PartialEq)]
pub enum Outcome {
    /// Nouveau fichier rangé.
    Created(PathBuf),
    /// Déjà là, identique : rien à faire.
    AlreadyThere(PathBuf),
    /// Même nom mais contenu différent : gardé sous un autre nom (« nom (2) »).
    Renamed(PathBuf),
    /// Même nom, nouvelle version (sauvegarde du jour rafraîchie sur le téléphone) : remplace l'ancienne.
    Replaced(PathBuf),
}

impl Outcome {
    pub fn path(&self) -> &Path {
        match self {
            Outcome::Created(p) | Outcome::AlreadyThere(p) | Outcome::Renamed(p) | Outcome::Replaced(p) => p,
        }
    }
}

/// Le dossier de l'Entrepôt sur l'ordinateur.
#[derive(Clone, Debug)]
pub struct Store {
    /// Partagé entre le serveur, le dossier surveillé et la fenêtre : un déplacement vaut pour tous.
    root: std::sync::Arc<std::sync::RwLock<PathBuf>>,
}

impl Store {
    pub fn new(root: impl Into<PathBuf>) -> Store {
        Store { root: std::sync::Arc::new(std::sync::RwLock::new(root.into())) }
    }

    pub fn root(&self) -> PathBuf {
        self.root.read().unwrap().clone()
    }

    /// Déplace tout l'Entrepôt vers `new` (créé s'il n'existe pas) puis s'y installe.
    pub fn move_to(&self, new: &Path) -> io::Result<()> {
        let old = self.root();
        move_root(&old, new)?;
        *self.root.write().unwrap() = new.to_path_buf();
        self.ensure()
    }

    /// Dossier où l'on dépose des sauvegardes à la main.
    pub fn inbox(&self) -> PathBuf {
        self.root().join("À ranger")
    }

    /// Photos et vidéos du téléphone, chiffrées (rangées par année / mois).
    pub fn photos_dir(&self) -> PathBuf {
        self.root().join("Photos")
    }

    pub fn source_dir(&self, s: Source) -> PathBuf {
        self.root().join(s.label())
    }

    /// Dossier de rangement : NutriFood/2026/12 - Décembre/Semaine 49 (30 nov. - 6 déc.)/
    pub fn dir_for(&self, s: Source, name: &str) -> PathBuf {
        let (y, m, w) = calendar_dirs(day_of(name));
        self.source_dir(s).join(y).join(m).join(w)
    }

    /// Remet à sa place toute sauvegarde mal rangée : laissée à l'ancienne place (versions 1.0.0 à 1.0.2),
    /// posée à la racine de l'Entrepôt, dans le dossier d'une autre appli (Moni-vie dans MeloDyx…) ou
    /// dans un sous-dossier quelconque. Chaque fichier est reconnu par son nom ou son contenu, puis rangé
    /// dans `appli / année / mois / semaine`. Un doublon identique est simplement effacé ; les fichiers
    /// qui ne sont pas des sauvegardes ne sont jamais touchés. Renvoie le nombre de fichiers rangés.
    pub fn reorganize(&self) -> usize {
        let root = self.root();
        clean_parts(&root, 0);
        let mut files: Vec<PathBuf> = Source::ALL.iter().flat_map(|s| self.files(*s)).collect();
        if let Ok(rd) = fs::read_dir(&root) {
            files.extend(rd.flatten().map(|e| e.path()).filter(|p| p.is_file()));
        }
        let stops: Vec<PathBuf> = Source::ALL.iter().map(|s| self.source_dir(*s)).chain([root.clone(), self.inbox()]).collect();
        let mut moved = 0;
        for p in files {
            let Some(name) = p.file_name().map(|n| n.to_string_lossy().into_owned()) else { continue };
            if name.starts_with('.') || name.ends_with(".part") || name == "journal.log" {
                continue;
            }
            let mut head = [0u8; 64];
            let n = fs::File::open(&p).and_then(|mut f| f.read(&mut head)).unwrap_or(0);
            let Some(src) = Source::detect(&name, &head[..n]) else { continue };
            let dir = self.dir_for(src, &name);
            if p.parent() == Some(dir.as_path()) || fs::create_dir_all(&dir).is_err() {
                continue;
            }
            let target = dir.join(&name);
            let same = |q: &Path| sha256_file(q).ok().is_some_and(|h| sha256_file(&p).ok() == Some(h));
            let done = if !target.exists() {
                move_file(&p, &target).is_ok()
            } else if same(&target) {
                fs::remove_file(&p).is_ok()
            } else {
                let other = free_name(&dir, &name, |q| same(q));
                if other.exists() { fs::remove_file(&p).is_ok() } else { move_file(&p, &other).is_ok() }
            };
            if done {
                moved += 1;
                // Dossiers devenus vides : effacés (remove_dir échoue s'il reste quelque chose)
                let mut d = p.parent().map(Path::to_path_buf);
                while let Some(x) = d {
                    if stops.contains(&x) || fs::remove_dir(&x).is_err() {
                        break;
                    }
                    d = x.parent().map(Path::to_path_buf);
                }
            }
        }
        moved
    }

    pub fn ensure(&self) -> io::Result<()> {
        fs::create_dir_all(self.inbox())?;
        for s in Source::ALL {
            fs::create_dir_all(self.source_dir(s))?;
        }
        Ok(())
    }

    /// Tous les fichiers rangés d'une appli (sans les fichiers en cours de réception).
    pub fn files(&self, s: Source) -> Vec<PathBuf> {
        let mut out = Vec::new();
        fn walk(d: &Path, out: &mut Vec<PathBuf>) {
            if let Ok(rd) = fs::read_dir(d) {
                for e in rd.flatten() {
                    let p = e.path();
                    if p.is_dir() {
                        walk(&p, out);
                    } else if let Some(n) = p.file_name().and_then(|n| n.to_str())
                        && !n.ends_with(".part") && !n.starts_with('.') {
                            out.push(p);
                        }
                }
            }
        }
        walk(&self.source_dir(s), &mut out);
        out.sort();
        out
    }

    /// La plus récente sauvegarde de chaque appareil (MeloDyx Android et iPhone envoient chacun la leur :
    /// `MeloDyx-auto-AAAA-MM-JJ.json`, `MeloDyx-iPhone-AAAA-MM-JJ.json`).
    pub fn latest_per_device(&self, s: Source) -> Vec<PathBuf> {
        let mut best: std::collections::BTreeMap<String, (String, Option<std::time::SystemTime>, PathBuf)> = Default::default();
        for p in self.files(s) {
            let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let key = (name_stamp(&name), fs::metadata(&p).and_then(|m| m.modified()).ok());
            let dev = device_of(&name);
            if best.get(&dev).is_none_or(|b| (b.0.clone(), b.1) < key) {
                best.insert(dev, (key.0, key.1, p));
            }
        }
        best.into_values().map(|b| b.2).collect()
    }

    /// Ce que l'ordinateur a déjà (pour que le téléphone n'envoie que ce qui manque).
    pub fn inventory(&self, s: Source) -> Vec<Stored> {
        self.files(s)
            .into_iter()
            .filter_map(|p| {
                let size = fs::metadata(&p).ok()?.len();
                Some(Stored { name: p.file_name()?.to_string_lossy().into_owned(), size, sha256: sha256_file(&p).ok()? })
            })
            .collect()
    }

    /// La sauvegarde la plus récente d'une appli (d'après la date dans le nom, puis la date du fichier).
    pub fn latest(&self, s: Source) -> Option<PathBuf> {
        self.files(s).into_iter().max_by_key(|p| {
            let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let modified = fs::metadata(p).and_then(|m| m.modified()).ok();
            (name_stamp(&name), modified)
        })
    }

    /// Range un fichier reçu (déjà écrit et vérifié dans `part`) sous `name`.
    /// `part` est déplacé ou supprimé dans tous les cas.
    /// Avec [replace] (envois du téléphone) : une nouvelle version du même fichier remplace l'ancienne, et
    /// une sauvegarde plus récente du même jour remplace les précédentes (une par jour et par appli).
    /// Sans (dépôt à la main dans « À ranger ») : en cas de doute, les deux sont gardées.
    pub fn commit(&self, s: Source, name: &str, part: &Path, sha: &str, replace: bool) -> io::Result<Outcome> {
        let dir = self.dir_for(s, name);
        fs::create_dir_all(&dir)?;
        let target = dir.join(name);
        if replace {
            self.drop_older_same_day(s, &dir, name);
        }
        if target.exists() {
            if sha256_file(&target)? == sha {
                fs::remove_file(part)?;
                return Ok(Outcome::AlreadyThere(target));
            }
            if replace {
                move_file(part, &target)?;
                return Ok(Outcome::Replaced(target));
            }
            // Même nom, contenu différent : on garde les deux
            let other = free_name(&dir, name, |p| sha256_file(p).map(|h| h == sha).unwrap_or(false));
            if other.exists() {
                fs::remove_file(part)?;
                return Ok(Outcome::AlreadyThere(other));
            }
            move_file(part, &other)?;
            return Ok(Outcome::Renamed(other));
        }
        move_file(part, &target)?;
        Ok(Outcome::Created(target))
    }

    /// Sauvegardes plus anciennes du même jour et de la même appli (Moni-vie : l'heure est dans le nom).
    fn drop_older_same_day(&self, s: Source, dir: &Path, name: &str) {
        let day = day_of(name);
        let stamp = name_stamp(name);
        let Ok(rd) = fs::read_dir(dir) else { return };
        for e in rd.flatten() {
            let p = e.path();
            let Some(n) = p.file_name().map(|n| n.to_string_lossy().into_owned()) else { continue };
            if n == name || n.ends_with(".part") || n.contains(" (") || Source::detect(&n, &[]) != Some(s) {
                continue;
            }
            // Seulement les sauvegardes du même appareil (celle de l'iPhone ne remplace pas celle d'Android)
            if day_of(&n) == day && name_stamp(&n) < stamp && device_of(&n) == device_of(name) {
                let _ = fs::remove_file(&p);
            }
        }
    }

    /// Reçoit des octets complets (tests, petits fichiers) : écrit en `.part`, vérifie, range.
    pub fn put_bytes(&self, s: Source, name: &str, data: &[u8], expected_sha: Option<&str>) -> io::Result<Outcome> {
        let sha = sha256_hex(data);
        if let Some(e) = expected_sha
            && !e.eq_ignore_ascii_case(&sha) {
                return Err(io::Error::new(io::ErrorKind::InvalidData, "empreinte SHA-256 différente : fichier abîmé pendant l'envoi"));
            }
        let dir = self.dir_for(s, name);
        fs::create_dir_all(&dir)?;
        let part = dir.join(format!("{name}.part"));
        {
            let mut f = fs::File::create(&part)?;
            f.write_all(data)?;
            f.sync_all()?;
        }
        self.commit(s, name, &part, &sha, false)
    }

    /// Range un fichier déposé à la main dans « À ranger ». `None` si on ne sait pas d'où il vient.
    pub fn sort_inbox_file(&self, path: &Path) -> io::Result<Option<(Source, Outcome)>> {
        let name = match path.file_name().and_then(|n| n.to_str()).and_then(safe_name) {
            Some(n) => n,
            None => return Ok(None),
        };
        let mut head = vec![0u8; 4096];
        let n = fs::File::open(path)?.read(&mut head)?;
        head.truncate(n);
        let Some(s) = Source::detect(&name, &head) else { return Ok(None) };
        let sha = sha256_file(path)?;
        // Copie en .part puis rangement : l'original n'est retiré qu'une fois rangé
        let dir = self.dir_for(s, &name);
        fs::create_dir_all(&dir)?;
        let part = dir.join(format!("{name}.part"));
        fs::copy(path, &part)?;
        let out = self.commit(s, &name, &part, &sha, false)?;
        fs::remove_file(path)?;
        Ok(Some((s, out)))
    }
}

/// Dossier de l'Entrepôt dans l'emplacement choisi : « <choisi>/Entrepôt MacDroid »,
/// sauf si l'utilisateur a choisi un dossier qui porte déjà ce nom.
pub fn target_in(chosen: &Path) -> PathBuf {
    if chosen.file_name().is_some_and(|n| n.to_string_lossy() == "Entrepôt MacDroid") { chosen.to_path_buf() } else { chosen.join("Entrepôt MacDroid") }
}

fn other_error(msg: &str) -> io::Error {
    io::Error::other(msg.to_string())
}

/// Déplace le dossier `old` vers `new` : renommage s'ils sont sur le même disque, sinon copie
/// complète vérifiée (tailles) puis suppression de l'ancien. Rien n'est supprimé si la copie échoue.
pub fn move_root(old: &Path, new: &Path) -> io::Result<()> {
    if new == old {
        return Ok(());
    }
    if new.starts_with(old) {
        return Err(other_error("Le nouvel emplacement ne peut pas être à l'intérieur du dossier actuel."));
    }
    if new.exists() && fs::read_dir(new)?.flatten().any(|e| !e.file_name().to_string_lossy().starts_with('.')) {
        return Err(other_error("Ce dossier n'est pas vide : choisis un dossier vide, ou l'endroit où le créer."));
    }
    if let Some(parent) = new.parent() {
        fs::create_dir_all(parent)?;
    }
    if !old.exists() {
        return fs::create_dir_all(new);
    }
    if new.exists() {
        let _ = fs::remove_dir_all(new); // vide (seulement des fichiers cachés du système)
    }
    if fs::rename(old, new).is_ok() {
        return Ok(());
    }
    // Autre disque : copie, vérification, puis suppression de l'ancien
    fn copy_dir(from: &Path, to: &Path, n: &mut (u64, u64)) -> io::Result<()> {
        fs::create_dir_all(to)?;
        for e in fs::read_dir(from)? {
            let e = e?;
            let (src, dst) = (e.path(), to.join(e.file_name()));
            if e.file_type()?.is_dir() {
                copy_dir(&src, &dst, n)?;
            } else if !e.file_name().to_string_lossy().ends_with(".part") {
                let len = fs::copy(&src, &dst)?;
                if len != fs::metadata(&src)?.len() {
                    return Err(other_error("copie incomplète"));
                }
                n.0 += 1;
                n.1 += len;
            }
        }
        Ok(())
    }
    let mut copied = (0, 0);
    if let Err(e) = copy_dir(old, new, &mut copied) {
        let _ = fs::remove_dir_all(new);
        return Err(e);
    }
    fs::remove_dir_all(old)
}

/// Clé de tri chronologique tirée du nom (« 2026-12-03 », « 08h30 »).
/// L'appareil d'une sauvegarde : le nom avant la date (« melodyx-auto- », « melodyx-iphone- »).
pub fn device_of(name: &str) -> String {
    let lower = name.to_lowercase();
    let b = lower.as_bytes();
    for i in 0..b.len().saturating_sub(9) {
        if let Some(s) = lower.get(i..i + 10)
            && chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").is_ok()
        {
            return lower[..i].to_string();
        }
    }
    lower
}

fn name_stamp(name: &str) -> String {
    let digits: String = name.chars().filter(|c| c.is_ascii_digit()).collect();
    digits
}

/// « nom (2).ext », « nom (3).ext »… : le premier libre, ou celui qui a déjà ce contenu.
fn free_name(dir: &Path, name: &str, same: impl Fn(&Path) -> bool) -> PathBuf {
    let (stem, ext) = match name.rfind('.') {
        Some(i) if i > 0 => (&name[..i], &name[i..]),
        _ => (name, ""),
    };
    for k in 2.. {
        let p = dir.join(format!("{stem} ({k}){ext}"));
        if !p.exists() || same(&p) {
            return p;
        }
    }
    unreachable!()
}

fn move_file(from: &Path, to: &Path) -> io::Result<()> {
    match fs::rename(from, to) {
        Ok(()) => Ok(()),
        Err(_) => {
            // Autre disque : copier puis supprimer
            fs::copy(from, to)?;
            fs::remove_file(from)
        }
    }
}

/// Efface les réceptions coupées net (ordinateur éteint en plein envoi) : fichiers `.part` de plus d'un jour.
fn clean_parts(dir: &Path, depth: usize) {
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let Ok(t) = e.file_type() else { continue };
        if t.is_dir() && depth < 5 {
            clean_parts(&e.path(), depth + 1);
        } else if t.is_file() && e.file_name().to_string_lossy().ends_with(".part") {
            let old = e.metadata().and_then(|m| m.modified()).ok().and_then(|m| m.elapsed().ok()).is_some_and(|a| a.as_secs() > 86_400);
            if old {
                let _ = fs::remove_file(e.path());
            }
        }
    }
}

/// Dossier de DomoTech tant qu'on n'en a pas choisi un autre.
pub fn default_root() -> PathBuf {
    directories::UserDirs::new().map(|d| d.home_dir().to_path_buf()).unwrap_or_else(|| PathBuf::from(".")).join("Entrepôt MacDroid")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_sources() {
        assert_eq!(Source::detect("x.bin", b"MONIVIE1\x00\x03"), Some(Source::MoniVie));
        assert_eq!(Source::detect("a.json", br#"{ "format" : "melodyx-backup", "version": 3 }"#), Some(Source::MeloDyx));
        assert_eq!(Source::detect("a.json", br#"{"type":"nutrifood-sauvegarde","version":1}"#), Some(Source::NutriFood));
        assert_eq!(Source::detect("Moni-vie-2026-12-03_08h30.monivie", b"???"), Some(Source::MoniVie));
        // Même en-tête que Moni-vie : le nom fait la différence
        assert_eq!(Source::detect("Moni-sport-2026-12-03_08h30.monivie", b"MONIVIE1\x00\x03"), Some(Source::MoniSport));
        assert_eq!(Source::detect("Moni-sport-2026-12-03_08h30-iPhone.monivie", b""), Some(Source::MoniSport));
        assert_eq!(Source::from_id("monisport"), Some(Source::MoniSport));
        assert_eq!(Source::detect("MeloDyx-auto-2026-12-01.json", b"{}"), Some(Source::MeloDyx));
        assert_eq!(Source::detect("Nutrifood-2026-12-03.json", b"{}"), Some(Source::NutriFood));
        assert_eq!(Source::detect("photo.jpg", b"\xff\xd8"), None);
        assert_eq!(Source::from_id("melodyx"), Some(Source::MeloDyx));
        assert_eq!(Source::from_id("autre"), None);
    }

    #[test]
    fn names_and_dates() {
        assert_eq!(safe_name("../etc/passwd"), None);
        assert_eq!(safe_name("a\\b"), None);
        assert_eq!(safe_name(".cache"), None);
        assert_eq!(safe_name("Moni-vie-2026-12-03_08h30.monivie").as_deref(), Some("Moni-vie-2026-12-03_08h30.monivie"));
        assert_eq!(date_of("Moni-vie-2026-12-03_08h30.monivie"), (2026, 12));
        assert_eq!(date_of("MeloDyx-auto-2025-01-31.json"), (2025, 1));
        let store = Store::new("/x");
        assert_eq!(store.dir_for(Source::MoniVie, "Moni-vie-2026-12-03_08h30.monivie"), PathBuf::from("/x/Moni-vie/2026/12 - Décembre/Semaine 49 (30 nov. - 6 déc.)"));
        assert_eq!(store.dir_for(Source::MeloDyx, "MeloDyx-auto-2026-01-01.json"), PathBuf::from("/x/MeloDyx/2026/01 - Janvier/Semaine 01 (29 déc. - 4 janv.)"));
        assert_eq!(day_of("Nutrifood-2026-02-28 (2).json"), chrono::NaiveDate::from_ymd_opt(2026, 2, 28).unwrap());
    }

    #[test]
    fn stores_without_duplicates() {
        let tmp = tempfile::tempdir().unwrap();
        let store = Store::new(tmp.path());
        store.ensure().unwrap();
        let name = "Nutrifood-2026-12-03.json";
        let a = br#"{"type":"nutrifood-sauvegarde","n":1}"#;
        let b = br#"{"type":"nutrifood-sauvegarde","n":2}"#;
        let first = store.put_bytes(Source::NutriFood, name, a, Some(&sha256_hex(a))).unwrap();
        assert!(matches!(first, Outcome::Created(_)));
        // Même contenu : rien de nouveau
        assert!(matches!(store.put_bytes(Source::NutriFood, name, a, None).unwrap(), Outcome::AlreadyThere(_)));
        // Même nom, contenu différent : gardé à côté
        let r = store.put_bytes(Source::NutriFood, name, b, None).unwrap();
        assert_eq!(r, Outcome::Renamed(tmp.path().join("NutriFood/2026/12 - Décembre/Semaine 49 (30 nov. - 6 déc.)/Nutrifood-2026-12-03 (2).json")));
        assert!(matches!(store.put_bytes(Source::NutriFood, name, b, None).unwrap(), Outcome::AlreadyThere(_)));
        // Empreinte fausse : refusé, rien d'écrit
        assert!(store.put_bytes(Source::NutriFood, "Nutrifood-2026-12-04.json", a, Some("00")).is_err());
        let inv = store.inventory(Source::NutriFood);
        assert_eq!(inv.len(), 2);
        assert!(inv.iter().any(|f| f.name == name && f.sha256 == sha256_hex(a)));
        assert!(store.files(Source::NutriFood).iter().all(|p| !p.to_string_lossy().ends_with(".part")));
        assert_eq!(store.latest(Source::NutriFood).unwrap().file_name().unwrap(), "Nutrifood-2026-12-03 (2).json");
    }

    #[test]
    fn reorganizes_misplaced_files() {
        let tmp = tempfile::tempdir().unwrap();
        let store = Store::new(tmp.path());
        store.ensure().unwrap();
        let week = "2026/11 - Novembre/Semaine 45 (2 nov. - 8 nov.)";
        // Ancienne organisation
        let old = tmp.path().join("NutriFood/2026");
        fs::create_dir_all(&old).unwrap();
        fs::write(old.join("Nutrifood-2026-11-04.json"), "{}").unwrap();
        // Rangée à la main dans un sous-dossier quelconque
        let mine = tmp.path().join("NutriFood/Mes favoris");
        fs::create_dir_all(&mine).unwrap();
        fs::write(mine.join("Nutrifood-2026-10-01.json"), "{}").unwrap();
        // Moni-vie posée dans le dossier MeloDyx, et à la racine de l'Entrepôt
        fs::write(tmp.path().join("MeloDyx/Moni-vie-2026-12-03_08h30.monivie"), "MONIVIE1x").unwrap();
        fs::write(tmp.path().join("MeloDyx-auto-2026-12-01.json"), r#"{"format":"melodyx-backup"}"#).unwrap();
        // Doublon identique d'un fichier déjà bien rangé : effacé
        let good = tmp.path().join("NutriFood").join(week);
        fs::create_dir_all(&good).unwrap();
        fs::write(good.join("Nutrifood-2026-11-05.json"), "{}").unwrap();
        fs::write(tmp.path().join("NutriFood/Nutrifood-2026-11-05.json"), "{}").unwrap();
        // Un fichier qui n'est pas une sauvegarde : jamais touché
        fs::write(tmp.path().join("NutriFood/notes.txt"), "à garder").unwrap();
        assert_eq!(store.reorganize(), 5);
        assert!(tmp.path().join("NutriFood").join(week).join("Nutrifood-2026-11-04.json").exists());
        assert!(tmp.path().join("NutriFood/2026/10 - Octobre/Semaine 40 (28 sept. - 4 oct.)/Nutrifood-2026-10-01.json").exists());
        assert!(!mine.exists(), "dossier vidé : effacé");
        assert!(!old.join("Nutrifood-2026-11-04.json").exists());
        assert!(tmp.path().join("Moni-vie/2026/12 - Décembre/Semaine 49 (30 nov. - 6 déc.)/Moni-vie-2026-12-03_08h30.monivie").exists());
        assert!(tmp.path().join("MeloDyx/2026/12 - Décembre/Semaine 49 (30 nov. - 6 déc.)/MeloDyx-auto-2026-12-01.json").exists());
        assert!(!tmp.path().join("NutriFood/Nutrifood-2026-11-05.json").exists());
        assert!(tmp.path().join("NutriFood/notes.txt").exists());
        assert_eq!(store.reorganize(), 0);
    }

    #[test]
    fn sorts_inbox() {
        let tmp = tempfile::tempdir().unwrap();
        let store = Store::new(tmp.path());
        store.ensure().unwrap();
        let f = store.inbox().join("sauvegarde.json");
        fs::write(&f, br#"{"format":"melodyx-backup","listens":[]}"#).unwrap();
        let (s, out) = store.sort_inbox_file(&f).unwrap().unwrap();
        assert_eq!(s, Source::MeloDyx);
        assert!(out.path().exists());
        assert!(!f.exists());
        let unknown = store.inbox().join("notes.txt");
        fs::write(&unknown, b"bonjour").unwrap();
        assert!(store.sort_inbox_file(&unknown).unwrap().is_none());
        assert!(unknown.exists());
    }

    #[test]
    fn one_backup_per_device_and_day() {
        let tmp = tempfile::tempdir().unwrap();
        let store = Store::new(tmp.path().to_path_buf());
        assert_eq!(device_of("MeloDyx-iPhone-2026-12-07.json"), "melodyx-iphone-");
        assert_eq!(device_of("MeloDyx-auto-2026-12-07.json"), "melodyx-auto-");
        store.put_bytes(Source::MeloDyx, "MeloDyx-auto-2026-12-07.json", br#"{"format":"melodyx-backup","n":1}"#, None).unwrap();
        store.put_bytes(Source::MeloDyx, "MeloDyx-iPhone-2026-12-07.json", br#"{"format":"melodyx-backup","n":2}"#, None).unwrap();
        store.put_bytes(Source::MeloDyx, "MeloDyx-auto-2026-12-06.json", br#"{"format":"melodyx-backup","n":3}"#, None).unwrap();
        let latest: Vec<String> = store.latest_per_device(Source::MeloDyx).iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect();
        assert_eq!(latest, vec!["MeloDyx-auto-2026-12-07.json", "MeloDyx-iPhone-2026-12-07.json"]);
        assert_eq!(store.files(Source::MeloDyx).len(), 3);
    }

    #[test]
    fn moves_the_whole_store() {
        let tmp = tempfile::tempdir().unwrap();
        let store = Store::new(tmp.path().join("ancien"));
        store.ensure().unwrap();
        store.put_bytes(Source::MeloDyx, "MeloDyx-auto-2026-12-01.json", br#"{"format":"melodyx-backup"}"#, None).unwrap();
        // Dans un dossier non vide : refusé
        let full = tmp.path().join("plein");
        fs::create_dir_all(&full).unwrap();
        fs::write(full.join("x.txt"), b"x").unwrap();
        assert!(store.move_to(&full).is_err());
        // À l'intérieur de l'actuel : refusé
        assert!(store.move_to(&store.root().join("sous")).is_err());
        // Ailleurs : tout suit
        let target = target_in(&tmp.path().join("Disque"));
        assert!(target.ends_with("Disque/Entrepôt MacDroid"));
        assert_eq!(target_in(&target), target);
        store.move_to(&target).unwrap();
        assert_eq!(store.root(), target);
        assert!(!tmp.path().join("ancien").exists());
        assert_eq!(store.files(Source::MeloDyx).len(), 1);
        assert!(store.inbox().exists());
    }
}

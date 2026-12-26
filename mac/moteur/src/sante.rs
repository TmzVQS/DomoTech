//! La santé gardée sur le Mac : ce que l'iPhone envoie, et l'historique repris des sauvegardes Moni-vie / Moni-sport.
//!
//! Tout est chiffré sur le disque (AES-256-GCM, clé dans le trousseau du Mac) : `sante.dat` pour les mesures et les
//! séances, un fichier par tracé GPS dans `traces/`. L'iPhone reste la source : si ce fichier se perd, un nouvel envoi
//! complet le refait.

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use anyhow::{anyhow, bail, Context, Result};
use base64::Engine;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

const MAGIC: &[u8] = b"DOMOSAN1";
const B64: base64::engine::GeneralPurpose = base64::engine::general_purpose::STANDARD;

/// Phases : (début, fin, phase) en secondes ; 0 profond, 1 paradoxal, 2 léger, 3 endormi, 4 éveillé, 5 au lit.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Nuit {
    pub phases: Vec<(i64, i64, u8)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Objectifs {
    /// Calories actives, minutes d'exercice, heures debout.
    pub bouger: f64,
    pub exercice: f64,
    pub debout: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Seance {
    pub id: String,
    pub sport: String,
    pub titre: String,
    pub source: String,
    /// Millisecondes.
    pub debut: i64,
    pub fin: i64,
    /// Mètres.
    pub distance: Option<f64>,
    pub kcal: Option<f64>,
    pub denivele: Option<f64>,
    pub fc_moy: Option<f64>,
    pub fc_max: Option<f64>,
    pub extras: BTreeMap<String, f64>,
    /// Nom de son tracé GPS, s'il y en a un.
    pub trace: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Point {
    pub lat: f64,
    pub lon: f64,
    pub alt: Option<f64>,
    pub fc: Option<f64>,
    pub t: Option<i64>,
}

/// Un ensemble de données d'une même origine.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Jeu {
    /// mesure → jour → valeur (unité de stockage de Moni-vie : minutes, mètres, kg…).
    pub jours: BTreeMap<String, BTreeMap<NaiveDate, f64>>,
    /// mesure → jour → 24 valeurs (derniers jours envoyés par l'iPhone).
    pub heures: BTreeMap<String, BTreeMap<NaiveDate, Vec<Option<f32>>>>,
    pub nuits: BTreeMap<NaiveDate, Nuit>,
    pub seances: BTreeMap<String, Seance>,
    /// Repas et aliments écrits dans Santé par les applis de repas, dans l'ordre de la journée.
    pub repas: BTreeMap<NaiveDate, Vec<Aliment>>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Aliment {
    /// Minutes depuis minuit.
    pub minute: u16,
    pub nom: String,
    pub repas: String,
    pub source: String,
    pub kcal: f64,
    pub proteines: f64,
    pub glucides: f64,
    pub lipides: f64,
    pub fibres: f64,
    pub sucres: f64,
}

/// L'iPhone relié.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Iphone {
    pub nom: String,
    /// Clé commune (base64), créée au jumelage.
    pub cle: String,
    /// Dernier numéro de message accepté : un ancien message rejoué est refusé.
    pub compteur: i64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Donnees {
    pub iphone: Jeu,
    pub ancien: Jeu,
    pub lien: Option<Iphone>,
    pub objectifs: Option<Objectifs>,
    pub taille_cm: Option<f64>,
    /// Dernière réception (ms) et son résumé.
    pub recu: Option<i64>,
    pub resume: String,
    /// Sauvegardes déjà reprises (appli → fichier).
    pub repris: BTreeMap<String, String>,
}

/// Les deux origines réunies : l'iPhone d'abord, l'ancien historique là où il n'y a rien.
#[derive(Debug, Default)]
pub struct Vue {
    pub jours: BTreeMap<String, BTreeMap<NaiveDate, f64>>,
    pub heures: BTreeMap<String, BTreeMap<NaiveDate, Vec<Option<f32>>>>,
    pub nuits: BTreeMap<NaiveDate, Nuit>,
    /// Du plus récent au plus ancien.
    pub seances: Vec<Seance>,
    pub objectifs: Option<Objectifs>,
    pub taille_cm: Option<f64>,
    pub repas: BTreeMap<NaiveDate, Vec<Aliment>>,
}

impl Donnees {
    pub fn vue(&self) -> Vue {
        let mut jours = self.ancien.jours.clone();
        for (m, l) in &self.iphone.jours {
            jours.entry(m.clone()).or_default().extend(l.iter().map(|(d, v)| (*d, *v)));
        }
        // IMC : calculé quand la taille est connue
        if let (Some(t), Some(p)) = (self.taille_cm.filter(|t| *t > 50.0), self.iphone.jours.get("weight")) {
            let t = t / 100.0;
            jours.entry("bmi".into()).or_default().extend(p.iter().map(|(d, v)| (*d, v / (t * t))));
        }
        jours.retain(|_, l| !l.is_empty());
        let mut nuits = self.ancien.nuits.clone();
        nuits.extend(self.iphone.nuits.clone());
        let mut seances = fusionne(self.iphone.seances.values().chain(self.ancien.seances.values()));
        seances.sort_by_key(|s| std::cmp::Reverse(s.debut));
        Vue { jours, heures: self.iphone.heures.clone(), nuits, seances, objectifs: self.objectifs, taille_cm: self.taille_cm, repas: self.iphone.repas.clone() }
    }

    /// Range un envoi : tout l'historique (`depuis` absent), ou seulement les derniers jours.
    pub fn recoit(&mut self, lu: crate::export::Lu, depuis: Option<NaiveDate>) {
        use chrono::TimeZone;
        let mut neuf = lu.jeu;
        let vieux = std::mem::take(&mut self.iphone);
        // Tracés déjà reçus (l'iPhone n'envoie que les nouveaux) : gardés d'un envoi à l'autre
        for (id, s) in &mut neuf.seances {
            if let Some(v) = vieux.seances.get(id) {
                s.trace = v.trace.clone();
                s.denivele = s.denivele.or(v.denivele);
                s.distance = s.distance.or(v.distance);
            }
        }
        if let Some(d) = depuis {
            let mut j = vieux;
            j.jours.values_mut().for_each(|l| l.retain(|x, _| *x < d));
            for (m, l) in neuf.jours { j.jours.entry(m).or_default().extend(l.into_iter().filter(|x| x.0 >= d)); }
            j.nuits.retain(|x, _| *x < d);
            j.nuits.extend(neuf.nuits.into_iter().filter(|x| x.0 >= d));
            let ms = chrono::Local.from_local_datetime(&d.and_time(chrono::NaiveTime::MIN)).earliest().map(|t| t.timestamp_millis()).unwrap_or(0);
            j.seances.retain(|_, s| s.debut < ms);
            j.seances.extend(neuf.seances.into_iter().filter(|x| x.1.debut >= ms));
            for (m, l) in neuf.heures { j.heures.entry(m).or_default().extend(l); }
            j.repas.retain(|x, _| *x < d);
            j.repas.extend(neuf.repas.into_iter().filter(|x| x.0 >= d));
            self.iphone = j;
        } else {
            // Le détail par heure n'est envoyé que pour les derniers jours : l'ancien reste
            for (m, l) in vieux.heures {
                let e = neuf.heures.entry(m).or_default();
                for (d, v) in l { e.entry(d).or_insert(v); }
            }
            self.iphone = neuf;
        }
        self.iphone.jours.retain(|_, l| !l.is_empty());
        self.objectifs = lu.objectifs.or(self.objectifs);
        self.taille_cm = lu.taille_cm.or(self.taille_cm);
    }
}

/// Deux séances qui se chevauchent à moitié au moins n'en font qu'une : la première rencontrée, complétée par l'autre.
fn fusionne<'a>(liste: impl Iterator<Item = &'a Seance>) -> Vec<Seance> {
    let mut gardees: Vec<Seance> = vec![];
    // Par jour, pour ne comparer que des séances proches
    let mut par_jour: HashMap<i64, Vec<usize>> = HashMap::new();
    for s in liste {
        let j = s.debut.div_euclid(86_400_000);
        let meme = (j - 1..=j + 1).flat_map(|d| par_jour.get(&d).into_iter().flatten()).copied().find(|&i| {
            let k = &gardees[i];
            let commun = k.fin.min(s.fin) - k.debut.max(s.debut);
            commun > 0 && commun * 2 >= (k.fin - k.debut).min(s.fin - s.debut).max(60_000)
        });
        match meme {
            Some(i) => {
                let k = &mut gardees[i];
                if k.sport == "other" { k.sport = s.sport.clone(); }
                if k.titre.is_empty() { k.titre = s.titre.clone(); }
                k.distance = k.distance.or(s.distance);
                k.kcal = k.kcal.or(s.kcal);
                k.denivele = k.denivele.or(s.denivele);
                k.fc_moy = k.fc_moy.or(s.fc_moy);
                k.fc_max = k.fc_max.or(s.fc_max);
                k.trace = k.trace.take().or_else(|| s.trace.clone());
                for (c, v) in &s.extras { k.extras.entry(c.clone()).or_insert(*v); }
            }
            None => {
                par_jour.entry(j).or_default().push(gardees.len());
                gardees.push(s.clone());
            }
        }
    }
    gardees
}

// ---------- Chiffrement ----------

pub type Cle = [u8; 32];

fn chiffre(cle: &Cle, clair: &[u8], nom: &str) -> Result<Vec<u8>> {
    let mut z = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::fast());
    z.write_all(clair)?;
    let mut iv = [0u8; 12];
    rand::fill(&mut iv);
    let n = Nonce::<aes_gcm::aead::consts::U12>::try_from(&iv[..]).map_err(|_| anyhow!("nonce"))?;
    let ct = Aes256Gcm::new_from_slice(cle)?.encrypt(&n, Payload { msg: &z.finish()?, aad: nom.as_bytes() }).map_err(|_| anyhow!("chiffrement impossible"))?;
    Ok([MAGIC, &iv, &ct].concat())
}

fn dechiffre(cle: &Cle, data: &[u8], nom: &str) -> Result<Vec<u8>> {
    if data.len() < 36 || !data.starts_with(MAGIC) { bail!("fichier abîmé"); }
    let n = Nonce::<aes_gcm::aead::consts::U12>::try_from(&data[8..20]).map_err(|_| anyhow!("nonce"))?;
    let z = Aes256Gcm::new_from_slice(cle)?.decrypt(&n, Payload { msg: &data[20..], aad: nom.as_bytes() }).map_err(|_| anyhow!("clé différente ou fichier abîmé"))?;
    let mut out = vec![];
    flate2::read::DeflateDecoder::new(&z[..]).read_to_end(&mut out)?;
    Ok(out)
}

/// Clé de la santé, dans le trousseau du Mac. `creer` : seulement s'il n'y a encore rien à lire.
fn cle_du_trousseau(creer: bool) -> Result<Cle> {
    let lit = |t: &str| -> Result<Cle> { B64.decode(t.trim())?.try_into().map_err(|_| anyhow!("clé de santé abîmée dans le trousseau")) };
    if cfg!(debug_assertions) && let Ok(t) = std::env::var("ENTREPOT_SANTE_CLE") { return lit(&t); }
    let e = keyring::Entry::new("Entrepot MacDroid", "sante")?;
    match e.get_password() {
        Ok(t) => lit(&t),
        Err(keyring::Error::NoEntry) if creer => {
            let mut c = [0u8; 32];
            rand::fill(&mut c);
            e.set_password(&B64.encode(c)).context("le trousseau refuse de garder la clé de santé")?;
            Ok(c)
        }
        Err(keyring::Error::NoEntry) => bail!("la clé de santé n'est plus dans le trousseau"),
        Err(e) => bail!("le trousseau du Mac refuse l'accès ({e})"),
    }
}

// ---------- Coffre ----------

pub struct Coffre {
    dossier: PathBuf,
    cle: Cle,
    pub donnees: Donnees,
    vue: Arc<Vue>,
}

impl Coffre {
    /// Ouvre le coffre. Une clé perdue ne détruit rien : l'ancien fichier est mis de côté.
    pub fn ouvre(config: &Path) -> Result<Coffre> {
        let dossier = config.join("sante");
        cree_dossier_prive(&dossier)?;
        let f = dossier.join("sante.dat");
        let cle = match cle_du_trousseau(!f.exists()) {
            Err(e) if f.exists() && e.to_string().contains("n'est plus dans") => {
                std::fs::rename(&f, dossier.join("sante.illisible"))?;
                cle_du_trousseau(true)?
            }
            r => r?,
        };
        Coffre::avec(dossier, cle)
    }

    pub fn avec(dossier: PathBuf, cle: Cle) -> Result<Coffre> {
        cree_dossier_prive(&dossier)?;
        let f = dossier.join("sante.dat");
        let donnees: Donnees = if f.exists() { serde_json::from_slice(&dechiffre(&cle, &std::fs::read(&f)?, "sante")?)? } else { Donnees::default() };
        let vue = Arc::new(donnees.vue());
        Ok(Coffre { dossier, cle, donnees, vue })
    }

    pub fn vue(&self) -> Arc<Vue> { self.vue.clone() }

    /// Enregistre (fichier complet écrit à côté puis échangé : jamais à moitié écrit) et recalcule la vue.
    pub fn garde(&mut self) -> Result<()> {
        let f = self.dossier.join("sante.dat");
        let tmp = self.dossier.join(".sante.part");
        entrepot::pairing::write_private(&tmp, &chiffre(&self.cle, &serde_json::to_vec(&self.donnees)?, "sante")?)?;
        std::fs::rename(&tmp, &f)?;
        self.vue = Arc::new(self.donnees.vue());
        Ok(())
    }

    fn fichier_trace(&self, nom: &str) -> PathBuf {
        use sha2::Digest;
        self.dossier.join("traces").join(format!("{}.dat", hex::encode(&sha2::Sha256::digest(nom.as_bytes())[..16])))
    }

    pub fn garde_trace(&self, nom: &str, pts: &[Point]) -> Result<()> {
        cree_dossier_prive(&self.dossier.join("traces"))?;
        let l: Vec<_> = pts.iter().map(|p| (p.lat, p.lon, p.alt, p.fc, p.t)).collect();
        let f = self.fichier_trace(nom);
        let tmp = f.with_extension("part");
        entrepot::pairing::write_private(&tmp, &chiffre(&self.cle, &serde_json::to_vec(&l)?, nom)?)?;
        Ok(std::fs::rename(&tmp, &f)?)
    }

    pub fn trace(&self, nom: &str) -> Result<Vec<Point>> {
        type L = (f64, f64, Option<f64>, Option<f64>, Option<i64>);
        let l: Vec<L> = serde_json::from_slice(&dechiffre(&self.cle, &std::fs::read(self.fichier_trace(nom))?, nom)?)?;
        Ok(l.into_iter().map(|(lat, lon, alt, fc, t)| Point { lat, lon, alt, fc, t }).collect())
    }

    /// Efface les tracés de séances supprimées dans Santé.
    pub fn nettoie_traces(&self) {
        let garde: HashSet<PathBuf> = self.donnees.iphone.seances.values().chain(self.donnees.ancien.seances.values())
            .filter_map(|s| s.trace.as_deref()).map(|t| self.fichier_trace(t)).collect();
        for e in std::fs::read_dir(self.dossier.join("traces")).into_iter().flatten().flatten() {
            if !garde.contains(&e.path()) { let _ = std::fs::remove_file(e.path()); }
        }
    }

    /// Ajoute les tracés d'un paquet aux séances déjà reçues ; renvoie leur nombre.
    pub fn recoit_traces(&mut self, lu: &crate::export::Lu, fichiers: &HashMap<String, Vec<u8>>) -> Result<usize> {
        let mut n = 0;
        for (id, chemin) in &lu.traces {
            let Some(pts) = fichiers.get(chemin).and_then(|b| crate::export::lit_gpx(b).ok()).filter(|p| p.len() >= 2) else { continue };
            self.garde_trace(id, &pts)?;
            let envoyee = lu.jeu.seances.get(id).cloned().unwrap_or_default();
            let s = self.donnees.iphone.seances.entry(id.clone()).or_insert(envoyee);
            // Dénivelé du baromètre de la montre s'il est connu, sinon celui du tracé
            s.denivele = s.denivele.or_else(|| Some(crate::sport::denivele(&pts)).filter(|d| *d > 0.0));
            s.distance = s.distance.or_else(|| crate::sport::distances(&pts).last().copied());
            s.trace = Some(id.clone());
            n += 1;
        }
        Ok(n)
    }

    /// Reprend l'historique d'une sauvegarde Moni-vie ou Moni-sport déjà déchiffrée (zip).
    pub fn reprend(&mut self, zip: &[u8]) -> Result<(usize, usize)> {
        let d = entrepot::stats::monivie::read(zip).map_err(|e| anyhow!("{e}"))?;
        let jeu = &mut self.donnees.ancien;
        let mut jours = HashSet::new();
        for (m, l) in d.daily {
            // Moni-sport ne connaît que le poids : il ne remplace pas ce que Moni-vie a donné
            let e = jeu.jours.entry(m).or_default();
            for (j, v) in l {
                jours.insert(j);
                if d.sport { e.entry(j).or_insert(v); } else { e.insert(j, v); }
            }
        }
        let fichiers = crate::export::archive(zip, 2 << 30)?;
        let base = entrepot::stats::monivie::open_db(fichiers.get("monivie.db").context("base absente")?)?;
        let mut seances = 0;
        let sql = "SELECT id, sport, start, end_time, distance, kcal, avg_hr, max_hr, title, ascent, track, extra, source FROM workouts";
        let mut traces: Vec<(String, String)> = vec![];
        if let Ok(mut st) = base.prepare(sql) {
            let l = st.query_map([], |r| {
                let extra: Option<String> = r.get(11)?;
                Ok((r.get::<_, Option<String>>(10)?, Seance {
                    id: r.get(0)?, sport: r.get(1)?, debut: r.get(2)?, fin: r.get(3)?, distance: r.get(4)?, kcal: r.get(5)?, fc_moy: r.get(6)?, fc_max: r.get(7)?,
                    titre: r.get::<_, Option<String>>(8)?.unwrap_or_default(), denivele: r.get(9)?, source: r.get(12)?, trace: None,
                    extras: extra.unwrap_or_default().split(';').filter_map(|p| p.split_once('=').and_then(|(k, v)| Some((k.to_string(), v.parse().ok()?)))).collect(),
                }))
            })?;
            for (piste, mut s) in l.flatten() {
                seances += 1;
                if let Some(v) = jeu.seances.get(&s.id) { s.trace = v.trace.clone(); }
                if let Some(p) = piste { traces.push((s.id.clone(), p)); }
                jeu.seances.insert(s.id.clone(), s);
            }
        }
        for (id, piste) in traces {
            let pts: Vec<Point> = {
                let Ok(mut st) = base.prepare("SELECT lat, lon, ele, hr, t FROM track_points WHERE track = ? ORDER BY i") else { break };
                st.query_map([&piste], |r| Ok(Point { lat: r.get(0)?, lon: r.get(1)?, alt: r.get(2)?, fc: r.get(3)?, t: r.get(4)? }))?.flatten().collect()
            };
            if pts.len() < 2 { continue; }
            let nom = format!("ancien:{id}");
            self.garde_trace(&nom, &pts)?;
            if let Some(s) = self.donnees.ancien.seances.get_mut(&id) { s.trace = Some(nom); }
        }
        Ok((jours.len(), seances))
    }
}

fn cree_dossier_prive(d: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::create_dir_all(d)?;
    std::fs::set_permissions(d, std::fs::Permissions::from_mode(0o700))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn j(s: &str) -> NaiveDate { s.parse().unwrap() }
    fn seance(id: &str, debut_min: i64, duree: i64) -> Seance {
        Seance { id: id.into(), sport: "running".into(), debut: debut_min * 60_000, fin: (debut_min + duree) * 60_000, ..Default::default() }
    }

    #[test]
    fn coffre_chiffre_et_prive() {
        use std::os::unix::fs::PermissionsExt;
        let t = tempfile::tempdir().unwrap();
        let d = t.path().join("sante");
        let mut c = Coffre::avec(d.clone(), [7; 32]).unwrap();
        c.donnees.iphone.jours.entry("weight".into()).or_default().insert(j("2026-12-20"), 72.5);
        c.donnees.lien = Some(Iphone { nom: "SECRETNOM".into(), ..Default::default() });
        c.garde().unwrap();
        let brut = std::fs::read(d.join("sante.dat")).unwrap();
        assert!(!brut.windows(9).any(|w| w == b"SECRETNOM") && !brut.windows(6).any(|w| w == b"weight"));
        assert_eq!(std::fs::metadata(d.join("sante.dat")).unwrap().permissions().mode() & 0o777, 0o600);
        assert_eq!(std::fs::metadata(&d).unwrap().permissions().mode() & 0o777, 0o700);
        let c2 = Coffre::avec(d.clone(), [7; 32]).unwrap();
        assert_eq!(c2.vue().jours["weight"][&j("2026-12-20")], 72.5);
        assert!(Coffre::avec(d, [8; 32]).is_err(), "une autre clé ne doit rien ouvrir");
    }

    #[test]
    fn traces_chiffrees_liees_a_leur_nom() {
        let t = tempfile::tempdir().unwrap();
        let mut c = Coffre::avec(t.path().join("s"), [1; 32]).unwrap();
        let p = vec![Point { lat: 45.0, lon: 6.0, alt: Some(1.0), fc: None, t: Some(5) }, Point { lat: 45.1, lon: 6.0, ..Default::default() }];
        c.garde_trace("a", &p).unwrap();
        assert_eq!(c.trace("a").unwrap(), p);
        std::fs::copy(c.fichier_trace("a"), c.fichier_trace("b")).unwrap();
        assert!(c.trace("b").is_err());
        c.donnees.iphone.seances.insert("x".into(), Seance { trace: Some("a".into()), ..seance("x", 0, 10) });
        c.nettoie_traces();
        assert!(c.trace("a").is_ok() && !c.fichier_trace("b").exists());
    }

    /// Un envoi partiel ne remplace que les derniers jours ; un envoi complet garde les tracés déjà reçus.
    #[test]
    fn envois_partiels_et_complets() {
        let lu = |jours: &[(&str, f64)], s: Vec<Seance>| {
            let mut l = crate::export::Lu::default();
            for (d, v) in jours { l.jeu.jours.entry("steps".into()).or_default().insert(j(d), *v); }
            for x in s { l.jeu.seances.insert(x.id.clone(), x); }
            l
        };
        let mut d = Donnees::default();
        d.recoit(lu(&[("2026-12-01", 1.0), ("2026-12-10", 2.0), ("2026-12-11", 3.0)], vec![seance("a", 10, 30)]), None);
        d.iphone.seances.get_mut("a").unwrap().trace = Some("a".into());
        // Le 11 a disparu de Santé : il disparaît ici aussi ; le 9 (hors de l'envoi) n'est pas repris
        d.recoit(lu(&[("2026-12-09", 99.0), ("2026-12-10", 5.0)], vec![]), Some(j("2026-12-10")));
        let s = &d.iphone.jours["steps"];
        assert_eq!(s.iter().map(|x| *x.1).collect::<Vec<_>>(), [1.0, 5.0]);
        assert!(d.iphone.seances.contains_key("a"));
        d.recoit(lu(&[("2026-12-01", 1.0)], vec![seance("a", 10, 30)]), None);
        assert_eq!(d.iphone.seances["a"].trace.as_deref(), Some("a"));
        assert_eq!(d.iphone.jours["steps"].len(), 1);
    }

    #[test]
    fn une_seance_vue_deux_fois_compte_une_fois() {
        let a = Seance { kcal: Some(300.0), ..seance("apple:1", 100, 60) };
        let b = Seance { distance: Some(9000.0), trace: Some("t".into()), ..seance("gps:1", 102, 60) };
        let l = fusionne([&a, &b, &seance("c", 500, 20)].into_iter());
        assert_eq!(l.len(), 2);
        assert_eq!((l[0].id.as_str(), l[0].kcal, l[0].distance, l[0].trace.as_deref()), ("apple:1", Some(300.0), Some(9000.0), Some("t")));
    }

    /// Une sauvegarde Moni-vie de test : reprise dans l'historique, sans toucher à ce que l'iPhone a envoyé.
    #[test]
    fn reprend_moni_vie() {
        let data = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../bureau/tests/testdata/Moni-vie-2026-12-03_08h30.monivie")).unwrap();
        let zip = entrepot::stats::monivie::decrypt(&data, "motdepasse-test").unwrap();
        let t = tempfile::tempdir().unwrap();
        let mut c = Coffre::avec(t.path().join("s"), [1; 32]).unwrap();
        let jour = j("2026-12-01");
        c.donnees.iphone.jours.entry("steps".into()).or_default().insert(jour, 12.0);
        let (jours, _) = c.reprend(&zip).unwrap();
        assert!(jours > 20);
        c.garde().unwrap();
        let v = c.vue();
        assert_eq!(v.jours["steps"][&jour], 12.0);
        assert_eq!(v.jours["steps"][&j("2026-11-30")], 9000.0);
    }
}

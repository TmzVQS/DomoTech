//! Statistiques Moni-vie : la sauvegarde est chiffrée (mot de passe de sauvegarde de l'appli).
//! Format (TmzVQS/Monivie, `data/Backup.kt`) : « MONIVIE1 » | itérations (4 octets, gros-boutiste) |
//! sel (16) | IV (12) | AES-256-GCM (clé PBKDF2-HMAC-SHA256, données associées « MONIVIE1 »),
//! contenant un zip : `info.json`, `prefs.json`, `monivie.db` (SQLite).

use super::*;
use crate::metrics::{self, Kind, Metric};
use std::collections::{BTreeMap, HashMap};
use std::io::Read;

const MAGIC: &[u8] = b"MONIVIE1";
const DEFAULT_ORDER: [&str; 8] = ["manuel", "gps", "fichier", "withings", "hc", "apple", "sauvegarde", "calcul"];

#[derive(Debug)]
pub enum Error {
    NotMonivie,
    WrongPassword,
    Damaged(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Error::NotMonivie => write!(f, "Ce fichier n'est pas une sauvegarde Moni-vie."),
            Error::WrongPassword => write!(f, "Mot de passe incorrect (celui de Moni-vie › Réglages › Sauvegarde)."),
            Error::Damaged(e) => write!(f, "Sauvegarde abîmée ou d'un format inconnu ({e})."),
        }
    }
}

impl std::error::Error for Error {}

/// Déchiffre une sauvegarde : renvoie le zip.
pub fn decrypt(data: &[u8], password: &str) -> Result<Vec<u8>, Error> {
    use aes_gcm::aead::{Aead, KeyInit, Payload};
    if data.len() <= MAGIC.len() + 32 || !data.starts_with(MAGIC) {
        return Err(Error::NotMonivie);
    }
    let it = u32::from_be_bytes(data[8..12].try_into().unwrap());
    if !(1_000..=10_000_000).contains(&it) {
        return Err(Error::Damaged("itérations".into()));
    }
    let salt = &data[12..28];
    let iv = &data[28..40];
    let ct = &data[40..];
    let mut key = [0u8; 32];
    pbkdf2::pbkdf2_hmac::<sha2::Sha256>(password.as_bytes(), salt, it, &mut key);
    let cipher = aes_gcm::Aes256Gcm::new_from_slice(&key).map_err(|e| Error::Damaged(e.to_string()))?;
    let nonce = aes_gcm::Nonce::<aes_gcm::aead::consts::U12>::try_from(iv).map_err(|_| Error::Damaged("IV".into()))?;
    cipher.decrypt(&nonce, Payload { msg: ct, aad: MAGIC }).map_err(|_| Error::WrongPassword)
}

#[derive(Clone, Debug)]
pub struct Workout {
    pub sport: String,
    pub start: chrono::DateTime<chrono::Local>,
    pub minutes: f64,
    pub distance_km: Option<f64>,
    pub kcal: Option<f64>,
    /// Dénivelé positif (m), pour les séances avec une trace GPS (Moni-vie 1.4).
    pub ascent: Option<f64>,
}

#[derive(Clone, Debug, Default)]
pub struct Data {
    /// mesure → jour → valeur retenue (source prioritaire), en unité de stockage.
    pub daily: HashMap<String, BTreeMap<NaiveDate, f64>>,
    pub workouts: Vec<Workout>,
    pub app_version: String,
    /// Sauvegarde de Moni-sport (même format ; `"edition": "sport"` dans info.json) : le sport passe en tête.
    pub sport: bool,
}

/// Lit une sauvegarde déchiffrée (zip) : la base est ouverte en mémoire, rien n'est écrit sur le disque.
pub fn read(zip_bytes: &[u8]) -> Result<Data, Error> {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(zip_bytes)).map_err(|e| Error::Damaged(e.to_string()))?;
    let mut get = |name: &str| -> Option<Vec<u8>> {
        let mut f = zip.by_name(name).ok()?;
        let mut v = Vec::new();
        f.read_to_end(&mut v).ok()?;
        Some(v)
    };
    let info: serde_json::Value = get("info.json").and_then(|b| serde_json::from_slice(&b).ok()).ok_or(Error::Damaged("info.json".into()))?;
    if info["format"].as_i64().unwrap_or(1) > 1 {
        return Err(Error::Damaged("sauvegarde d'une version plus récente de Moni-vie : mets DomoTech à jour".into()));
    }
    let prefs: serde_json::Value = get("prefs.json").and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let order: Vec<String> = prefs["source_order"]["v"]
        .as_str()
        .map(|s| s.split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect())
        .filter(|v: &Vec<String>| !v.is_empty())
        .unwrap_or_else(|| DEFAULT_ORDER.iter().map(|s| s.to_string()).collect());
    let db = get("monivie.db").ok_or(Error::Damaged("monivie.db".into()))?;

    let mut data = open_db(&db).and_then(|c| read_db(&c, &order)).map_err(|e| Error::Damaged(e.to_string()))?;
    data.app_version = info["app"].as_str().unwrap_or("").to_string();
    data.sport = info["edition"].as_str() == Some("sport");
    Ok(data)
}

/// Ouvre la base en mémoire, en lecture seule : la santé déchiffrée n'est jamais écrite sur le disque.
pub fn open_db(db: &[u8]) -> rusqlite::Result<rusqlite::Connection> {
    // Base laissée en mode « WAL » par le téléphone : SQLite refuse de l'ouvrir en mémoire, on l'annonce en mode normal
    let mut db = db.to_vec();
    if db.len() > 20 && db[18] == 2 {
        db[18] = 1;
        db[19] = 1;
    }
    let mut conn = rusqlite::Connection::open_in_memory()?;
    conn.deserialize_read_exact("main", &db[..], db.len(), true)?;
    Ok(conn)
}

fn rank(source: &str, order: &[String]) -> usize {
    order.iter().position(|g| source == g || source.starts_with(&format!("{g}:"))).unwrap_or(usize::MAX)
}

fn read_db(conn: &rusqlite::Connection, order: &[String]) -> rusqlite::Result<Data> {
    // (mesure, jour) → [(rang de la source, valeur)]
    let mut raw: HashMap<(String, NaiveDate), Vec<(usize, f64)>> = HashMap::new();
    {
        let mut st = conn.prepare("SELECT metric, day, source, value FROM daily")?;
        let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, f64>(3)?)))?;
        for row in rows.flatten() {
            let Ok(day) = NaiveDate::parse_from_str(&row.1, "%Y-%m-%d") else { continue };
            raw.entry((row.0, day)).or_default().push((rank(&row.2, order), row.3));
        }
    }
    let mut daily: HashMap<String, BTreeMap<NaiveDate, f64>> = HashMap::new();
    for ((metric, day), values) in raw {
        // Source prioritaire ; plusieurs lignes du même groupe : la plus grande pour un cumul, sinon la moyenne
        let best = values.iter().map(|v| v.0).min().unwrap_or(usize::MAX);
        let group: Vec<f64> = values.iter().filter(|v| v.0 == best).map(|v| v.1).collect();
        let total = metrics::by_key(&metric).is_some_and(|m| m.kind == Kind::Total);
        let v = if total { group.iter().cloned().fold(f64::MIN, f64::max) } else { group.iter().sum::<f64>() / group.len() as f64 };
        daily.entry(metric).or_default().insert(day, v);
    }
    // Séances : la même peut venir de plusieurs sources (GPS de Moni-vie et Health Connect…) : une seule fois
    let mut raw: Vec<RawWorkout> = Vec::new();
    // Moni-vie 1.4 : colonnes « source » et « ascent » ; avant, seulement les premières
    let full = conn.prepare("SELECT sport, start, end_time, distance, kcal, source, ascent FROM workouts ORDER BY start");
    if let Ok(mut st) = full {
        let rows = st.query_map([], |r| Ok(RawWorkout { sport: r.get(0)?, start: r.get(1)?, end: r.get(2)?, distance: r.get(3)?, kcal: r.get(4)?, source: r.get(5)?, ascent: r.get(6)? }))?;
        raw.extend(rows.flatten());
    } else if let Ok(mut st) = conn.prepare("SELECT sport, start, end_time, distance, kcal, source FROM workouts ORDER BY start") {
        let rows = st.query_map([], |r| Ok(RawWorkout { sport: r.get(0)?, start: r.get(1)?, end: r.get(2)?, distance: r.get(3)?, kcal: r.get(4)?, source: r.get(5)?, ascent: None }))?;
        raw.extend(rows.flatten());
    }
    let mut workouts = Vec::new();
    for w in merge_workouts(raw, order) {
        use chrono::TimeZone;
        let Some(s) = chrono::Local.timestamp_millis_opt(w.start).single() else { continue };
        workouts.push(Workout { sport: w.sport, start: s, minutes: ((w.end - w.start) as f64 / 60_000.0).max(0.0), distance_km: w.distance.map(|d| d / 1000.0), kcal: w.kcal, ascent: w.ascent });
    }
    workouts.sort_by_key(|w| w.start);
    Ok(Data { daily, workouts, app_version: String::new(), sport: false })
}

/// Une ligne de la table `workouts`.
#[derive(Clone, Debug)]
pub struct RawWorkout {
    pub sport: String,
    pub start: i64,
    pub end: i64,
    pub distance: Option<f64>,
    pub kcal: Option<f64>,
    pub source: String,
    pub ascent: Option<f64>,
}

/// Comme Moni-vie (`WorkoutMerge`) : deux séances qui se chevauchent à moitié au moins n'en font
/// qu'une, celle de la source prioritaire, complétée par l'autre.
pub fn merge_workouts(mut list: Vec<RawWorkout>, order: &[String]) -> Vec<RawWorkout> {
    list.sort_by_key(|w| (rank(&w.source, order), w.start));
    let mut kept: Vec<RawWorkout> = Vec::new();
    for w in list {
        let overlap = |k: &RawWorkout| {
            let (s, e) = (k.start.max(w.start), k.end.min(w.end));
            let shortest = ((k.end - k.start).min(w.end - w.start) as f64 / 60_000.0).max(1.0);
            if e > s { (e - s) as f64 / 60_000.0 / shortest } else { 0.0 }
        };
        match kept.iter().position(|k| overlap(k) >= 0.5) {
            None => kept.push(w),
            Some(i) => {
                let k = &mut kept[i];
                if k.sport == "other" { k.sport = w.sport.clone(); }
                k.distance = k.distance.or(w.distance);
                k.kcal = k.kcal.or(w.kcal);
                k.ascent = k.ascent.or(w.ascent);
            }
        }
    }
    kept
}

fn sport_label(s: &str) -> String {
    match s {
        "running" => "Course".into(),
        "walking" => "Marche".into(),
        "cycling" | "biking" => "Vélo".into(),
        "swimming" => "Natation".into(),
        "strength" | "weightlifting" => "Musculation".into(),
        "hiking" => "Randonnée".into(),
        "yoga" => "Yoga".into(),
        "mtb" => "VTT".into(),
        "trail" => "Trail".into(),
        "roller" => "Roller".into(),
        "skateboard" => "Skateboard".into(),
        "kayak" => "Kayak".into(),
        "skiing" => "Ski".into(),
        other => capitalize(&other.replace('_', " ")),
    }
}

/// Moyenne des valeurs journalières de la période (en unité affichée).
fn avg(series: &BTreeMap<NaiveDate, f64>, m: &Metric, from: NaiveDate, to: NaiveDate) -> Option<f64> {
    let v: Vec<f64> = series.range(from..=to).map(|(_, x)| m.display(*x)).collect();
    if v.is_empty() { None } else { Some(v.iter().sum::<f64>() / v.len() as f64) }
}

fn with_unit(m: &Metric, v: f64) -> String {
    let n = num(v, m.decimals);
    if m.unit.is_empty() { n } else if m.unit.starts_with('/') { format!("{n}{}", m.unit) } else { format!("{n} {}", m.unit) }
}

/// Couleur d'une famille de mesures (la même partout).
fn category_color(cat: &str) -> u8 {
    match cat {
        "Sommeil" => color::VIOLET,
        "Cœur et circulation" => color::RED,
        "Composition corporelle" => color::AQUA,
        "Respiration et température" => color::YELLOW,
        "Activité" => color::GREEN,
        _ => color::ORANGE,
    }
}

/// Mesures mises en avant (dans cet ordre) quand elles existent.
const HIGHLIGHTS: [&str; 6] = ["steps", "sleep_total", "weight", "hr_resting", "active_kcal", "hrv"];

pub fn report(d: &Data, period: Period, anchor: NaiveDate, today: NaiveDate) -> Report {
    let (from, to) = period.range(anchor);
    let (pf, pt) = period.range(period.shift(anchor, -1));
    let chart_to = to;
    let to = to.min(today);
    let mut r = Report::default();
    let present: Vec<&Metric> = metrics::METRICS.iter().filter(|m| d.daily.get(m.key).is_some_and(|s| s.range(from..=to).next().is_some())).collect();
    let workouts: Vec<&Workout> = d.workouts.iter().filter(|w| { let day = w.start.date_naive(); day >= from && day <= to }).collect();
    if present.is_empty() && workouts.is_empty() {
        r.recap.push("Aucune mesure sur cette période.".into());
        return r;
    }
    let per_day = |m: &Metric| if m.kind == Kind::Total && period != Period::Day { " / jour" } else { "" };
    // Moni-sport : les chiffres du sport en tête
    if d.sport {
        let before: Vec<&Workout> = d.workouts.iter().filter(|w| { let day = w.start.date_naive(); day >= pf && day <= pt }).collect();
        if !workouts.is_empty() || !before.is_empty() {
            let sum = |l: &[&Workout], f: fn(&Workout) -> f64| l.iter().map(|w| f(w)).sum::<f64>();
            let kpi = |label: &str, value: String, unit: &str, now: f64, was: f64| Kpi { label: label.into(), value, unit: unit.into(), delta: change(Some(now), Some(was)), better: 1 };
            r.kpis.push(kpi("Séances", workouts.len().to_string(), "", workouts.len() as f64, before.len() as f64));
            let (km, km_b) = (sum(&workouts, |w| w.distance_km.unwrap_or(0.0)), sum(&before, |w| w.distance_km.unwrap_or(0.0)));
            if km > 0.0 || km_b > 0.0 {
                r.kpis.push(kpi("Distance", num(km, 1), "km", km, km_b));
            }
            let (up, up_b) = (sum(&workouts, |w| w.ascent.unwrap_or(0.0)), sum(&before, |w| w.ascent.unwrap_or(0.0)));
            if up >= 1.0 || up_b >= 1.0 {
                r.kpis.push(kpi("Dénivelé", num(up, 0), "m", up, up_b));
            }
            let (h, h_b) = (sum(&workouts, |w| w.minutes) / 60.0, sum(&before, |w| w.minutes) / 60.0);
            r.kpis.push(kpi("Durée", hours(h), "", h, h_b));
        }
    }
    for key in HIGHLIGHTS {
        if r.kpis.len() >= 4 {
            break;
        }
        let Some(m) = present.iter().find(|m| m.key == key) else { continue };
        let s = &d.daily[m.key];
        let (now, before) = (avg(s, m, from, to), avg(s, m, pf, pt));
        r.kpis.push(Kpi { label: m.short.to_string(), value: now.map(|v| num(v, m.decimals)).unwrap_or("–".into()), unit: format!("{}{}", m.unit, per_day(m)), delta: change(now, before), better: m.better });
        if r.kpis.len() == 4 {
            break;
        }
    }

    // Récapitulatif
    let days_with_data = d.daily.values().flat_map(|s| s.range(from..=to).map(|(d, _)| *d)).collect::<std::collections::HashSet<_>>().len();
    if period != Period::Day {
        r.recap.push(format!("Des mesures sur {days_with_data} jour{}.", if days_with_data > 1 { "s" } else { "" }));
    }
    for key in ["steps", "sleep_total", "weight"] {
        let Some(m) = metrics::by_key(key) else { continue };
        let Some(s) = d.daily.get(key) else { continue };
        let Some(v) = avg(s, m, from, to) else { continue };
        let ch = change(Some(v), avg(s, m, pf, pt)).filter(|c| c.abs() >= 0.02);
        let what = match key {
            "steps" => format!("{} pas{}", num(v, 0), if period == Period::Day { String::new() } else { " par jour en moyenne".into() }),
            "sleep_total" => format!("{} de sommeil{}", hours(v), if period == Period::Day { String::new() } else { " par nuit".into() }),
            _ => {
                let first = s.range(from..=to).next().map(|x| m.display(*x.1));
                let last = s.range(from..=to).last().map(|x| m.display(*x.1));
                match (first, last) {
                    (Some(a), Some(b)) if period != Period::Day && (b - a).abs() >= 0.05 => format!("Poids : de {} à {} kg ({}{} kg)", num(a, 1), num(b, 1), if b > a { "+" } else { "−" }, num((b - a).abs(), 1)),
                    _ => format!("Poids : {} kg", num(v, 1)),
                }
            }
        };
        r.recap.push(format!("{}{}.", capitalize(&what), if key == "weight" { String::new() } else { ch.map(|c| compared(c, period)).unwrap_or_default() }));
    }
    if !workouts.is_empty() {
        let mins: f64 = workouts.iter().map(|w| w.minutes).sum();
        r.recap.push(format!("{} séance{} de sport, {} au total.", workouts.len(), if workouts.len() > 1 { "s" } else { "" }, hours(mins / 60.0)));
        let ascent: f64 = workouts.iter().filter_map(|w| w.ascent).sum();
        if ascent >= 1.0 {
            let km: f64 = workouts.iter().filter_map(|w| w.distance_km).sum();
            r.recap.push(format!("{} km parcourus, {} m de dénivelé positif.", num(km, 1), num(ascent, 0)));
        }
    }

    // Graphiques : une mesure par graphique (mises en avant d'abord)
    let mut ordered: Vec<&Metric> = HIGHLIGHTS.iter().filter_map(|k| present.iter().find(|m| m.key == *k).copied()).collect();
    ordered.extend(present.iter().filter(|m| !HIGHLIGHTS.contains(&m.key)).copied());
    if period != Period::Day {
        for m in &ordered {
            let s = &d.daily[m.key];
            let trend = m.kind == Kind::Average && m.category != "Sommeil";
            r.charts.push(Chart::series(
                format!("{}{}", m.label, if m.unit.is_empty() { String::new() } else { format!(" ({})", m.unit) }),
                day_bars(period, from, chart_to, today, |day| s.get(&day).map(|v| m.display(*v)), m.unit, m.decimals),
                if trend { ChartKind::Curve } else { ChartKind::Bars },
                category_color(m.category),
                m.unit,
                m.decimals,
            ));
        }
    }
    // Phases de sommeil (moyenne par nuit) : en parts de la nuit
    let phases: Vec<(&str, f64)> = [("Profond", "sleep_deep"), ("Paradoxal", "sleep_rem"), ("Léger", "sleep_light"), ("Éveillé", "sleep_awake")]
        .iter()
        .filter_map(|(label, key)| {
            let m = metrics::by_key(key)?;
            let v = avg(d.daily.get(*key)?, m, from, to)?;
            Some((*label, if m.unit == "min" { v / 60.0 } else { v }))
        })
        .collect();
    if phases.len() >= 2 {
        let total: f64 = phases.iter().map(|p| p.1).sum::<f64>().max(1e-9);
        let mut c = Chart::parts(
            "Phases de sommeil (moyenne par nuit)",
            phases.iter().map(|(l, h)| Bar { label: (*l).into(), value: *h, tooltip: format!("{l} : {} ({} %)", hours(*h), (h / total * 100.0).round()), date: None, empty: *h <= 0.0 }).collect(),
            ChartKind::Pie,
            "h",
            1,
        );
        c.color = color::VIOLET;
        r.charts.insert(r.charts.len().min(2), c);
    }

    // Sections : chaque famille, avec l'évolution
    for cat in metrics::CATEGORIES {
        let rows: Vec<Row> = ordered
            .iter()
            .filter(|m| m.category == cat)
            .filter_map(|m| {
                let s = &d.daily[m.key];
                let v = avg(s, m, from, to)?;
                let ch = change(Some(v), avg(s, m, pf, pt));
                let note = ch.filter(|c| c.abs() >= 0.005).map(|c| {
                    let good = match m.better { 1 => c > 0.0, -1 => c < 0.0, _ => true };
                    format!("{:+.0} % vs {}{}", c * 100.0, period.previous_label(), if m.better != 0 { if good { " · mieux" } else { " · moins bien" } } else { "" })
                });
                Some(Row::new(m.label, format!("{}{}", with_unit(m, v), per_day(m))).note_opt(note))
            })
            .collect();
        if !rows.is_empty() {
            r.sections.push(Section::new(cat, if period == Period::Day { None } else { Some("moyenne sur la période".into()) }, category_color(cat), rows));
        }
    }
    if !workouts.is_empty() {
        let mut by_sport: BTreeMap<String, (usize, f64, f64, f64)> = BTreeMap::new();
        let mut climb: HashMap<String, f64> = HashMap::new();
        for w in &workouts {
            let e = by_sport.entry(sport_label(&w.sport)).or_default();
            e.0 += 1;
            e.1 += w.minutes;
            e.2 += w.distance_km.unwrap_or(0.0);
            e.3 += w.kcal.unwrap_or(0.0);
            *climb.entry(sport_label(&w.sport)).or_default() += w.ascent.unwrap_or(0.0);
        }
        let mut sports: Vec<(String, (usize, f64, f64, f64))> = by_sport.into_iter().collect();
        sports.sort_by(|a, b| b.1 .1.total_cmp(&a.1 .1));
        let max = sports.first().map(|s| s.1 .1).unwrap_or(1.0).max(1.0);
        let section = Section::new(
            "Sport",
            Some(format!("{} séance{}", workouts.len(), if workouts.len() > 1 { "s" } else { "" })),
            color::GREEN,
            sports
                .into_iter()
                .map(|(s, (n, min, km, kcal))| {
                    let up = climb.get(&s).copied().unwrap_or(0.0);
                    Row::new(s, hours(min / 60.0)).share((min / max) as f32).amount(min).note(
                        [format!("{n} séance{}", if n > 1 { "s" } else { "" }), if km > 0.0 { format!("{} km", num(km, 1)) } else { String::new() }, if up >= 1.0 { format!("D+ {} m", num(up, 0)) } else { String::new() }, if kcal > 0.0 { format!("{} kcal", num(kcal, 0)) } else { String::new() }]
                            .into_iter()
                            .filter(|x| !x.is_empty())
                            .collect::<Vec<_>>()
                            .join(" · "),
                    )
                })
                .collect(),
        );
        r.sections.push(if section.rows.len() >= 2 { section.pie(0.0) } else { section });
    }
    r
}

/// 7,25 h → « 7 h 15 »
fn hours(h: f64) -> String {
    let m = (h * 60.0).round() as i64;
    if m < 60 { format!("{m} min") } else { format!("{} h {:02}", m / 60, m % 60) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decrypts_what_the_phone_wrote() {
        // Fichier chiffré par Java (même algorithme que Moni-vie), mot de passe « motdepasse-test »
        let data = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/testdata/Moni-vie-2026-12-03_08h30.monivie")).unwrap();
        assert!(matches!(decrypt(&data, "mauvais"), Err(Error::WrongPassword)));
        assert!(matches!(decrypt(b"pas une sauvegarde du tout, vraiment pas", "x"), Err(Error::NotMonivie)));
        let zip = decrypt(&data, "motdepasse-test").unwrap();
        let d = read(&zip).unwrap();
        assert_eq!(d.app_version, "1.4.0");
        // Withings passe avant Health Connect : 9 000 pas chaque jour
        let steps = &d.daily["steps"];
        assert!(steps.values().all(|v| (*v - 9000.0).abs() < 1e-9));
        assert_eq!(d.workouts.len(), 1);
        let today = NaiveDate::from_ymd_opt(2026, 12, 3).unwrap();
        let r = report(&d, Period::Month, NaiveDate::from_ymd_opt(2026, 11, 15).unwrap(), today);
        assert_eq!(r.kpis[0].label, "Pas");
        assert!(r.recap.iter().any(|l| l.starts_with("9\u{202f}000 pas")), "{:?}", r.recap);
        assert!(r.recap.iter().any(|l| l.starts_with("Poids : de 80,0 à")), "{:?}", r.recap);
        assert!(r.charts.iter().any(|c| c.title.starts_with("Poids") && c.is_trend()));
        // La séance de test date du 24 novembre 2025
        let w = report(&d, Period::Month, NaiveDate::from_ymd_opt(2025, 11, 24).unwrap(), today);
        assert!(w.sections.iter().any(|s| s.title == "Sport"), "{:?}", w.sections);
        assert_eq!(hours(7.25), "7 h 15");
    }

    #[test]
    fn same_workout_from_two_sources_counts_once() {
        let order: Vec<String> = DEFAULT_ORDER.iter().map(|s| s.to_string()).collect();
        let w = |source: &str, start: i64, end: i64, d: Option<f64>, up: Option<f64>| RawWorkout { sport: "running".into(), start, end, distance: d, kcal: None, source: source.into(), ascent: up };
        // Sortie GPS de Moni-vie, recopiée dans Health Connect ; une autre séance le soir
        let list = vec![w("hc", 1_000, 3_600_000, Some(5_100.0), None), w("gps", 0, 3_600_000, Some(5_000.0), Some(80.0)), w("hc", 40_000_000, 43_600_000, None, None)];
        let m = merge_workouts(list, &order);
        assert_eq!(m.len(), 2);
        assert_eq!(m[0].source, "gps");
        assert_eq!(m[0].distance, Some(5_000.0));
        assert_eq!(m[0].ascent, Some(80.0));
    }

    /// Moni-sport : séances, distance, dénivelé et durée en tête, comparés à la semaine d'avant.
    #[test]
    fn sport_edition_puts_workouts_first() {
        use chrono::TimeZone;
        let at = |d: u32, h: u32| chrono::Local.with_ymd_and_hms(2026, 12, d, h, 0, 0).unwrap();
        let w = |d: u32, km: f64, up: f64| Workout { sport: "hiking".into(), start: at(d, 9), minutes: 120.0, distance_km: Some(km), kcal: None, ascent: Some(up) };
        let mut daily = HashMap::new();
        daily.insert("steps".to_string(), BTreeMap::from([(NaiveDate::from_ymd_opt(2026, 12, 8).unwrap(), 9000.0)]));
        let data = Data { daily, workouts: vec![w(1, 8.0, 300.0), w(8, 10.0, 500.0), w(9, 6.0, 250.0)], app_version: "1.1.0".into(), sport: true };
        let day = NaiveDate::from_ymd_opt(2026, 12, 9).unwrap();
        let r = report(&data, Period::Week, day, day);
        let labels: Vec<&str> = r.kpis.iter().map(|k| k.label.as_str()).collect();
        assert_eq!(labels, ["Séances", "Distance", "Dénivelé", "Durée"]);
        assert_eq!(r.kpis[0].value, "2");
        assert_eq!(r.kpis[1].value, "16,0");
        assert_eq!(r.kpis[2].value, "750");
        assert!((r.kpis[0].delta.unwrap() - 1.0).abs() < 1e-9); // 2 séances contre 1
        // Moni-vie : les mesures de santé restent en tête
        let vie = Data { sport: false, ..data };
        assert_eq!(report(&vie, Period::Week, day, day).kpis[0].label, "Pas");
    }

    /// Une base en mode WAL (en-tête 2, 2) s'ouvre quand même en mémoire.
    #[test]
    fn opens_a_wal_database_in_memory() {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("x.db");
        let c = rusqlite::Connection::open(&p).unwrap();
        c.pragma_update(None, "journal_mode", "WAL").unwrap();
        c.execute_batch("CREATE TABLE t (a); INSERT INTO t VALUES (7);").unwrap();
        c.close().unwrap();
        let bytes = std::fs::read(&p).unwrap();
        assert_eq!(bytes[18], 2);
        let n: i64 = open_db(&bytes).unwrap().query_row("SELECT a FROM t", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 7);
    }
}

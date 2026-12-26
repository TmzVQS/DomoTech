//! Lecture d'un envoi de l'iPhone : `export.xml` (format d'Apple Santé, plus `DayStat`, `HourStat` et `Goals`) et
//! tracés GPX. Reprend les règles de Moni-vie (`AppleHealthImport.kt`) : mêmes mesures, mêmes unités.

use crate::sante::{Jeu, Nuit, Objectifs, Point, Seance};
use anyhow::{bail, Context, Result};
use chrono::{DateTime, Duration, Local, NaiveDate};
use quick_xml::events::{BytesStart, Event};
use std::collections::{BTreeMap, HashMap};
use std::io::Read;

const Q: &str = "HKQuantityTypeIdentifier";

/// Mesures ponctuelles et fréquentes : moyenne du jour.
const MOYENNES: &[(&str, &str)] = &[
    ("BodyMass", "weight"), ("BodyFatPercentage", "fat_ratio"), ("LeanBodyMass", "lean_mass"), ("BloodPressureSystolic", "systolic"),
    ("BloodPressureDiastolic", "diastolic"), ("BodyTemperature", "body_temp"), ("BloodGlucose", "glucose"), ("VO2Max", "vo2max"),
    ("HeartRateRecoveryOneMinute", "hr_recovery"), ("AtrialFibrillationBurden", "afib_burden"), ("AppleWalkingSteadiness", "walk_steadiness"),
    ("SixMinuteWalkTestDistance", "six_min_walk"), ("WaistCircumference", "waist"), ("BasalBodyTemperature", "basal_temp"),
    ("RestingHeartRate", "hr_resting"), ("HeartRateVariabilitySDNN", "hrv_sdnn"), ("OxygenSaturation", "spo2"), ("RespiratoryRate", "resp_rate"),
    ("AppleSleepingWristTemperature", "skin_temp"), ("WalkingHeartRateAverage", "hr_walking"), ("WalkingSpeed", "walk_speed"),
    ("WalkingStepLength", "step_length"), ("WalkingAsymmetryPercentage", "walk_asymmetry"), ("WalkingDoubleSupportPercentage", "double_support"),
    ("StairAscentSpeed", "stair_up"), ("StairDescentSpeed", "stair_down"), ("EnvironmentalAudioExposure", "env_noise"),
    ("HeadphoneAudioExposure", "headphone_noise"), ("AppleSleepingBreathingDisturbances", "sleep_breathing"),
];

/// Cumuls : somme du jour par appareil, puis l'appareil le plus complet.
const CUMULS: &[(&str, &str)] = &[
    ("StepCount", "steps"), ("DistanceWalkingRunning", "distance"), ("ActiveEnergyBurned", "active_kcal"), ("FlightsClimbed", "floors"),
    ("AppleExerciseTime", "active_min"), ("DietaryEnergyConsumed", "energy_in"), ("DietaryProtein", "protein"), ("DietaryCarbohydrates", "carbs"),
    ("DietarySugar", "sugar"), ("DietaryFatTotal", "fat"), ("DietaryFiber", "fiber"), ("DietaryWater", "hydration"),
    ("DietaryFatSaturated", "saturated_fat"), ("DietarySodium", "sodium"), ("DietaryCaffeine", "caffeine"), ("NumberOfAlcoholicBeverages", "alcohol"),
    ("AppleStandTime", "stand_min"), ("TimeInDaylight", "daylight"),
];

/// Statistiques de séance gardées en plus (moyenne).
const EXTRAS: &[(&str, &str)] = &[
    ("RunningPower", "power"), ("CyclingPower", "power"), ("CyclingCadence", "cadence"), ("RunningStrideLength", "stride"),
    ("RunningVerticalOscillation", "vosc"), ("RunningGroundContactTime", "gct"), ("WorkoutEffortScore", "effort"),
];

fn cherche(t: &[(&str, &'static str)], k: &str) -> Option<&'static str> {
    t.iter().find(|x| x.0 == k).map(|x| x.1)
}

fn sport(apple: &str) -> &'static str {
    match apple.trim_start_matches("HKWorkoutActivityType") {
        "Running" => "running", "Walking" => "walking", "Hiking" => "hiking", "Cycling" => "cycling", "Swimming" => "swimming",
        "TraditionalStrengthTraining" | "FunctionalStrengthTraining" => "strength", "HighIntensityIntervalTraining" => "hiit",
        "Yoga" => "yoga", "Pilates" => "pilates", "Elliptical" => "elliptical", "Rowing" => "rowing", "Soccer" => "football",
        "Basketball" => "basketball", "Tennis" => "tennis", "Badminton" => "badminton", "Climbing" => "climbing",
        "Boxing" | "MartialArts" | "Kickboxing" => "boxing", "Dance" | "SocialDance" | "CardioDance" => "dancing",
        "DownhillSkiing" | "CrossCountrySkiing" => "skiing", "SkatingSports" => "roller", "PaddleSports" => "kayak",
        _ => "other",
    }
}

/// Vers l'unité gardée ; `None` si l'unité est inconnue.
fn convertit(cle: &str, unite: &str, v: f64) -> Option<f64> {
    let pourcent = crate::mesures::de(cle).is_some_and(|m| m.unite == "%");
    let r = match unite {
        "kg" | "count" | "count/min" | "ms" | "mmHg" | "degC" | "min" | "kcal" | "Cal" | "g" | "mg" | "W" | "m" | "cm" | "L" | "mmol/L" | "km/hr" | "km/h" | "m/s" | "dBASPL" | "dB" => v,
        "lb" => v * 0.453_592_37,
        "%" => if pourcent { v * 100.0 } else { v },
        "degF" => (v - 32.0) / 1.8,
        "km" => v * 1000.0,
        "mi" => v * 1609.344,
        "kJ" => v / 4.184,
        "mL" => v / 1000.0,
        "mg/dL" => v / 18.016,
        u if u.starts_with("mmol<") => v,
        u if u.starts_with("mL/") || u.starts_with("ml/") => v,
        _ => return None,
    };
    r.is_finite().then_some(r)
}

/// « 4523 cm », « 45.2 m », « 148 ft » → mètres.
fn metres(s: &str) -> Option<f64> {
    let mut p = s.split_whitespace();
    let v: f64 = p.next()?.parse().ok()?;
    match p.next() {
        Some("cm") => Some(v / 100.0),
        Some("km") => Some(v * 1000.0),
        Some("ft") => Some(v * 0.3048),
        Some("m") | None => Some(v),
        _ => None,
    }
}

fn instant(s: Option<&String>) -> Option<DateTime<Local>> {
    DateTime::parse_from_str(s?, "%Y-%m-%d %H:%M:%S %z").ok().map(|d| d.with_timezone(&Local))
}

#[derive(Default, Clone, Copy)]
struct Moy {
    somme: f64,
    n: f64,
    min: f64,
    max: f64,
}

impl Moy {
    fn ajoute(&mut self, v: f64) {
        if self.n == 0.0 { self.min = v; self.max = v; }
        self.somme += v;
        self.n += 1.0;
        self.min = self.min.min(v);
        self.max = self.max.max(v);
    }
}

#[derive(Default)]
pub struct Lu {
    pub jeu: Jeu,
    pub objectifs: Option<Objectifs>,
    pub taille_cm: Option<f64>,
    /// Séance → fichier GPX de l'archive.
    pub traces: HashMap<String, String>,
}

/// Nuit d'une période de sommeil : celle du jour du réveil (une nuit va de 18 h à 18 h, comme dans Santé).
fn jour_de_nuit(fin: DateTime<Local>) -> NaiveDate {
    (fin.naive_local() + Duration::hours(6) - Duration::seconds(1)).date()
}

fn attributs(e: &BytesStart) -> HashMap<String, String> {
    e.attributes().with_checks(false).flatten()
        .filter_map(|a| Some((String::from_utf8_lossy(a.key.as_ref()).into_owned(), a.normalized_value(quick_xml::XmlVersion::Implicit1_0).ok()?.into_owned())))
        .collect()
}

pub fn lit_xml(xml: &[u8]) -> Result<Lu> {
    let mut r = quick_xml::Reader::from_reader(xml);
    let mut lu = Lu::default();
    let mut moyennes: HashMap<(&'static str, NaiveDate), Moy> = HashMap::new();
    let mut coeur: HashMap<NaiveDate, Moy> = HashMap::new();
    let mut cumuls: HashMap<(&'static str, NaiveDate, String), f64> = HashMap::new();
    let mut base: HashMap<(NaiveDate, String), f64> = HashMap::new();
    let mut regles: HashMap<NaiveDate, f64> = HashMap::new();
    let mut sommeil: HashMap<(NaiveDate, String), Vec<(i64, i64, u8)>> = HashMap::new();
    let mut seance: Option<Seance> = None;
    let mut buf_ok = false;

    loop {
        let ev = r.read_event().context("envoi illisible")?;
        let (e, vide) = match &ev {
            Event::Eof => break,
            Event::End(e) if e.name().as_ref() == b"Workout" => {
                if let Some(s) = seance.take() { lu.jeu.seances.insert(s.id.clone(), s); }
                continue;
            }
            Event::Start(e) => (e, false),
            Event::Empty(e) => (e, true),
            _ => continue,
        };
        let a = attributs(e);
        let f = |k: &str| a.get(k).and_then(|v| v.parse::<f64>().ok()).filter(|v| v.is_finite());
        let unite = a.get("unit").map(String::as_str).unwrap_or("");
        match e.name().as_ref() {
            b"HealthData" => buf_ok = true,
            b"Goals" => lu.objectifs = Some(Objectifs { bouger: f("move").unwrap_or(0.0), exercice: f("exercise").unwrap_or(0.0), debout: f("stand").unwrap_or(0.0) }),
            b"DayStat" | b"HourStat" => {
                let (Some(t), Some(jour)) = (a.get("type"), a.get("date").and_then(|d| d.parse::<NaiveDate>().ok())) else { continue };
                let t = t.trim_start_matches(Q);
                if e.name().as_ref() == b"HourStat" {
                    let Some(h) = a.get("hour").and_then(|h| h.parse::<usize>().ok()).filter(|h| *h < 24) else { continue };
                    let mut pose = |cle: &str, v: f64| lu.jeu.heures.entry(cle.into()).or_default().entry(jour).or_insert_with(|| vec![None; 24])[h] = Some(v as f32);
                    if t == "HeartRate" {
                        for (cle, k) in [("hr_avg", "avg"), ("hr_min", "min"), ("hr_max", "max")] { if let Some(v) = f(k) { pose(cle, v); } }
                    } else if let Some(cle) = cherche(CUMULS, t)
                        && let Some(v) = f("sum").and_then(|v| convertit(cle, unite, v)) { pose(cle, v); }
                    continue;
                }
                let source = a.get("sourceName").cloned().unwrap_or_default();
                if t == "HeartRate" {
                    if let Some(m) = f("avg") { coeur.insert(jour, Moy { somme: m, n: 1.0, min: f("min").unwrap_or(m), max: f("max").unwrap_or(m) }); }
                } else if t == "BasalEnergyBurned" {
                    if let Some(v) = f("sum").and_then(|v| convertit("", unite, v)) { *base.entry((jour, source)).or_default() += v; }
                } else if let Some(cle) = cherche(CUMULS, t) {
                    if let Some(v) = f("sum").and_then(|v| convertit(cle, unite, v)) { *cumuls.entry((cle, jour, source)).or_default() += v; }
                } else if let Some(cle) = cherche(MOYENNES, t)
                    && let Some(v) = f("avg").and_then(|v| convertit(cle, unite, v)) { moyennes.entry((cle, jour)).or_default().ajoute(v); }
            }
            b"Record" => {
                let (Some(t), Some(debut)) = (a.get("type"), instant(a.get("startDate"))) else { continue };
                let jour = debut.date_naive();
                let source = a.get("sourceName").cloned().unwrap_or_default();
                let valeur = a.get("value").map(String::as_str).unwrap_or("");
                let mut compte = |cle: &'static str, n: f64| *cumuls.entry((cle, jour, source.clone())).or_default() += n;
                match t.trim_start_matches("HKCategoryTypeIdentifier").trim_start_matches("HKDataTypeIdentifier") {
                    "SleepAnalysis" => {
                        let Some(fin) = instant(a.get("endDate")).filter(|f| *f > debut) else { continue };
                        let phase = match valeur.trim_start_matches("HKCategoryValueSleepAnalysis") {
                            "AsleepDeep" => 0, "AsleepREM" => 1, "AsleepCore" => 2, "AsleepUnspecified" | "Asleep" => 3, "Awake" => 4, "InBed" => 5,
                            _ => continue,
                        };
                        sommeil.entry((jour_de_nuit(fin), source)).or_default().push((debut.timestamp(), fin.timestamp(), phase));
                    }
                    "HighHeartRateEvent" => compte("alert_high_hr", 1.0),
                    "LowHeartRateEvent" => compte("alert_low_hr", 1.0),
                    "IrregularHeartRhythmEvent" => compte("alert_irregular", 1.0),
                    "IntermenstrualBleeding" => compte("spotting", 1.0),
                    "AppleStandHour" => if valeur.ends_with("Stood") { compte("stand_hours", 1.0) },
                    "OvulationTestResult" => if valeur.ends_with("Positive") || valeur.ends_with("LuteinizingHormoneSurge") { compte("ovulation_positive", 1.0) },
                    "MenstrualFlow" => {
                        let n = if valeur.ends_with("Medium") { 2.0 } else if valeur.ends_with("Heavy") { 3.0 } else if valeur.ends_with("Light") || valeur.ends_with("Unspecified") { 1.0 } else { continue };
                        let g = regles.entry(jour).or_default();
                        *g = g.max(n);
                    }
                    "MindfulSession" => if let Some(fin) = instant(a.get("endDate")) { compte("mindful_min", (fin - debut).num_seconds().max(0) as f64 / 60.0) },
                    "Electrocardiogram" => {
                        compte("ecg_count", 1.0);
                        if valeur == "atrialFibrillation" { compte("ecg_afib", 1.0); }
                    }
                    "StateOfMind" => if let Ok(v) = valeur.parse::<f64>() { moyennes.entry(("mood", jour)).or_default().ajoute(v * 100.0) },
                    autre => {
                        let Some(v) = valeur.parse::<f64>().ok().filter(|v| v.is_finite()) else { continue };
                        let t = autre.trim_start_matches(Q);
                        if t == "HeartRate" {
                            coeur.entry(jour).or_default().ajoute(v);
                        } else if t == "Height" {
                            lu.taille_cm = Some(match unite { "m" => v * 100.0, "ft" => v * 30.48, "in" => v * 2.54, _ => v });
                        } else if t == "BasalEnergyBurned" {
                            if let Some(v) = convertit("", unite, v) { *base.entry((jour, source)).or_default() += v; }
                        } else if let Some(cle) = cherche(CUMULS, t) {
                            if let Some(v) = convertit(cle, unite, v) { compte(cle, v); }
                        } else if let Some(cle) = cherche(MOYENNES, t)
                            && let Some(v) = convertit(cle, unite, v) { moyennes.entry((cle, jour)).or_default().ajoute(v); }
                    }
                }
            }
            b"Food" => {
                let Some(t) = instant(a.get("startDate")) else { continue };
                let texte = |k: &str| a.get(k).map(|s| s.chars().filter(|c| !c.is_control()).take(120).collect::<String>().trim().to_string()).unwrap_or_default();
                let g = |k: &str| f(k).unwrap_or(0.0).clamp(0.0, 20_000.0);
                use chrono::Timelike;
                lu.jeu.repas.entry(t.date_naive()).or_default().push(crate::sante::Aliment {
                    minute: (t.hour() * 60 + t.minute()) as u16, nom: texte("name"), repas: texte("meal"), source: texte("sourceName"),
                    kcal: g("kcal"), proteines: g("protein"), glucides: g("carbs"), lipides: g("fat"), fibres: g("fiber"), sucres: g("sugar"),
                });
            }
            b"Workout" => {
                let (Some(d), Some(fin)) = (instant(a.get("startDate")), instant(a.get("endDate"))) else { continue };
                let dist = |v: f64| convertit("distance", a.get("totalDistanceUnit").map(String::as_str).unwrap_or("m"), v);
                let s = Seance {
                    id: format!("apple:{}", d.timestamp_millis()), sport: sport(a.get("workoutActivityType").map(String::as_str).unwrap_or("")).into(),
                    debut: d.timestamp_millis(), fin: fin.timestamp_millis(), distance: f("totalDistance").and_then(dist), kcal: f("totalEnergyBurned"),
                    source: a.get("sourceName").cloned().unwrap_or_default(), ..Default::default()
                };
                if vide { lu.jeu.seances.insert(s.id.clone(), s); } else { seance = Some(s); }
            }
            b"FileReference" => if let (Some(s), Some(p)) = (&seance, a.get("path").filter(|p| p.ends_with(".gpx"))) {
                lu.traces.insert(s.id.clone(), p.trim_start_matches('/').to_string());
            },
            b"MetadataEntry" => if let Some(s) = seance.as_mut()
                && a.get("key").is_some_and(|k| k == "HKElevationAscended")
                && let Some(m) = a.get("value").and_then(|v| metres(v)).filter(|m| *m > 0.0) { s.denivele = Some(m); },
            b"WorkoutStatistics" => {
                let (Some(s), Some(t)) = (seance.as_mut(), a.get("type")) else { continue };
                match t.trim_start_matches(Q) {
                    "ActiveEnergyBurned" => s.kcal = f("sum").and_then(|v| convertit("", unite, v)).or(s.kcal),
                    "DistanceWalkingRunning" | "DistanceCycling" | "DistanceSwimming" | "DistanceDownhillSnowSports" => s.distance = f("sum").and_then(|v| convertit("distance", unite, v)).or(s.distance),
                    "HeartRate" => { s.fc_moy = f("average").or(s.fc_moy); s.fc_max = f("maximum").or(s.fc_max); }
                    "RunningSpeed" | "CyclingSpeed" => if let Some(v) = f("maximum") {
                        s.extras.insert("max_speed".into(), match unite { "m/s" => v * 3.6, "mi/hr" => v * 1.609_344, _ => v });
                    },
                    k => if let Some(cle) = cherche(EXTRAS, k) {
                        if let Some(v) = f("average") { s.extras.insert(cle.into(), v); }
                        if cle == "power" && let Some(v) = f("maximum") { s.extras.insert("max_power".into(), v); }
                    },
                }
            }
            _ => {}
        }
    }
    if !buf_ok { bail!("ce n'est pas un envoi de Santé"); }

    let mut pose = |cle: &str, j: NaiveDate, v: f64| if v.is_finite() { lu.jeu.jours.entry(cle.into()).or_default().insert(j, v); };
    for ((cle, j), m) in moyennes { pose(cle, j, m.somme / m.n); }
    for (j, m) in coeur { pose("hr_avg", j, m.somme / m.n); pose("hr_min", j, m.min); pose("hr_max", j, m.max); }
    for (j, v) in regles { pose("menstruation", j, v); }
    // Cumuls : l'appareil qui a la plus grande valeur du jour ; calories totales = actives + base du même appareil
    let mut mieux: HashMap<(&'static str, NaiveDate), (f64, String)> = HashMap::new();
    for ((cle, j, src), v) in cumuls {
        let e = mieux.entry((cle, j)).or_insert((0.0, String::new()));
        if v > e.0 { *e = (v, src); }
    }
    for ((cle, j), (v, src)) in mieux {
        if v <= 0.0 { continue; }
        pose(cle, j, v);
        if cle == "active_kcal" && let Some(b) = base.get(&(j, src)) { pose("total_kcal", j, v + b); }
    }
    // Sommeil : l'appareil qui a enregistré le plus de sommeil cette nuit-là
    let mut nuits: BTreeMap<NaiveDate, (i64, Vec<(i64, i64, u8)>)> = BTreeMap::new();
    for ((j, _), l) in sommeil {
        let dormi: i64 = l.iter().filter(|p| p.2 < 4).map(|p| p.1 - p.0).sum();
        if dormi > 0 && nuits.get(&j).is_none_or(|n| dormi > n.0) { nuits.insert(j, (dormi, l)); }
    }
    for (j, (_, mut l)) in nuits {
        l.sort();
        let min = |ph: u8| l.iter().filter(|p| p.2 == ph).map(|p| p.1 - p.0).sum::<i64>() as f64 / 60.0;
        let (profond, rem, leger, autre, eveil, lit) = (min(0), min(1), min(2), min(3), min(4), min(5));
        let dormi = profond + rem + leger + autre;
        pose("sleep_total", j, dormi);
        if profond + rem + leger > 0.0 {
            for (cle, v) in [("sleep_deep", profond), ("sleep_rem", rem), ("sleep_light", leger), ("sleep_awake", eveil)] { pose(cle, j, v); }
        }
        let au_lit = if lit > 0.0 { lit.max(dormi) } else { dormi + eveil };
        pose("sleep_in_bed", j, au_lit);
        if lit > 0.0 || eveil > 0.0 { pose("sleep_efficiency", j, (dormi / au_lit * 100.0).min(100.0)); }
        lu.jeu.nuits.insert(j, Nuit { phases: l });
    }
    Ok(lu)
}

/// Points d'un tracé GPX (avec le pouls de l'extension Garmin).
pub fn lit_gpx(data: &[u8]) -> Result<Vec<Point>> {
    let mut r = quick_xml::Reader::from_reader(data);
    let mut pts: Vec<Point> = vec![];
    let mut cur: Option<Point> = None;
    let mut balise = String::new();
    loop {
        match r.read_event().context("tracé illisible")? {
            Event::Eof => break,
            Event::Start(e) => {
                balise = String::from_utf8_lossy(e.local_name().as_ref()).into_owned();
                if balise == "trkpt" {
                    let a = attributs(&e);
                    let f = |k: &str| a.get(k).and_then(|v| v.parse::<f64>().ok());
                    cur = match (f("lat"), f("lon")) {
                        (Some(la), Some(lo)) if la.abs() <= 90.0 && lo.abs() <= 180.0 => Some(Point { lat: la, lon: lo, ..Default::default() }),
                        _ => None,
                    };
                }
            }
            Event::Text(t) => if let Some(p) = cur.as_mut() {
                let t = String::from_utf8_lossy(&t).trim().to_string();
                match balise.as_str() {
                    "ele" => p.alt = t.parse().ok(),
                    "hr" => p.fc = t.parse().ok(),
                    "time" => p.t = DateTime::parse_from_rfc3339(&t).ok().map(|d| d.timestamp_millis()),
                    _ => {}
                }
            },
            Event::End(e) => {
                balise.clear();
                if e.local_name().as_ref() == b"trkpt" && let Some(p) = cur.take() { pts.push(p); }
            }
            _ => {}
        }
    }
    Ok(pts)
}

/// Fichiers d'une archive (taille totale bornée : un envoi piégé ne peut pas remplir la mémoire).
pub fn archive(zip: &[u8], max: u64) -> Result<HashMap<String, Vec<u8>>> {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(zip)).context("archive illisible")?;
    let mut out = HashMap::new();
    let mut reste = max;
    for i in 0..z.len() {
        let e = z.by_index(i)?;
        if e.is_dir() { continue; }
        let nom = e.name()?.trim_start_matches('/').to_string();
        let mut v = vec![];
        e.take(reste + 1).read_to_end(&mut v)?;
        if v.len() as u64 > reste { bail!("envoi trop volumineux"); }
        reste -= v.len() as u64;
        out.insert(nom, v);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const XML: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<HealthData locale="fr_FR">
<Goals move="520" exercise="30" stand="12"/>
<DayStat type="HKQuantityTypeIdentifierStepCount" date="2026-12-20" unit="count" sourceName="Santé" sum="8000"/>
<DayStat type="HKQuantityTypeIdentifierActiveEnergyBurned" date="2026-12-20" unit="kcal" sourceName="Santé" sum="400"/>
<DayStat type="HKQuantityTypeIdentifierBasalEnergyBurned" date="2026-12-20" unit="kcal" sourceName="Santé" sum="1600"/>
<DayStat type="HKQuantityTypeIdentifierHeartRate" date="2026-12-20" unit="count/min" sourceName="Santé" avg="68" min="48" max="151"/>
<DayStat type="HKQuantityTypeIdentifierOxygenSaturation" date="2026-12-20" unit="%" sourceName="Santé" avg="0.97"/>
<HourStat type="HKQuantityTypeIdentifierStepCount" date="2026-12-20" hour="9" unit="count" sum="1200"/>
<Record type="HKQuantityTypeIdentifierBodyMass" sourceName="Balance &amp; co" unit="kg" startDate="2026-12-20 08:00:00 +0100" endDate="2026-12-20 08:00:00 +0100" value="72.4"/>
<Record type="HKCategoryTypeIdentifierSleepAnalysis" sourceName="Watch" unit="" startDate="2026-12-19 23:00:00 +0100" endDate="2026-12-19 23:50:00 +0100" value="HKCategoryValueSleepAnalysisAsleepCore"/>
<Record type="HKCategoryTypeIdentifierSleepAnalysis" sourceName="Watch" unit="" startDate="2026-12-19 23:50:00 +0100" endDate="2026-12-20 01:00:00 +0100" value="HKCategoryValueSleepAnalysisAsleepDeep"/>
<Record type="HKCategoryTypeIdentifierSleepAnalysis" sourceName="Watch" unit="" startDate="2026-12-20 01:00:00 +0100" endDate="2026-12-20 01:10:00 +0100" value="HKCategoryValueSleepAnalysisAwake"/>
<Record type="HKCategoryTypeIdentifierSleepAnalysis" sourceName="Tel" unit="" startDate="2026-12-19 23:00:00 +0100" endDate="2026-12-20 00:00:00 +0100" value="HKCategoryValueSleepAnalysisAsleepUnspecified"/>
<Workout workoutActivityType="HKWorkoutActivityTypeRunning" duration="30" durationUnit="min" sourceName="Watch" startDate="2026-12-20 10:00:00 +0100" endDate="2026-12-20 10:30:00 +0100">
 <MetadataEntry key="HKElevationAscended" value="4523 cm"/>
 <WorkoutStatistics type="HKQuantityTypeIdentifierDistanceWalkingRunning" unit="m" sum="5100"/>
 <WorkoutStatistics type="HKQuantityTypeIdentifierHeartRate" unit="count/min" average="148" maximum="171"/>
 <WorkoutStatistics type="HKQuantityTypeIdentifierRunningPower" unit="W" average="245" maximum="410"/>
 <WorkoutRoute><FileReference path="/workout-routes/route_1.gpx"/></WorkoutRoute>
</Workout>
</HealthData>"#;

    #[test]
    fn lit_un_envoi() {
        let lu = lit_xml(XML.as_bytes()).unwrap();
        let j: NaiveDate = "2026-12-20".parse().unwrap();
        let v = |c: &str| lu.jeu.jours[c][&j];
        assert_eq!(v("steps"), 8000.0);
        assert_eq!(v("total_kcal"), 2000.0);
        assert_eq!(v("hr_max"), 151.0);
        assert!((v("spo2") - 97.0).abs() < 1e-9);
        assert_eq!(v("weight"), 72.4);
        assert_eq!(lu.jeu.heures["steps"][&j][9], Some(1200.0));
        assert_eq!(lu.objectifs.unwrap().bouger, 520.0);
        let s = lu.jeu.seances.values().next().unwrap();
        assert_eq!((s.sport.as_str(), s.distance, s.fc_max), ("running", Some(5100.0), Some(171.0)));
        assert!((s.denivele.unwrap() - 45.23).abs() < 1e-9);
        assert_eq!(s.extras["max_power"], 410.0);
        assert_eq!(lu.traces[&s.id], "workout-routes/route_1.gpx");
    }

    /// Une nuit commencée avant minuit est entière au jour du réveil, avec les phases de l'appareil le plus complet.
    #[test]
    fn nuit_entiere_au_reveil() {
        // Dépend du fuseau : seulement là où l'heure de Paris est celle de la machine
        let lu = lit_xml(XML.as_bytes()).unwrap();
        assert_eq!(lu.jeu.nuits.len(), 1);
        let (j, n) = lu.jeu.nuits.iter().next().unwrap();
        assert_eq!(n.phases.len(), 3);
        assert_eq!(lu.jeu.jours["sleep_total"][j], 120.0);
        assert_eq!(lu.jeu.jours["sleep_deep"][j], 70.0);
        assert!((lu.jeu.jours["sleep_efficiency"][j] - 120.0 / 130.0 * 100.0).abs() < 1e-9);
    }

    #[test]
    fn refuse_le_reste() {
        assert!(lit_xml(b"bonjour").is_err());
        assert!(lit_xml(b"<html></html>").is_err());
        assert!(archive(b"pas un zip", 10).is_err());
        // Entités personnalisées (« milliard de rires ») : jamais développées
        let _ = lit_xml(br#"<!DOCTYPE x [<!ENTITY a "aaaa">]><HealthData><Record type="&a;"/></HealthData>"#).unwrap();
    }

    #[test]
    fn lit_un_gpx() {
        let g = br#"<gpx><trk><trkseg><trkpt lat="45.1" lon="6.2"><ele>450.5</ele><time>2026-12-20T09:00:00Z</time><extensions><gpxtpx:TrackPointExtension><gpxtpx:hr>140</gpxtpx:hr></gpxtpx:TrackPointExtension></extensions></trkpt><trkpt lat="200" lon="6.2"></trkpt></trkseg></trk></gpx>"#;
        let p = lit_gpx(g).unwrap();
        assert_eq!(p.len(), 1);
        assert_eq!((p[0].alt, p[0].fc), (Some(450.5), Some(140.0)));
        assert!(p[0].t.is_some());
    }
}

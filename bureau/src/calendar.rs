//! Calendrimoi sur l'ordinateur.
//!
//! - **Lecture** : la dernière sauvegarde reçue du téléphone (`Calendrimoi-AAAA-MM-JJ.sauvegarde`), chiffrée par le
//!   mot de passe de sauvegarde (« CALMOI01 » | itérations | sel 16 | IV 12 | AES-256-GCM(gzip(JSON)), AAD = « CALMOI01 »).
//! - **Écriture** : ce qui est ajouté, modifié ou supprimé ici est gardé dans `calendrier-modifs.json` (dossier de
//!   configuration) et proposé au téléphone (`GET /v1/calendrier/modifs`), chiffré avec le même mot de passe.
//!   Le téléphone le passe à Calendrimoi, qui l'applique ; la sauvegarde suivante dit jusqu'où il en est
//!   (`"ordinateurs": {"<id>": n}`) et les modifications prises sont alors oubliées ici.
//! - Les répétitions (RRULE) et les jours fériés sont calculés comme dans Calendrimoi (`Rrule.kt`, `Holidays.kt`).

use aes_gcm::aead::{Aead, KeyInit, Payload};
use chrono::{Datelike, Duration, Local, Months, NaiveDate, NaiveDateTime, NaiveTime, Weekday};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

const MAGIC: &[u8] = b"CALMOI01";
const ITERATIONS: u32 = 210_000;
const KEYRING: (&str, &str) = ("Entrepot MacDroid", "calendrimoi");

#[derive(Debug)]
pub enum Error {
    NotCalendrimoi,
    WrongPassword,
    Damaged(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::NotCalendrimoi => write!(f, "ce fichier n'est pas une sauvegarde Calendrimoi"),
            Error::WrongPassword => write!(f, "mot de passe incorrect"),
            Error::Damaged(e) => write!(f, "sauvegarde illisible : {e}"),
        }
    }
}

// ---------- Chiffrement (identique à BackupCrypto.kt) ----------

fn key(password: &str, salt: &[u8], iterations: u32) -> [u8; 32] {
    let mut k = [0u8; 32];
    pbkdf2::pbkdf2_hmac::<sha2::Sha256>(password.as_bytes(), salt, iterations, &mut k);
    k
}

pub fn decrypt(data: &[u8], password: &str) -> Result<Vec<u8>, Error> {
    if data.len() < MAGIC.len() + 4 + 16 + 12 + 16 || !data.starts_with(MAGIC) {
        return Err(Error::NotCalendrimoi);
    }
    let it = u32::from_be_bytes(data[8..12].try_into().unwrap());
    if !(1_000..=10_000_000).contains(&it) {
        return Err(Error::Damaged("format inconnu".into()));
    }
    let (salt, iv, ct) = (&data[12..28], &data[28..40], &data[40..]);
    let cipher = aes_gcm::Aes256Gcm::new_from_slice(&key(password, salt, it)).map_err(|e| Error::Damaged(e.to_string()))?;
    let packed = cipher
        .decrypt(&aes_gcm::Nonce::<aes_gcm::aead::consts::U12>::try_from(iv).unwrap(), Payload { msg: ct, aad: MAGIC })
        .map_err(|_| Error::WrongPassword)?;
    let mut out = Vec::new();
    flate2::read::GzDecoder::new(&packed[..]).read_to_end(&mut out).map_err(|e| Error::Damaged(e.to_string()))?;
    Ok(out)
}

pub fn encrypt(plain: &[u8], password: &str) -> Vec<u8> {
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    gz.write_all(plain).unwrap();
    let packed = gz.finish().unwrap();
    let (mut salt, mut iv) = ([0u8; 16], [0u8; 12]);
    rand::fill(&mut salt);
    rand::fill(&mut iv);
    let cipher = aes_gcm::Aes256Gcm::new_from_slice(&key(password, &salt, ITERATIONS)).unwrap();
    let ct = cipher
        .encrypt(&aes_gcm::Nonce::<aes_gcm::aead::consts::U12>::try_from(&iv[..]).unwrap(), Payload { msg: &packed, aad: MAGIC })
        .unwrap();
    let mut out = MAGIC.to_vec();
    out.extend_from_slice(&ITERATIONS.to_be_bytes());
    out.extend_from_slice(&salt);
    out.extend_from_slice(&iv);
    out.extend(ct);
    out
}

// ---------- Mot de passe ----------

pub fn keyring_entry() -> Option<keyring::Entry> {
    keyring::Entry::new(KEYRING.0, KEYRING.1).ok()
}

/// Mot de passe lu une fois dans le trousseau, puis gardé en mémoire : sinon le trousseau est relu sans arrêt
/// (et peut redemander l'autorisation).
static PASSWORD: Mutex<Option<Option<String>>> = Mutex::new(None);

/// Mot de passe de sauvegarde Calendrimoi retenu (trousseau, ou variable d'essai en développement).
pub fn saved_password() -> Option<String> {
    if cfg!(debug_assertions)
        && let Ok(p) = std::env::var("ENTREPOT_CALENDRIER_MDP") {
            return Some(p);
        }
    PASSWORD.lock().unwrap().get_or_insert_with(|| keyring_entry().and_then(|e| e.get_password().ok())).clone()
}

/// Retient le mot de passe dans le trousseau. Faux si le trousseau refuse.
pub fn remember_password(pw: &str) -> bool {
    let ok = keyring_entry().is_some_and(|e| e.set_password(pw).is_ok());
    if ok {
        *PASSWORD.lock().unwrap() = Some(Some(pw.to_string()));
    }
    ok
}

// ---------- Données ----------

#[derive(Clone, Debug, PartialEq)]
pub struct Cal {
    pub id: i64,
    pub name: String,
    pub color: u32,
    /// LOCAL, DEVICE (relié : Google…), SUBSCRIPTION (abonnement, lecture seule)
    pub kind: String,
    pub read_only: bool,
    pub visible: bool,
}

impl Cal {
    pub fn can_edit(&self) -> bool {
        !self.read_only && self.kind != "SUBSCRIPTION"
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Event {
    pub calendar: i64,
    pub uid: String,
    pub title: String,
    #[serde(default)]
    pub location: String,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub all_day: bool,
    pub start: NaiveDateTime,
    pub end: NaiveDateTime,
    #[serde(default)]
    pub rrule: String,
    #[serde(default)]
    pub exdates: Vec<NaiveDate>,
    #[serde(default)]
    pub reminders: Vec<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<i64>,
    /// Toujours écrits, même vides : sinon le téléphone garderait un départ effacé ici
    #[serde(default)]
    pub departure: String,
    #[serde(default)]
    pub travel_mode: String,
    #[serde(default)]
    pub updated: i64,
}

impl Event {
    pub fn new_uid() -> String {
        let mut b = [0u8; 16];
        rand::fill(&mut b);
        format!("{}@calendrimoi", hex::encode(b))
    }

    /// Nombre de jours couverts après le premier (0 pour un rendez-vous dans la journée).
    fn span_days(&self) -> i64 {
        let last = if self.all_day { self.end - Duration::days(1) } else { self.end - Duration::nanoseconds(1) };
        (last.date() - self.start.date()).num_days().max(0)
    }

    /// Débuts des occurrences qui touchent la période (jours inclus).
    pub fn occurrence_starts(&self, from: NaiveDate, to: NaiveDate) -> Vec<NaiveDateTime> {
        let span = self.span_days();
        match Rrule::parse(&self.rrule) {
            None => {
                let first = self.start.date();
                if first <= to && first + Duration::days(span) >= from { vec![self.start] } else { vec![] }
            }
            Some(r) => r
                .dates(self.start.date(), from - Duration::days(span), to)
                .into_iter()
                .filter(|d| !self.exdates.contains(d))
                .map(|d| d.and_time(self.start.time()))
                .collect(),
        }
    }
}

/// Ce que contient la sauvegarde du téléphone.
#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    pub calendars: Vec<Cal>,
    pub events: Vec<Event>,
    /// Quand le téléphone l'a écrite.
    pub created: Option<NaiveDateTime>,
    /// Modifications de chaque ordinateur déjà appliquées par le téléphone.
    pub applied: HashMap<String, u64>,
    pub default_calendar: i64,
    pub default_duration: i64,
    pub default_reminders: Vec<i32>,
    pub default_reminder_all_day: Option<i32>,
    pub show_holidays: bool,
    /// Départ habituel et façon de se déplacer (« car », « bike », « foot »), choisis dans Calendrimoi.
    pub home: String,
    pub travel_mode: String,
    /// Alerte « Il est l'heure de partir », et une autre 15 min avant.
    pub leave_alert: bool,
    pub leave_early: bool,
    pub snooze_min: i64,
    /// Rappels aussi pour les agendas reliés (Google…).
    pub remind_linked: bool,
}

fn ms_to_local(ms: i64) -> Option<NaiveDateTime> {
    chrono::DateTime::from_timestamp_millis(ms).map(|d| d.with_timezone(&Local).naive_local())
}

pub fn parse(json_text: &[u8]) -> Result<Snapshot, Error> {
    let o: Value = serde_json::from_slice(json_text).map_err(|e| Error::Damaged(e.to_string()))?;
    let data = &o["data"];
    let calendars = data["calendars"]
        .as_array()
        .ok_or_else(|| Error::Damaged("pas de calendriers".into()))?
        .iter()
        .map(|c| Cal {
            id: c["id"].as_i64().unwrap_or_default(),
            name: c["name"].as_str().unwrap_or_default().to_string(),
            color: c["color"].as_i64().unwrap_or(0xFF4A55D6) as u32,
            kind: c["kind"].as_str().unwrap_or("LOCAL").to_string(),
            read_only: c["readOnly"].as_bool().unwrap_or(false),
            visible: c["visible"].as_bool().unwrap_or(true),
        })
        .collect();
    let events = data["events"]
        .as_array()
        .map(|l| {
            l.iter()
                .filter_map(|e| {
                    Some(Event {
                        calendar: e["calendar"].as_i64()?,
                        uid: e["uid"].as_str()?.to_string(),
                        title: e["title"].as_str().unwrap_or_default().to_string(),
                        location: e["location"].as_str().unwrap_or_default().to_string(),
                        notes: e["notes"].as_str().unwrap_or_default().to_string(),
                        all_day: e["allDay"].as_bool().unwrap_or(false),
                        start: datetime(e["start"].as_str()?)?,
                        end: datetime(e["end"].as_str()?)?,
                        rrule: e["rrule"].as_str().unwrap_or_default().to_string(),
                        exdates: e["exdates"].as_array().map(|a| a.iter().filter_map(|d| d.as_str()?.parse().ok()).collect()).unwrap_or_default(),
                        reminders: e["reminders"].as_array().map(|a| a.iter().filter_map(|r| r.as_i64().map(|v| v as i32)).collect()).unwrap_or_default(),
                        color: e["color"].as_i64(),
                        departure: e["departure"].as_str().unwrap_or_default().to_string(),
                        travel_mode: e["travelMode"].as_str().unwrap_or_default().to_string(),
                        updated: e["updated"].as_i64().unwrap_or_default(),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let prefs = &o["prefs"];
    let int = |k: &str| prefs[k].as_i64();
    let default_reminders = match prefs["default_reminders"].as_str() {
        Some(s) => s.split(',').filter_map(|v| v.trim().parse().ok()).collect(),
        None => int("default_reminder").filter(|v| *v >= 0).map(|v| vec![v as i32]).unwrap_or_else(|| vec![30]),
    };
    Ok(Snapshot {
        calendars,
        events,
        created: o["created"].as_i64().and_then(ms_to_local),
        applied: o["ordinateurs"].as_object().map(|m| m.iter().filter_map(|(k, v)| Some((k.clone(), v.as_u64()?))).collect()).unwrap_or_default(),
        default_calendar: o["defaultCalendar"].as_i64().unwrap_or(0),
        default_duration: int("default_duration").unwrap_or(60),
        default_reminders,
        default_reminder_all_day: Some(int("default_reminder_all_day").unwrap_or(-540) as i32).filter(|v| *v > -100_000),
        show_holidays: prefs["holidays"].as_bool().unwrap_or(true),
        home: prefs["home_address"].as_str().unwrap_or_default().trim().to_string(),
        travel_mode: prefs["travel_mode"].as_str().unwrap_or_default().to_string(),
        leave_alert: prefs["leave_alert"].as_bool().unwrap_or(true),
        leave_early: prefs["leave_early"].as_bool().unwrap_or(false),
        remind_linked: prefs["remind_linked"].as_bool().unwrap_or(true),
        snooze_min: int("snooze_min").unwrap_or(10).clamp(1, 24 * 60),
    })
}

/// « 2026-12-15T09:30 » (Kotlin omet les secondes nulles) ou « 2026-12-15T09:30:00 ».
pub fn datetime(s: &str) -> Option<NaiveDateTime> {
    NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S%.f").or_else(|_| NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M")).ok()
}

/// Lit une sauvegarde chiffrée.
pub fn read(bytes: &[u8], password: &str) -> Result<Snapshot, Error> {
    parse(&decrypt(bytes, password)?)
}

/// Une sauvegarde lue : son fichier, sa date, son contenu.
pub type Opened = (PathBuf, Option<std::time::SystemTime>, std::sync::Arc<Snapshot>);

/// Dernière sauvegarde lue, partagée entre la fenêtre et les rappels (déchiffrée une seule fois).
static CURRENT: Mutex<Option<Opened>> = Mutex::new(None);

pub fn current() -> Option<Opened> {
    CURRENT.lock().unwrap().clone()
}

/// Lit la sauvegarde `path`, sauf si c'est déjà celle qu'on a.
pub fn open(path: &Path, password: &str) -> Result<Opened, Error> {
    let stamp = std::fs::metadata(path).and_then(|m| m.modified()).ok();
    if let Some(o) = current()
        && o.0 == path && o.1 == stamp {
            return Ok(o);
        }
    let snap = read(&std::fs::read(path).map_err(|e| Error::Damaged(e.to_string()))?, password)?;
    let o: Opened = (path.to_path_buf(), stamp, std::sync::Arc::new(snap));
    *CURRENT.lock().unwrap() = Some(o.clone());
    Ok(o)
}

// ---------- Répétitions (comme Rrule.kt) ----------

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Freq {
    Daily,
    Weekly,
    Monthly,
    Yearly,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Rrule {
    pub freq: Freq,
    pub interval: u32,
    pub count: Option<u32>,
    pub until: Option<NaiveDate>,
    /// (n, jour) : n = 0 tous, 2 = le 2ᵉ, -1 = le dernier
    pub by_day: Vec<(i32, Weekday)>,
    pub by_month_day: Vec<i32>,
    pub by_month: Vec<u32>,
}

const CODES: [&str; 7] = ["MO", "TU", "WE", "TH", "FR", "SA", "SU"];

fn monday_of(d: NaiveDate) -> NaiveDate {
    d - Duration::days(d.weekday().num_days_from_monday() as i64)
}

fn month_start(y: i32, m: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, 1).unwrap()
}

fn month_len(y: i32, m: u32) -> u32 {
    (month_start(y, m) + Months::new(1)).pred_opt().unwrap().day()
}

fn add_months(y: i32, m: u32, n: i64) -> (i32, u32) {
    let t = y as i64 * 12 + (m as i64 - 1) + n;
    ((t.div_euclid(12)) as i32, (t.rem_euclid(12) + 1) as u32)
}

impl Rrule {
    pub fn parse(s: &str) -> Option<Rrule> {
        if s.trim().is_empty() {
            return None;
        }
        let parts: HashMap<String, String> = s
            .trim_start_matches("RRULE:")
            .split(';')
            .filter_map(|p| p.split_once('=').map(|(k, v)| (k.trim().to_uppercase(), v.trim().to_string())))
            .collect();
        let freq = match parts.get("FREQ")?.to_uppercase().as_str() {
            "DAILY" => Freq::Daily,
            "WEEKLY" => Freq::Weekly,
            "MONTHLY" => Freq::Monthly,
            "YEARLY" => Freq::Yearly,
            _ => return None,
        };
        let mut by_day: Vec<(i32, Weekday)> = parts
            .get("BYDAY")
            .map(|v| {
                v.split(',')
                    .filter_map(|t| {
                        let t = t.trim().to_uppercase();
                        let code = t.get(t.len().checked_sub(2)?..)?;
                        let i = CODES.iter().position(|c| *c == code)?;
                        let n = t[..t.len() - 2].parse::<i32>().unwrap_or(0);
                        Some((n, Weekday::try_from(i as u8).ok()?))
                    })
                    .collect()
            })
            .unwrap_or_default();
        if let Some(pos) = parts.get("BYSETPOS").and_then(|v| v.parse::<i32>().ok())
            && by_day.len() == 1
            && by_day[0].0 == 0
        {
            by_day[0].0 = pos;
        }
        let ints = |k: &str| -> Vec<i32> { parts.get(k).map(|v| v.split(',').filter_map(|x| x.trim().parse().ok()).collect()).unwrap_or_default() };
        Some(Rrule {
            freq,
            interval: parts.get("INTERVAL").and_then(|v| v.parse().ok()).unwrap_or(1).max(1),
            count: parts.get("COUNT").and_then(|v| v.parse().ok()),
            until: parts.get("UNTIL").and_then(|u| NaiveDate::parse_from_str(u.get(..8)?, "%Y%m%d").ok()),
            by_day,
            by_month_day: ints("BYMONTHDAY"),
            by_month: ints("BYMONTH").into_iter().map(|m| m as u32).collect(),
        })
    }

    pub fn format(&self) -> String {
        let join = |l: Vec<String>| l.join(",");
        let mut s = format!("FREQ={}", match self.freq { Freq::Daily => "DAILY", Freq::Weekly => "WEEKLY", Freq::Monthly => "MONTHLY", Freq::Yearly => "YEARLY" });
        if self.interval > 1 { s += &format!(";INTERVAL={}", self.interval); }
        if !self.by_day.is_empty() {
            s += &format!(";BYDAY={}", join(self.by_day.iter().map(|(n, d)| format!("{}{}", if *n != 0 { n.to_string() } else { String::new() }, CODES[d.num_days_from_monday() as usize])).collect()));
        }
        if !self.by_month_day.is_empty() { s += &format!(";BYMONTHDAY={}", join(self.by_month_day.iter().map(i32::to_string).collect())); }
        if !self.by_month.is_empty() { s += &format!(";BYMONTH={}", join(self.by_month.iter().map(u32::to_string).collect())); }
        if let Some(c) = self.count { s += &format!(";COUNT={c}"); }
        if let Some(u) = self.until { s += &format!(";UNTIL={}T235959Z", u.format("%Y%m%d")); }
        s
    }

    fn periods_between(&self, a: NaiveDate, b: NaiveDate) -> i64 {
        match self.freq {
            Freq::Daily => (b - a).num_days(),
            Freq::Weekly => (b - monday_of(a)).num_days() / 7,
            Freq::Monthly => (b.year() as i64 * 12 + b.month() as i64) - (a.year() as i64 * 12 + a.month() as i64),
            Freq::Yearly => (b.year() - a.year()) as i64,
        }
    }

    fn period_start(&self, start: NaiveDate, period: i64) -> NaiveDate {
        let n = period * self.interval as i64;
        match self.freq {
            Freq::Daily => start + Duration::days(n),
            Freq::Weekly => monday_of(start) + Duration::weeks(n),
            Freq::Monthly => {
                let (y, m) = add_months(start.year(), start.month(), n);
                month_start(y, m)
            }
            Freq::Yearly => month_start(start.year() + n as i32, 1),
        }
    }

    fn day_of(y: i32, m: u32, d: i32) -> Option<NaiveDate> {
        let len = month_len(y, m) as i32;
        match d {
            d if d > 0 && d <= len => NaiveDate::from_ymd_opt(y, m, d as u32),
            d if d < 0 && -d <= len => NaiveDate::from_ymd_opt(y, m, (len + d + 1) as u32),
            _ => None,
        }
    }

    fn nth(y: i32, m: u32, n: i32, wd: Weekday) -> Vec<NaiveDate> {
        let mut d = month_start(y, m);
        while d.weekday() != wd {
            d = d.succ_opt().unwrap();
        }
        let mut all = vec![];
        while d.month() == m {
            all.push(d);
            d += Duration::weeks(1);
        }
        match n {
            0 => all,
            n if n > 0 => all.get(n as usize - 1).copied().into_iter().collect(),
            n => all.len().checked_sub((-n) as usize).and_then(|i| all.get(i)).copied().into_iter().collect(),
        }
    }

    fn in_month(&self, y: i32, m: u32, start: NaiveDate) -> Vec<NaiveDate> {
        let mut l: Vec<NaiveDate> = if !self.by_day.is_empty() {
            let mut l: Vec<NaiveDate> = self.by_day.iter().flat_map(|(n, wd)| Self::nth(y, m, *n, *wd)).collect();
            if !self.by_month_day.is_empty() {
                l.retain(|d| self.by_month_day.iter().any(|x| Self::day_of(y, m, *x) == Some(*d)));
            }
            l
        } else if !self.by_month_day.is_empty() {
            self.by_month_day.iter().filter_map(|x| Self::day_of(y, m, *x)).collect()
        } else {
            Self::day_of(y, m, start.day() as i32).into_iter().collect()
        };
        l.sort();
        l.dedup();
        l
    }

    fn candidates(&self, start: NaiveDate, period: i64) -> Vec<NaiveDate> {
        let n = period * self.interval as i64;
        match self.freq {
            Freq::Daily => {
                let d = start + Duration::days(n);
                let ok = (self.by_month.is_empty() || self.by_month.contains(&d.month())) && (self.by_day.is_empty() || self.by_day.iter().any(|(_, w)| *w == d.weekday()));
                if ok { vec![d] } else { vec![] }
            }
            Freq::Weekly => {
                let monday = monday_of(start) + Duration::weeks(n);
                let mut days: Vec<Weekday> = if self.by_day.is_empty() { vec![start.weekday()] } else { self.by_day.iter().map(|(_, w)| *w).collect() };
                days.sort_by_key(|w| w.num_days_from_monday());
                days.dedup();
                days.into_iter().map(|w| monday + Duration::days(w.num_days_from_monday() as i64)).collect()
            }
            Freq::Monthly => {
                let (y, m) = add_months(start.year(), start.month(), n);
                self.in_month(y, m, start)
            }
            Freq::Yearly => {
                let y = start.year() + n as i32;
                let mut months = if self.by_month.is_empty() { vec![start.month()] } else { self.by_month.clone() };
                months.sort();
                months
                    .into_iter()
                    .flat_map(|m| {
                        if self.by_day.is_empty() && self.by_month_day.is_empty() {
                            Self::day_of(y, m, start.day() as i32).into_iter().collect()
                        } else {
                            self.in_month(y, m, start)
                        }
                    })
                    .collect()
            }
        }
    }

    /// Dates de la série commencée le `start`, de `from` à `to` inclus (COUNT compte depuis le début).
    pub fn dates(&self, start: NaiveDate, from: NaiveDate, to: NaiveDate) -> Vec<NaiveDate> {
        let mut out = vec![];
        let mut produced = 0u32;
        let mut period = if self.count.is_none() && from > start { (self.periods_between(start, from) / self.interval as i64 - 1).max(0) } else { 0 };
        for _ in 0..100_000 {
            for d in self.candidates(start, period) {
                if d < start {
                    continue;
                }
                if self.until.is_some_and(|u| d > u) || self.count.is_some_and(|c| produced >= c) {
                    return out;
                }
                if d > to {
                    return out;
                }
                produced += 1;
                if d >= from {
                    out.push(d);
                }
            }
            period += 1;
            if self.period_start(start, period) > to {
                return out;
            }
        }
        out
    }

    /// « Toutes les semaines », « Tous les mois »… (court, pour la fenêtre).
    pub fn describe(&self) -> String {
        let base = match (self.freq, self.interval) {
            (Freq::Daily, 1) => "Tous les jours".to_string(),
            (Freq::Daily, n) => format!("Tous les {n} jours"),
            (Freq::Weekly, 1) if self.by_day.len() == 5 => "Du lundi au vendredi".to_string(),
            (Freq::Weekly, 1) if self.by_day.len() > 1 => {
                let names = ["lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi", "dimanche"];
                format!("Chaque semaine : {}", self.by_day.iter().map(|(_, d)| names[d.num_days_from_monday() as usize]).collect::<Vec<_>>().join(", "))
            }
            (Freq::Weekly, 1) => "Toutes les semaines".to_string(),
            (Freq::Weekly, 2) => "Une semaine sur deux".to_string(),
            (Freq::Weekly, n) => format!("Toutes les {n} semaines"),
            (Freq::Monthly, 1) => "Tous les mois".to_string(),
            (Freq::Monthly, n) => format!("Tous les {n} mois"),
            (Freq::Yearly, 1) => "Tous les ans".to_string(),
            (Freq::Yearly, n) => format!("Tous les {n} ans"),
        };
        match (self.until, self.count) {
            (Some(u), _) => format!("{base}, jusqu'au {}", u.format("%d/%m/%Y")),
            (None, Some(c)) => format!("{base}, {c} fois"),
            _ => base,
        }
    }
}

// ---------- Jours fériés (comme Holidays.kt) ----------

pub fn easter(year: i32) -> NaiveDate {
    let (a, b, c) = (year % 19, year / 100, year % 100);
    let (d, e, f) = (b / 4, b % 4, (b + 8) / 25);
    let g = (b - f + 1) / 3;
    let h = (19 * a + b - d - g + 15) % 30;
    let (i, k) = (c / 4, c % 4);
    let l = (32 + 2 * e + 2 * i - h - k) % 7;
    let m = (a + 11 * h + 22 * l) / 451;
    let month = (h + l - 7 * m + 114) / 31;
    let day = (h + l - 7 * m + 114) % 31 + 1;
    NaiveDate::from_ymd_opt(year, month as u32, day as u32).unwrap()
}

pub fn holidays(year: i32) -> Vec<(NaiveDate, &'static str)> {
    let e = easter(year);
    let d = |m, j| NaiveDate::from_ymd_opt(year, m, j).unwrap();
    let mut l = vec![
        (d(1, 1), "Jour de l'an"),
        (e + Duration::days(1), "Lundi de Pâques"),
        (d(5, 1), "Fête du Travail"),
        (d(5, 8), "Victoire 1945"),
        (e + Duration::days(39), "Ascension"),
        (e + Duration::days(50), "Lundi de Pentecôte"),
        (d(7, 14), "Fête nationale"),
        (d(8, 15), "Assomption"),
        (d(11, 1), "Toussaint"),
        (d(11, 11), "Armistice 1918"),
        (d(12, 25), "Noël"),
    ];
    l.sort();
    l
}

// ---------- Occurrences ----------

/// Une date précise d'un évènement (ou un jour férié : `cal` = None).
#[derive(Clone, Debug)]
pub struct Occ {
    pub event: Event,
    pub cal: Option<Cal>,
    pub start: NaiveDateTime,
    pub end: NaiveDateTime,
}

impl Occ {
    pub fn is_holiday(&self) -> bool {
        self.cal.is_none()
    }
    /// Couleur (0xAARRGGBB).
    pub fn color(&self) -> u32 {
        self.event.color.map(|c| c as u32).or(self.cal.as_ref().map(|c| c.color)).unwrap_or(0xFF8A8F98)
    }
    /// Jours couverts (le dernier inclus).
    pub fn days(&self) -> (NaiveDate, NaiveDate) {
        let last = if self.event.all_day { self.end - Duration::days(1) } else { self.end - Duration::nanoseconds(1) };
        (self.start.date(), last.date().max(self.start.date()))
    }
}

/// Évènements visibles de `from` à `to` (jours inclus), triés ; jours fériés si demandé.
pub fn occurrences(snap: &Snapshot, events: &[Event], from: NaiveDate, to: NaiveDate) -> Vec<Occ> {
    let cals: HashMap<i64, &Cal> = snap.calendars.iter().map(|c| (c.id, c)).collect();
    let mut out = vec![];
    for e in events {
        let Some(cal) = cals.get(&e.calendar) else { continue };
        if !cal.visible {
            continue;
        }
        let dur = (e.end - e.start).max(Duration::zero());
        for s in e.occurrence_starts(from, to) {
            out.push(Occ { event: e.clone(), cal: Some((*cal).clone()), start: s, end: s + dur });
        }
    }
    if snap.show_holidays {
        for y in from.year()..=to.year() {
            for (d, name) in holidays(y) {
                if d >= from && d <= to {
                    let s = d.and_time(NaiveTime::MIN);
                    let ev = Event {
                        calendar: -1, uid: format!("ferie-{d}"), title: name.to_string(), location: String::new(), notes: String::new(),
                        all_day: true, start: s, end: s + Duration::days(1), rrule: String::new(), exdates: vec![], reminders: vec![],
                        color: None, departure: String::new(), travel_mode: String::new(), updated: 0,
                    };
                    out.push(Occ { event: ev, cal: None, start: s, end: s + Duration::days(1) });
                }
            }
        }
    }
    out.sort_by_key(|o| (o.start.date(), !o.event.all_day, o.start, o.event.title.to_lowercase()));
    out
}

/// Occurrences rangées par jour (un évènement sur plusieurs jours apparaît chaque jour).
pub fn by_day(occs: &[Occ], from: NaiveDate, to: NaiveDate) -> BTreeMap<NaiveDate, Vec<Occ>> {
    let mut m: BTreeMap<NaiveDate, Vec<Occ>> = BTreeMap::new();
    for o in occs {
        let (a, b) = o.days();
        let mut d = a.max(from);
        while d <= b.min(to) {
            m.entry(d).or_default().push(o.clone());
            d = d.succ_opt().unwrap();
        }
    }
    m
}

// ---------- Modifications faites sur l'ordinateur ----------

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Op {
    pub id: u64,
    /// « save » (ajout ou modification) ou « delete »
    pub op: String,
    pub uid: String,
    /// Heure de la modification (ms) : le téléphone ne l'applique pas si l'évènement y a changé depuis.
    pub updated: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub event: Option<Event>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Pending {
    /// Identifiant de cet ordinateur pour Calendrimoi (stable).
    pub pc: String,
    pub next: u64,
    pub ops: Vec<Op>,
}

static PENDING_FILE: OnceLock<PathBuf> = OnceLock::new();
static PENDING: Mutex<Option<Pending>> = Mutex::new(None);

/// À appeler au démarrage : dossier de configuration (là où est `entrepot.json`).
pub fn init(config_dir: &Path) {
    let _ = PENDING_FILE.set(config_dir.join("calendrier-modifs.json"));
}

fn load_pending() -> Pending {
    let mut p: Pending = PENDING_FILE.get().and_then(|f| std::fs::read(f).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    if p.pc.is_empty() {
        let mut b = [0u8; 8];
        rand::fill(&mut b);
        p.pc = hex::encode(b);
        p.next = 1;
    }
    p
}

fn save_pending(p: &Pending) {
    if let Some(f) = PENDING_FILE.get() {
        if let Some(dir) = f.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let tmp = f.with_extension("json.part");
        if std::fs::write(&tmp, serde_json::to_vec_pretty(p).unwrap()).is_ok() {
            let _ = std::fs::rename(&tmp, f);
        }
    }
}

static VERSION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Change à chaque ajout, modification ou suppression faite ici (pour savoir quand recalculer).
pub fn version() -> u64 {
    VERSION.load(std::sync::atomic::Ordering::SeqCst)
}

/// Les essais qui enregistrent des rendez-vous partagent la même liste : un à la fois.
#[cfg(test)]
pub(crate) static TEST_LOCK: Mutex<()> = Mutex::new(());

/// Lit ou modifie les modifications en attente (enregistrées aussitôt).
pub fn with_pending<T>(f: impl FnOnce(&mut Pending) -> T) -> T {
    let mut g = PENDING.lock().unwrap();
    let p = g.get_or_insert_with(load_pending);
    let before = p.clone();
    let out = f(p);
    if p.ops != before.ops || p.next != before.next || p.pc != before.pc {
        VERSION.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        save_pending(p);
    }
    out
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

/// Ajoute ou modifie un évènement (envoyé au téléphone à son prochain passage).
pub fn save_event(mut e: Event) {
    e.updated = now_ms();
    with_pending(|p| {
        // Une seule modification en attente par évènement : la dernière
        p.ops.retain(|o| o.uid != e.uid);
        let id = p.next;
        p.next += 1;
        p.ops.push(Op { id, op: "save".into(), uid: e.uid.clone(), updated: e.updated, event: Some(e) });
    });
}

/// Supprime un évènement. [on_phone] : il est dans la sauvegarde du téléphone (sinon, créé ici et pas encore parti :
/// il suffit d'oublier l'ajout).
pub fn delete_event(uid: &str, on_phone: bool) {
    with_pending(|p| {
        p.ops.retain(|o| o.uid != uid);
        if !on_phone {
            return;
        }
        let id = p.next;
        p.next += 1;
        p.ops.push(Op { id, op: "delete".into(), uid: uid.to_string(), updated: now_ms(), event: None });
    });
}

/// Retire une seule date d'une série.
pub fn delete_occurrence(e: &Event, day: NaiveDate) {
    let mut e = e.clone();
    if !e.exdates.contains(&day) {
        e.exdates.push(day);
    }
    save_event(e);
}

/// Arrête la série avant `day` (« cette date et les suivantes »).
pub fn delete_following(e: &Event, day: NaiveDate, on_phone: bool) {
    match Rrule::parse(&e.rrule) {
        Some(r) if day > e.start.date() => save_event(Event { rrule: Rrule { until: day.pred_opt(), count: None, ..r }.format(), ..e.clone() }),
        _ => delete_event(&e.uid, on_phone),
    }
}

/// Modifie une seule date d'une série : elle sort de la série et devient un évènement à part.
pub fn save_occurrence(series: &Event, day: NaiveDate, edited: Event) {
    delete_occurrence(series, day);
    save_event(Event { uid: Event::new_uid(), rrule: String::new(), exdates: vec![], ..edited });
}

/// Oublie ce que le téléphone a déjà pris (d'après sa sauvegarde).
pub fn acknowledge(snap: &Snapshot) -> usize {
    with_pending(|p| {
        let done = snap.applied.get(&p.pc).copied().unwrap_or(0);
        let n = p.ops.len();
        p.ops.retain(|o| o.id > done);
        n - p.ops.len()
    })
}

/// Évènements à montrer : ceux du téléphone, avec par-dessus ce qui a été changé ici et pas encore pris.
pub fn merged(snap: &Snapshot) -> Vec<Event> {
    let (pc, ops) = with_pending(|p| (p.pc.clone(), p.ops.clone()));
    let done = snap.applied.get(&pc).copied().unwrap_or(0);
    let mut events = snap.events.clone();
    for o in ops.iter().filter(|o| o.id > done) {
        events.retain(|e| e.uid != o.uid);
        if let (Some(e), "save") = (&o.event, o.op.as_str()) {
            events.push(e.clone());
        }
    }
    events
}

/// uid des évènements changés ici et pas encore pris par le téléphone.
pub fn waiting_uids(snap: &Snapshot) -> HashSet<String> {
    with_pending(|p| {
        let done = snap.applied.get(&p.pc).copied().unwrap_or(0);
        p.ops.iter().filter(|o| o.id > done).map(|o| o.uid.clone()).collect()
    })
}

/// Ce que le téléphone doit appliquer, chiffré pour Calendrimoi (None : rien en attente ou pas de mot de passe).
pub fn outgoing(computer_name: &str) -> Option<Vec<u8>> {
    let (pc, ops) = with_pending(|p| (p.pc.clone(), p.ops.clone()));
    if ops.is_empty() {
        return None;
    }
    let pw = saved_password()?;
    let body = json!({ "format": 1, "pc": pc, "nom": computer_name, "ops": ops });
    Some(encrypt(body.to_string().as_bytes(), &pw))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i32, m: u32, j: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, j).unwrap()
    }

    #[test]
    fn chiffrement_aller_retour() {
        let enc = encrypt(b"{\"a\":1}", "secret-123");
        assert_eq!(decrypt(&enc, "secret-123").unwrap(), b"{\"a\":1}");
        assert!(matches!(decrypt(&enc, "faux"), Err(Error::WrongPassword)));
        assert!(matches!(decrypt(b"pas une sauvegarde du tout, non non non non non non", "x"), Err(Error::NotCalendrimoi)));
    }

    #[test]
    fn regles() {
        // Tous les lundis et jeudis
        let r = Rrule::parse("FREQ=WEEKLY;BYDAY=MO,TH").unwrap();
        assert_eq!(r.dates(d(2026, 12, 7), d(2026, 12, 7), d(2026, 12, 20)), vec![d(2026, 12, 7), d(2026, 12, 10), d(2026, 12, 14), d(2026, 12, 17)]);
        // Le 3e mardi du mois
        let r = Rrule::parse("FREQ=MONTHLY;BYDAY=3TU").unwrap();
        assert_eq!(r.dates(d(2026, 12, 15), d(2026, 12, 1), d(2027, 2, 28)), vec![d(2026, 12, 15), d(2027, 1, 19), d(2027, 2, 16)]);
        // Le 31 : seulement les mois qui en ont un
        let r = Rrule::parse("FREQ=MONTHLY").unwrap();
        assert_eq!(r.dates(d(2027, 1, 31), d(2027, 1, 1), d(2027, 5, 31)), vec![d(2027, 1, 31), d(2027, 3, 31), d(2027, 5, 31)]);
        // COUNT et UNTIL
        let r = Rrule::parse("FREQ=DAILY;COUNT=3").unwrap();
        assert_eq!(r.dates(d(2026, 12, 1), d(2026, 12, 2), d(2026, 12, 31)), vec![d(2026, 12, 2), d(2026, 12, 3)]);
        let r = Rrule::parse("FREQ=WEEKLY;INTERVAL=2;UNTIL=20270110T235959Z").unwrap();
        assert_eq!(r.dates(d(2026, 12, 14), d(2026, 12, 1), d(2027, 3, 1)), vec![d(2026, 12, 14), d(2026, 12, 28)]);
        // Série ancienne : on saute directement à la période demandée
        let r = Rrule::parse("FREQ=YEARLY").unwrap();
        assert_eq!(r.dates(d(1990, 7, 14), d(2026, 1, 1), d(2026, 12, 31)), vec![d(2026, 7, 14)]);
    }

    #[test]
    fn feries() {
        let h = holidays(2027);
        assert!(h.contains(&(d(2027, 3, 29), "Lundi de Pâques")));
        assert!(h.contains(&(d(2027, 5, 6), "Ascension")));
        assert_eq!(h.len(), 11);
    }

    fn snapshot_json() -> Vec<u8> {
        json!({
            "format": 1, "created": 1_765_000_000_000i64,
            "prefs": { "default_duration": 45, "default_reminders": "15,1440", "holidays": true },
            "defaultCalendar": 1,
            "ordinateurs": { "abc": 2 },
            "data": {
                "calendars": [
                    { "id": 1, "name": "Personnel", "color": -12345678, "kind": "LOCAL", "visible": true, "readOnly": false },
                    { "id": 2, "name": "Fêtes", "color": -1, "kind": "SUBSCRIPTION", "visible": true, "readOnly": true }
                ],
                "events": [
                    { "calendar": 1, "uid": "u1", "title": "Dentiste", "location": "Nice", "allDay": false,
                      "start": "2026-12-15T09:30", "end": "2026-12-15T10:30", "rrule": "", "exdates": [], "reminders": [30], "updated": 5 },
                    { "calendar": 1, "uid": "u2", "title": "Sport", "allDay": false, "start": "2026-12-07T18:00", "end": "2026-12-07T19:00",
                      "rrule": "FREQ=WEEKLY;BYDAY=MO", "exdates": ["2026-12-14"], "reminders": [] },
                    { "calendar": 1, "uid": "u3", "title": "Vacances", "allDay": true, "start": "2026-12-21T00:00", "end": "2026-12-24T00:00" }
                ]
            }
        })
        .to_string()
        .into_bytes()
    }

    #[test]
    fn lecture_et_occurrences() {
        let enc = encrypt(&snapshot_json(), "pw");
        let s = read(&enc, "pw").unwrap();
        assert_eq!(s.calendars.len(), 2);
        assert!(!s.calendars[1].can_edit());
        assert_eq!(s.default_reminders, vec![15, 1440]);
        assert_eq!(s.default_duration, 45);
        assert_eq!(s.applied.get("abc"), Some(&2));
        let occ = occurrences(&s, &s.events, d(2026, 12, 14), d(2026, 12, 27));
        let titles: Vec<String> = occ.iter().map(|o| format!("{} {}", o.start.date(), o.event.title)).collect();
        // Sport du 14 retiré (exdate), présent le 21 ; Noël férié ; vacances sur 3 jours
        assert_eq!(titles, vec!["2026-12-15 Dentiste", "2026-12-21 Vacances", "2026-12-21 Sport", "2026-12-25 Noël"]);
        let days = by_day(&occ, d(2026, 12, 14), d(2026, 12, 27));
        assert_eq!(days.get(&d(2026, 12, 23)).map(|l| l.len()), Some(1));
        assert!(!days.contains_key(&d(2026, 12, 24)));
    }

    #[test]
    fn une_date_d_une_serie() {
        let _seul = TEST_LOCK.lock().unwrap();
        let s = parse(&snapshot_json()).unwrap();
        with_pending(|p| { p.ops.clear(); p.pc = "essai-serie".into(); p.next = 1; });
        let sport = |from, to| -> Vec<(NaiveDate, String)> {
            occurrences(&s, &merged(&s), from, to).into_iter().filter(|o| o.event.title.starts_with("Sport")).map(|o| (o.start.date(), o.event.title.clone())).collect()
        };
        let series = s.events[1].clone();
        // Le 21 déplacé au 22 : la série continue sans le 21
        let moved = Event { title: "Sport déplacé".into(), start: datetime("2026-12-22T18:00").unwrap(), end: datetime("2026-12-22T19:00").unwrap(), ..series.clone() };
        save_occurrence(&series, d(2026, 12, 21), moved);
        assert_eq!(sport(d(2026, 12, 14), d(2026, 12, 28)), vec![(d(2026, 12, 22), "Sport déplacé".to_string()), (d(2026, 12, 28), "Sport".to_string())]);
        // Le 4 janvier et les suivants retirés
        let now = merged(&s).into_iter().find(|e| e.uid == "u2").unwrap();
        delete_following(&now, d(2027, 1, 4), true);
        assert_eq!(sport(d(2026, 12, 28), d(2027, 2, 1)), vec![(d(2026, 12, 28), "Sport".to_string())]);
        // « Les suivants » depuis la première date : toute la série
        delete_following(&now, d(2026, 12, 7), true);
        assert!(!merged(&s).iter().any(|e| e.uid == "u2"));
        with_pending(|p| p.ops.clear());
    }

    #[test]
    fn modifications_en_attente() {
        let _seul = TEST_LOCK.lock().unwrap();
        let dir = tempfile::tempdir().unwrap();
        init(dir.path());
        let s = parse(&snapshot_json()).unwrap();
        // Fichier d'un autre essai éventuel : on repart de zéro
        with_pending(|p| { p.ops.clear(); p.pc = "abc".into(); p.next = 1; });
        let mut e = s.events[0].clone();
        e.title = "Dentiste (déplacé)".into();
        save_event(e); // id 1, déjà pris (le téléphone en est à 2)
        let new = Event { uid: Event::new_uid(), title: "Garage".into(), ..s.events[0].clone() };
        save_event(new.clone()); // id 2, déjà pris
        delete_event("u2", true); // id 3, pas encore pris
        let m = merged(&s);
        assert!(!m.iter().any(|e| e.uid == "u2"));
        assert_eq!(waiting_uids(&s).len(), 1);
        assert_eq!(acknowledge(&s), 2);
        // Le téléphone reçoit ce qui reste, déchiffrable avec le mot de passe
        // SAFETY: test seul, pas d'autres fils qui lisent la variable
        unsafe { std::env::set_var("ENTREPOT_CALENDRIER_MDP", "pw") };
        let blob = outgoing("Mac").unwrap();
        let v: Value = serde_json::from_slice(&decrypt(&blob, "pw").unwrap()).unwrap();
        assert_eq!(v["pc"], "abc");
        assert_eq!(v["ops"][0]["op"], "delete");
        assert_eq!(v["ops"][0]["uid"], "u2");
    }
}

/// Même format que Calendrimoi : sauvegarde écrite par ses tests (PcFormatTest.kt), paquet relu par eux.
#[cfg(test)]
mod avec_calendrimoi {
    use super::*;

    #[test]
    fn sauvegarde_du_telephone_et_paquet_pour_lui() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/testdata");
        let s = read(&std::fs::read(dir.join("calendrimoi-essai.sauvegarde")).unwrap(), "test-calendrier").unwrap();
        assert_eq!(s.events[0].title, "Dentiste");
        assert_eq!(s.events[0].departure, "Hyères");
        assert_eq!(s.applied.get("pc-essai"), Some(&3));
        let e = Event { uid: "pc-1@calendrimoi".into(), title: "Garage".into(),
            start: datetime("2026-12-16T08:30").unwrap(), end: datetime("2026-12-16T09:30").unwrap(), ..s.events[0].clone() };
        let body = json!({ "format": 1, "pc": "pc-essai", "nom": "Essai", "ops": [Op { id: 4, op: "save".into(), uid: e.uid.clone(), updated: 1, event: Some(e) }] });
        let blob = encrypt(body.to_string().as_bytes(), "test-calendrier");
        assert!(decrypt(&blob, "test-calendrier").is_ok());
        // Écrit une fois (relu par les tests de Calendrimoi) : ne change pas à chaque essai
        let f = dir.join("calendrimoi-modifs-essai.bin");
        if !f.exists() {
            std::fs::write(f, blob).unwrap();
        }
    }
}

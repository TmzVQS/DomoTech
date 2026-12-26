//! Rendez-vous écrit en une phrase : « Dentiste de Lyon à Paris mardi de 8h à 10h », « Sport tous les lundis 18h »…
//! Même logique que `data/QuickParse.kt` de Calendrimoi : à garder identiques (mêmes essais des deux côtés).
//! Les positions (`spans`) sont en caractères, pas en octets.

use crate::calendar::{Freq, Rrule, easter};
use chrono::{Datelike, Duration, Months, NaiveDate, NaiveDateTime, NaiveTime, Timelike, Weekday};
use fancy_regex::Regex;
use std::collections::HashMap;
use std::ops::Range;
use std::sync::{Arc, LazyLock, Mutex};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Parsed {
    pub title: String,
    pub date: Option<NaiveDate>,
    pub time: Option<NaiveTime>,
    pub end_time: Option<NaiveTime>,
    /// Dernier jour (« du 3 au 5 mars »).
    pub end_date: Option<NaiveDate>,
    pub duration_min: Option<i64>,
    pub rrule: Option<Rrule>,
    pub reminder_min: Option<i32>,
    pub location: String,
    /// Départ (« depuis Hyères », « de Lyon à Paris ») ; « Ma position » pour la position du téléphone.
    pub departure: String,
    /// « car », « bike », « foot ».
    pub travel_mode: String,
    pub hints: Vec<String>,
    pub spans: Vec<Range<usize>>,
    /// Une heure mais aucun jour écrit : `date` n'est qu'une supposition (aujourd'hui ou demain).
    pub day_guessed: bool,
}

impl Parsed {
    pub fn understood(&self) -> bool {
        !self.spans.is_empty()
    }

    /// Début et fin proposés (`day` : jour pris si la phrase n'en donne pas).
    pub fn range(&self, day: NaiveDate, default_min: i64) -> (NaiveDateTime, NaiveDateTime) {
        let day = self.date.unwrap_or(day);
        let Some(time) = self.time else {
            let last = self.end_date.filter(|d| *d >= day).unwrap_or(day);
            return (day.and_time(NaiveTime::MIN), last.and_time(NaiveTime::MIN) + Duration::days(1));
        };
        let start = day.and_time(time);
        let end = match (self.end_date, self.end_time, self.duration_min) {
            (Some(d), Some(t), _) => d.and_time(t),
            (None, Some(t), _) => {
                let e = day.and_time(t);
                if e <= start { e + Duration::days(1) } else { e }
            }
            (_, None, Some(m)) => start + Duration::minutes(m),
            (Some(d), None, None) => d.and_time(time) + Duration::minutes(default_min),
            (None, None, None) => start + Duration::minutes(default_min),
        };
        (start, end)
    }
}

const WD: &str = "(lundi|mardi|mercredi|jeudi|vendredi|samedi|dimanche)";
/// Abréviations : seulement suivies d'un numéro de jour (« mar 22 »), sinon trop ambiguës.
const WD_ABBR: &str = r"(lun|mar|mer|jeu|ven|sam|dim)\.?";
const MONTH: &str = r"(janvier|janv|jan|fevrier|fevr|fev|mars|avril|avr|mai|juin|juillet|juil|aout|septembre|sept|sep|octobre|oct|novembre|nov|decembre|dec)\.?";
const DAYNUM: &str = r"(1er|premier|\d{1,2})";
const PRE: &str = r"(?:(?:pour|prevue?|prevus|ce|cet|cette|le|la|l'|a|au|vers|des|en|des le|jusqu'au|avant le)\s+)*";
const NUM: &str = r"(\d{1,4}|un|une|deux|trois|quatre|cinq|six|sept|huit|neuf|dix|onze|douze|quinze|vingt|trente)";
const T: &str = r"(\d{1,2})\s?(?:heures?|h|:)\s?(\d{2})?";
const END: &str = r"(?![\p{L}\d])";
const START: &str = r"(?<![\p{L}\d])";
const NAME: &str = r"\p{Lu}[\p{L}'’-]*(?:\s+(?:(?:de|du|des|la|le|les|sur|en|et)\s+)?(?:d'|d’|l'|l’)?\p{Lu}[\p{L}'’-]*|\s+(?:d'|d’|l'|l’)\p{Lu}[\p{L}'’-]*)*";
const MONTHS: [&[&str]; 12] = [
    &["janvier", "janv", "jan"], &["fevrier", "fevr", "fev"], &["mars"], &["avril", "avr"], &["mai"], &["juin"],
    &["juillet", "juil"], &["aout"], &["septembre", "sept", "sep"], &["octobre", "oct"], &["novembre", "nov"], &["decembre", "dec"],
];
const DAY_NAMES: [&str; 7] = ["lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi", "dimanche"];
const MONTH_NAMES: [&str; 12] = ["janvier", "février", "mars", "avril", "mai", "juin", "juillet", "août", "septembre", "octobre", "novembre", "décembre"];
const DANGLING: [&str; 27] = [
    "le", "la", "les", "l'", "a", "au", "aux", "pour", "de", "du", "des", "ce", "cet", "cette", "en", "et", "vers", "prevu", "prevue", "jusqu'au",
    ",", "-", "–", ":", ";", "·", "d'",
];

// ---------- « de Lyon à Paris » ----------

/// Villes connues : elles distinguent « Dentiste de Lyon à Paris » de « Anniversaire de Paul à Nice ».
/// Même liste dans Calendrimoi (`data/Villes.kt`).
const CITIES: &str = include_str!("../assets/villes.txt");
/// Villes qui sont aussi des mots courants : en minuscules et seules (« à sens unique »), ce ne sont pas des lieux.
const COMMON_WORDS: [&str; 10] = ["sens", "orange", "vannes", "tours", "lourdes", "foix", "vienne", "menton", "moulins", "cognac"];
/// « l'équipe de Lyon à Paris », « Gare de Lyon à Paris », « Concert de Nancy à Paris » : pas un départ.
const NOT_FROM: &str = "gare|place|porte|rue|avenue|quai|boulevard|aeroport|universite|mairie|hopital|chu|clinique|tribunal|stade|port|hotel|musee|theatre|opera|ville|region|equipe|agence|bureau|bureaux|client|cliente|clients|collegue|collegues|amis|ami|amie|cousins|cousin|cousine|famille|groupe|match|club|maire|anniversaire|anniv|fete|mariage|bapteme|communion|enterrement|obseques|concert|spectacle|conference|foire|salon|marathon";
/// Avec un mot de voyage, tout nom propre est un départ, même un village inconnu.
const TRIP: &str = "train|tgv|ter|vol|avion|bus|car|bateau|ferry|trajet|route|voyage|deplacement|covoiturage|demenagement|livraison|aller|partir|depart|retour";

fn plain(s: &str) -> String {
    fold(s).iter().map(|c| if *c == '-' { ' ' } else { *c }).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ")
}

static KNOWN: LazyLock<std::collections::HashSet<String>> = LazyLock::new(|| CITIES.lines().map(plain).filter(|l| !l.is_empty()).collect());

/// Toutes les villes en une expression, les plus longues d'abord (« aix en provence » avant « aix ») ; « du Mans » : sans « le ».
fn cities_re(all: bool) -> String {
    static BOTH: LazyLock<(String, String)> = LazyLock::new(|| {
        let mut l: Vec<String> = KNOWN.iter().cloned().collect();
        l.extend(KNOWN.iter().filter_map(|c| c.strip_prefix("le ").map(String::from)));
        l.sort_by(|a, b| b.len().cmp(&a.len()).then(a.cmp(b)));
        l.dedup();
        let make = |l: Vec<&String>| format!("({})", l.iter().map(|c| c.replace(' ', "[ -]")).collect::<Vec<_>>().join("|"));
        (make(l.iter().collect()), make(l.iter().filter(|c| !COMMON_WORDS.contains(&c.as_str())).collect()))
    });
    if all { BOTH.0.clone() } else { BOTH.1.clone() }
}

/// « du Mans » → « Le Mans » ; « aix en provence » → « Aix en Provence ».
fn place_name(prep: &str, name: &str) -> String {
    let mut out = String::new();
    let lower = !name.chars().any(char::is_uppercase);
    for (i, w) in name.split_inclusive([' ', '-', '\'', '’']).enumerate() {
        let bare = w.trim_end_matches([' ', '-', '\'', '’']);
        if lower && (i == 0 || !["en", "sur", "les", "lès", "le", "la", "de", "du", "sous", "d", "à"].contains(&bare)) {
            let mut c = w.chars();
            out.extend(c.next().into_iter().flat_map(char::to_uppercase));
            out.push_str(c.as_str());
        } else {
            out.push_str(w);
        }
    }
    let p = plain(prep);
    if (p == "du" || p == "au" || p == "jusqu'au") && KNOWN.contains(&format!("le {}", plain(name))) { format!("Le {out}") } else { out }
}

fn is_place(name: &str) -> bool {
    let p = plain(name);
    let f: String = fold(name).into_iter().collect();
    KNOWN.contains(&p)
        || KNOWN.iter().any(|c| p.strip_prefix(c.as_str()).is_some_and(|r| r.starts_with(' ')))
        || ["-sur-", "-en-", "-les-", "-le-", "-la-", "-de-", "-du-", "-sous-"].iter().any(|m| f.contains(m))
        || ["saint-", "sainte-", "gare ", "aeroport "].iter().any(|m| f.starts_with(m))
}

// ---------- Outils ----------

/// Minuscules sans accents, un caractère pour un caractère (les positions restent les mêmes).
fn fold(s: &str) -> Vec<char> {
    s.chars()
        .map(|c| match c {
            '’' | 'ʼ' | '`' => '\'',
            '\u{a0}' | '\u{202f}' => ' ',
            'œ' | 'Œ' => 'o',
            'æ' | 'Æ' => 'a',
            c if c.is_ascii() => c.to_ascii_lowercase(),
            // Chiffres d'autres écritures : pas des nombres pour nous
            c if c.is_numeric() => '?',
            c => match c.to_lowercase().next().unwrap_or(c) {
                'à' | 'â' | 'ä' | 'á' | 'ã' | 'å' => 'a',
                'é' | 'è' | 'ê' | 'ë' => 'e',
                'î' | 'ï' | 'í' | 'ì' => 'i',
                'ô' | 'ö' | 'ó' | 'ò' | 'õ' => 'o',
                'û' | 'ù' | 'ü' | 'ú' => 'u',
                'ÿ' | 'ý' => 'y',
                'ç' => 'c',
                'ñ' => 'n',
                l => l,
            },
        })
        .collect()
}

/// Texte simplifié pour comparer ou chercher : minuscules, sans accents (même longueur).
pub fn fold_text(s: &str) -> String {
    fold(s).into_iter().collect()
}

/// Villes connues qui commencent par `start` (« saint et » → Saint-Étienne), les plus grandes d'abord.
pub fn cities_starting(start: &str, limit: usize) -> Vec<&'static str> {
    let start = plain(start);
    if start.is_empty() { return vec![]; }
    CITIES.lines().map(str::trim).filter(|c| { let p = plain(c); p != start && (p.starts_with(&start) || p.strip_prefix("le ").is_some_and(|p| p.starts_with(&start))) }).take(limit).collect()
}

/// Ville en train d'être écrite à la fin de la phrase (« Dentiste à Ly ») : où elle commence (en caractères) et les
/// villes possibles. Rien dès qu'elle est écrite en entier.
pub fn city_being_typed(text: &str) -> Option<(usize, Vec<&'static str>)> {
    let folded = fold_text(text);
    let m = re(r"^(?:.*\s)?(a|au|de|du|depuis|vers|jusqu'a)\s+([a-z][a-z' -]*)$").captures(&folded).ok()??;
    let typed = m.get(2)?;
    // « de », « du », « au » servent à tout : on attend trois lettres
    let short = !matches!(m.get(1)?.as_str(), "a" | "depuis" | "vers");
    if typed.as_str().chars().count() < if short { 3 } else { 2 } || ["midi", "minuit"].iter().any(|w| w.starts_with(typed.as_str())) {
        return None;
    }
    let found = cities_starting(typed.as_str(), 5);
    (!found.is_empty()).then(|| (folded[..typed.start()].chars().count(), found))
}

/// Expressions compilées une seule fois (l'analyse tourne à chaque lettre tapée).
fn re(p: &str) -> Arc<Regex> {
    static CACHE: LazyLock<Mutex<HashMap<String, Arc<Regex>>>> = LazyLock::new(Default::default);
    let mut c = CACHE.lock().unwrap();
    if let Some(r) = c.get(p) {
        return r.clone();
    }
    let r = Arc::new(Regex::new(p).expect("expression"));
    c.insert(p.to_string(), r.clone());
    r
}

/// Une correspondance : groupes en positions de caractères.
struct M {
    chars: Vec<char>,
    groups: Vec<Option<Range<usize>>>,
}

impl M {
    fn has(&self, i: usize) -> bool {
        self.groups.get(i).is_some_and(Option::is_some)
    }
    fn s(&self, i: usize) -> String {
        self.groups.get(i).cloned().flatten().map(|r| self.chars[r].iter().collect()).unwrap_or_default()
    }
    fn at(&self, i: usize) -> Range<usize> {
        self.groups.get(i).cloned().flatten().unwrap_or(0..0)
    }
}

struct Ctx {
    text: Vec<char>,
    folded: Vec<char>,
    used: Vec<bool>,
    spans: Vec<Range<usize>>,
}

impl Ctx {
    /// Cherche dans les parties encore libres (`raw` : majuscules et accents gardés) ; `f` renvoie None pour refuser.
    fn search<R>(&mut self, raw: bool, p: &str, mut f: impl FnMut(&M) -> Option<R>) -> Option<R> {
        let src = if raw { &self.text } else { &self.folded };
        let chars: Vec<char> = src.iter().zip(&self.used).map(|(c, u)| if *u { '\u{1}' } else { *c }).collect();
        let s: String = chars.iter().collect();
        let mut starts: Vec<usize> = s.char_indices().map(|(i, _)| i).collect();
        starts.push(s.len());
        let pos = |b: usize| starts.binary_search(&b).unwrap_or(0);
        let r = re(p);
        let mut from = 0;
        while from < chars.len() {
            let c = r.captures_from_pos(&s, starts[from]).ok().flatten()?;
            let m = M { chars: chars.clone(), groups: (0..c.len()).map(|i| c.get(i).map(|g| pos(g.start())..pos(g.end()))).collect() };
            let all = m.at(0);
            if chars[all.clone()].iter().any(|c| !c.is_whitespace()) && !self.used[all.clone()].iter().any(|u| *u)
                && let Some(v) = f(&m) {
                    self.take(all);
                    return Some(v);
                }
            from = all.start.max(from) + 1;
        }
        None
    }

    fn find<R>(&mut self, p: &str, f: impl FnMut(&M) -> Option<R>) -> Option<R> {
        self.search(false, p, f)
    }

    fn take(&mut self, r: Range<usize>) {
        self.used[r.clone()].fill(true);
        let (mut a, mut b) = (r.start, r.end);
        while a + 1 < b && self.text[a].is_whitespace() { a += 1; }
        while b > a + 1 && self.text[b - 1].is_whitespace() { b -= 1; }
        self.spans.push(a..b);
    }

    fn original(&self, r: Range<usize>) -> String {
        self.text[r].iter().collect()
    }

    fn word_before(&self, at: usize) -> String {
        let head: String = self.folded[..at].iter().collect();
        head.trim_end().rsplit(|c: char| !c.is_alphabetic()).next().unwrap_or("").to_string()
    }
}

fn month_of(s: &str) -> u32 {
    let k = s.trim_end_matches('.');
    MONTHS.iter().position(|m| m.contains(&k)).map_or(0, |i| i as u32 + 1)
}

fn weekday_of(s: &str) -> Weekday {
    let i = DAY_NAMES.iter().position(|d| d[..3] == s[..3]).unwrap_or(0);
    Weekday::try_from(i as u8).unwrap()
}

fn day_num(s: &str) -> u32 {
    if s == "1er" || s == "premier" { 1 } else { s.parse().unwrap_or(0) }
}

fn num(s: &str) -> i64 {
    s.parse().unwrap_or(match s {
        "deux" => 2, "trois" => 3, "quatre" => 4, "cinq" => 5, "six" => 6, "sept" => 7, "huit" => 8, "neuf" => 9, "dix" => 10,
        "onze" => 11, "douze" => 12, "quinze" => 15, "vingt" => 20, "trente" => 30, _ => 1,
    })
}

fn hms(h: u32, m: u32) -> NaiveTime {
    NaiveTime::from_hms_opt(h, m, 0).unwrap()
}

fn time_of(h: &str, m: &str, suffix: &str) -> Option<NaiveTime> {
    let mut hh: u32 = h.parse().ok()?;
    if (suffix.contains("soir") || suffix.contains("apres") || suffix.contains("aprem")) && (1..=11).contains(&hh) {
        hh += 12;
    }
    NaiveTime::from_hms_opt(if hh == 24 { 0 } else { hh }, m.parse().unwrap_or(0), 0)
}

fn part_time(s: &str) -> NaiveTime {
    match s.get(..3).unwrap_or("") {
        "mid" => hms(12, 0), "apr" => hms(14, 0), "soi" => hms(19, 0), "nui" => hms(22, 0), _ => hms(9, 0),
    }
}

/// Prochain jour de la semaine ; aujourd'hui compris seulement si `today_ok` (« ce lundi »).
fn next_weekday(today: NaiveDate, wd: Weekday, today_ok: bool) -> NaiveDate {
    let n = (wd.num_days_from_monday() as i64 - today.weekday().num_days_from_monday() as i64).rem_euclid(7);
    today + Duration::days(if n == 0 && !today_ok { 7 } else { n })
}

/// Mois suivants, à partir de celui de `d` (premiers jours du mois).
fn months_from(d: NaiveDate) -> impl Iterator<Item = NaiveDate> {
    let first = d.with_day(1).unwrap();
    (0..).map_while(move |i| first.checked_add_months(Months::new(i)))
}

/// Prochain jour n° `n` (ce mois-ci s'il n'est pas passé).
fn next_day_of_month(today: NaiveDate, n: u32) -> Option<NaiveDate> {
    months_from(today).take(13).filter_map(|m| m.with_day(n)).find(|d| *d >= today)
}

fn date_from(today: NaiveDate, d: u32, m: u32, y: Option<i32>) -> Option<NaiveDate> {
    match y {
        Some(y) => NaiveDate::from_ymd_opt(y, m, d),
        None => (0..=4).filter_map(|k| NaiveDate::from_ymd_opt(today.year() + k, m, d)).find(|v| *v >= today),
    }
}

fn holiday(name: &str, today: NaiveDate) -> Option<NaiveDate> {
    let f = |y: i32| -> Option<NaiveDate> {
        let fixed = |m, d| NaiveDate::from_ymd_opt(y, m, d);
        let e = |n| Some(easter(y) + Duration::days(n));
        match name {
            "noel" => fixed(12, 25),
            "reveillon" => fixed(12, 31),
            "nouvel an" | "jour de l'an" => fixed(1, 1),
            "saint-valentin" | "saint valentin" => fixed(2, 14),
            "toussaint" => fixed(11, 1),
            "fete de la musique" => fixed(6, 21),
            "fete nationale" => fixed(7, 14),
            "halloween" => fixed(10, 31),
            "paques" => e(0),
            "lundi de paques" => e(1),
            "ascension" => e(39),
            "pentecote" => e(49),
            _ => None,
        }
    };
    (0..=2).filter_map(|k| f(today.year() + k)).find(|d| *d >= today)
}

/// « mardi 22 janvier 2027 » (l'année seulement si ce n'est pas celle d'aujourd'hui).
fn long(d: NaiveDate, today: NaiveDate) -> String {
    let y = if d.year() == today.year() { String::new() } else { format!(" {}", d.year()) };
    format!("{} {} {}{y}", day_name(d.weekday()), d.day(), MONTH_NAMES[d.month0() as usize])
}

fn day_name(w: Weekday) -> &'static str {
    DAY_NAMES[w.num_days_from_monday() as usize]
}

fn rule(freq: Freq, interval: i64) -> Rrule {
    Rrule { freq, interval: interval.max(1) as u32, count: None, until: None, by_day: vec![], by_month_day: vec![], by_month: vec![] }
}

fn year_of(s: &str) -> Option<i32> {
    s.parse().ok().map(|y: i32| if y < 100 { 2000 + y } else { y })
}

// ---------- Analyse ----------

/// Comme `parse`, à l'heure qu'il est ; relu seulement si le texte ou la minute a changé (appelé à chaque image).
pub fn parse_cached(text: &str) -> Parsed {
    static LAST: Mutex<Vec<(String, i64, Parsed)>> = Mutex::new(vec![]);
    let now = chrono::Local::now().naive_local();
    let minute = now.and_utc().timestamp() / 60;
    let mut l = LAST.lock().unwrap();
    if let Some(x) = l.iter().find(|x| x.0 == text && x.1 == minute) {
        return x.2.clone();
    }
    let p = parse(text, now);
    if l.len() >= 4 {
        l.remove(0);
    }
    l.push((text.to_string(), minute, p.clone()));
    p
}

pub fn parse(input: &str, now: NaiveDateTime) -> Parsed {
    let text: Vec<char> = input.chars().collect();
    let mut ctx = Ctx { folded: fold(input), used: vec![false; text.len()], spans: vec![], text };
    let today = now.date();
    let mut p = Parsed::default();
    // Moment de la journée sans heure précise (« ce soir »…)
    let mut part: Option<NaiveTime> = None;
    let mut guess = false;

    // Lieu : « @ Cabinet Dupont » (jusqu'à la fin ou une virgule)
    if let Some(r) = ctx.find(r"@\s*([^,@]+)", |m| (!m.s(1).trim().is_empty()).then(|| m.at(1))) {
        p.location = ctx.original(r).trim().to_string();
    }

    // Rappel : « rappel 30 min avant », « me rappeler 1 h avant », « rappel la veille »
    p.reminder_min = ctx.find(&format!(r"{START}(?:avec\s+)?(?:un\s+)?(?:rappel|me rappeler|rappelle[- ]moi|alerte|prevenir|previens[- ]moi)\s*(?:de\s+)?(?:{NUM}\s*(min|minutes?|mn|h|heures?|j|jours?|semaines?)\s*avant|(la veille)){END}"), |m| {
        Some(if m.has(3) { 1440 } else {
            num(&m.s(1)) as i32 * match m.s(2).as_bytes()[0] { b'h' => 60, b'j' => 1440, b's' => 7 * 1440, _ => 1 }
        })
    });

    // Répétitions : règle, premier jour, dernier jour, moment
    type Rep = (Rrule, Option<NaiveDate>, Option<NaiveDate>, Option<NaiveTime>);
    let rep: Option<Rep> = ctx.find(&format!(r"{START}(?:tous les|chaque)\s+{WD}(?:s)?(?:\s*(?:,|et)\s*{WD}(?:s)?)*(?:\s+matins?|\s+soirs?)?{END}"), |m| {
        let all = m.s(0);
        let mut days: Vec<Weekday> = vec![];
        for f in re(WD).find_iter(&all).flatten() {
            let d = weekday_of(f.as_str());
            if !days.contains(&d) { days.push(d); }
        }
        let first = days.iter().map(|d| next_weekday(today, *d, true)).min();
        let t = if all.contains("matin") { Some(hms(9, 0)) } else if all.contains("soir") { Some(hms(19, 0)) } else { None };
        Some((Rrule { by_day: days.into_iter().map(|d| (0, d)).collect(), ..rule(Freq::Weekly, 1) }, first, None, t))
    })
    .or_else(|| ctx.find(&format!(r"{START}(?:un\s+week-?ends?\s+sur\s+(deux|2|trois|3)|(?:tous les|chaque)\s+week-?ends?){END}"), |m| {
        let sat = next_weekday(today, Weekday::Sat, true);
        Some((rule(Freq::Weekly, if m.has(1) { num(&m.s(1)) } else { 1 }), Some(sat), Some(sat + Duration::days(1)), None))
    }))
    .or_else(|| ctx.find(&format!(r"{START}un\s+{WD}\s+sur\s+(deux|2|trois|3){END}"), |m| {
        let d = weekday_of(&m.s(1));
        Some((Rrule { by_day: vec![(0, d)], ..rule(Freq::Weekly, num(&m.s(2))) }, Some(next_weekday(today, d, true)), None, None))
    }))
    .or_else(|| ctx.find(&format!(r"{START}(?:le|tous les)\s+{DAYNUM}\s+(?:de chaque mois|du mois|de tous les mois|chaque mois){END}"), |m| {
        let d = day_num(&m.s(1));
        Some((Rrule { by_month_day: vec![d as i32], ..rule(Freq::Monthly, 1) }, Some(next_day_of_month(today, d)?), None, None))
    }));
    if let Some((r, first, last, t)) = rep {
        p.rrule = Some(r);
        p.date = first;
        p.end_date = last;
        part = t;
        guess = true;
    } else {
        p.rrule = ctx.find(&format!(r"{START}(?:(?:tous|toutes) les(?:\s+{NUM})?|chaque)\s+(jours?|semaines?|mois|ans?|annees?){END}"), |m| {
            let f = match &m.s(2)[..2] { "jo" => Freq::Daily, "se" => Freq::Weekly, "mo" => Freq::Monthly, _ => Freq::Yearly };
            Some(rule(f, if m.has(1) { num(&m.s(1)) } else { 1 }))
        })
        .or_else(|| ctx.find(&format!(r"{START}(quotidien(?:ne)?|hebdomadaire|mensuel(?:le)?|annuel(?:le)?){END}"), |m| {
            Some(rule(match &m.s(1)[..3] { "quo" => Freq::Daily, "heb" => Freq::Weekly, "men" => Freq::Monthly, _ => Freq::Yearly }, 1))
        }));
    }
    if let Some(mut r) = p.rrule.take() {
        // « jusqu'au 20 juin », « pendant 3 semaines »
        r.until = ctx.find(&format!(r"{START}jusqu'(?:au|a)\s+(?:le\s+)?{DAYNUM}(?:\s+{MONTH})?(?:\s+(\d{{4}}))?{END}"), |m| {
            let d = day_num(&m.s(1));
            if m.has(2) { date_from(today, d, month_of(&m.s(2)), m.s(3).parse().ok()) } else { next_day_of_month(today, d) }
        });
        if let Some((n, unit)) = ctx.find(&format!(r"{START}pendant\s+{NUM}\s+(semaines?|mois|jours?|fois){END}"), |m| Some((num(&m.s(1)), m.s(2)))) {
            let s = p.date.unwrap_or(today);
            match &unit[..2] {
                "fo" => r.count = Some(n as u32),
                "se" => r.until = Some(s + Duration::weeks(n) - Duration::days(1)),
                "mo" => r.until = Some(s + Months::new(n as u32) - Duration::days(1)),
                _ => r.until = Some(s + Duration::days(n - 1)),
            }
        }
        p.rrule = Some(r);
    }

    // « dans 2 h », « dans 30 min » (avant les heures, sinon « 2 h » serait lu comme 2h00)
    if let Some(t) = ctx.find(&format!(r"{START}dans\s+{NUM}\s*(h|heures?|min|minutes?|mn){END}"), |m| {
        let n = num(&m.s(1));
        Some(now + if m.s(2).starts_with('h') { Duration::hours(n) } else { Duration::minutes(n) })
    }) {
        p.date = Some(t.date());
        p.time = Some(hms(t.hour(), t.minute()));
    }

    // Heures : « de 9h à 10h30 », « 14h-15h », « entre midi et 14h »
    let tw = format!("(?:{T}|(midi|minuit))");
    let read = |m: &M, i: usize| if m.has(i + 2) { Some(if m.s(i + 2) == "midi" { hms(12, 0) } else { hms(0, 0) }) } else { time_of(&m.s(i), &m.s(i + 1), "") };
    if let Some((a, b)) = ctx.find(&format!(r"{START}(?:de|entre|des)?\s*{tw}\s*(?:a|-|–|jusqu'a|et)\s*{tw}{END}"), |m| Some((read(m, 1)?, read(m, 4)?))) {
        p.time = Some(a);
        p.end_time = Some(b);
    }
    // « pendant 2 h », « pour 30 min », « durée 1h30 », « (45 min) »
    let minutes = |n: String, unit: String, more: String| {
        let n = n.parse::<i64>().unwrap_or(0);
        if unit.starts_with('h') { n * 60 + more.parse::<i64>().unwrap_or(0) } else { n }
    };
    p.duration_min = ctx.find(&format!(r"{START}(?:pendant|durant|pour|duree\s*:?)\s+(?:(une demi-heure|une heure et demie|une heure)|(\d{{1,2}})\s*(h|heures?|min|minutes?|mn)\s*(\d{{2}})?){END}"), |m| {
        Some(match m.s(1).as_str() {
            "une demi-heure" => 30,
            "une heure et demie" => 90,
            "une heure" => 60,
            _ => minutes(m.s(2), m.s(3), m.s(4)),
        })
    })
    .or_else(|| ctx.find(r"\(\s*(\d{1,2})\s*(h|min|mn)\s*(\d{2})?\s*\)", |m| Some(minutes(m.s(1), m.s(2), m.s(3)))));
    if p.time.is_none() {
        // « à 9h30 », « 14:00 », « 8h du matin », « 3h de l'après-midi »
        p.time = ctx.find(&format!(r"{START}(?:a|vers|des|pour|avant)?\s*{T}(\s*(?:du matin|du soir|de l'apres[- ]midi|de l'aprem))?{END}"), |m| time_of(&m.s(1), &m.s(2), &m.s(3)))
            .or_else(|| ctx.find(&format!(r"{START}(?:a|vers|pour)?\s*(midi|minuit)(?:\s+(et demi|trente|et quart|moins le quart))?{END}"), |m| {
                let base = if m.s(1) == "midi" { hms(12, 0) } else { hms(0, 0) };
                Some(base + Duration::minutes(match m.s(2).as_str() { "et demi" | "trente" => 30, "et quart" => 15, "moins le quart" => -15, _ => 0 }))
            }))
            // « à 9 » seulement en fin de phrase (sinon « à 2 rues d'ici »…)
            .or_else(|| ctx.find(&format!(r"{START}a\s+(\d{{1,2}})\s*$"), |m| m.s(1).parse().ok().filter(|h| (7..=22).contains(h)).map(|h| hms(h, 0))));
    }

    // Dates : « du 3 au 5 mars », « du lundi au mercredi »
    if let Some((a, b)) = ctx.find(&format!(r"{START}du\s+{DAYNUM}(?:\s+{MONTH})?\s+au\s+{DAYNUM}\s+{MONTH}(?:\s+(\d{{4}}))?{END}"), |m| {
        let m2 = month_of(&m.s(4));
        let end = date_from(today, day_num(&m.s(3)), m2, m.s(5).parse().ok())?;
        let (d1, m1) = (day_num(&m.s(1)), if m.has(2) { month_of(&m.s(2)) } else { m2 });
        let s = NaiveDate::from_ymd_opt(end.year(), m1, d1)?;
        Some((if s > end { NaiveDate::from_ymd_opt(end.year() - 1, m1, d1)? } else { s }, end))
    })
    .or_else(|| ctx.find(&format!(r"{START}du\s+{WD}\s+au\s+{WD}(?:\s+prochains?)?{END}"), |m| {
        let a = next_weekday(today, weekday_of(&m.s(1)), false);
        Some((a, next_weekday(a, weekday_of(&m.s(2)), true)))
    })) {
        p.date = Some(a);
        p.end_date = Some(b);
    }

    if p.date.is_none() {
        let sp = format!("{START}{PRE}");
        let mut hints: Vec<String> = vec![];
        let mut end = None;
        let folded = ctx.folded.clone();
        let day = Duration::days;
        p.date = ctx.find(&format!("{sp}(aujourd'hui|aujourdhui|auj){END}"), |_| Some(today))
            .or_else(|| ctx.find(&format!("{sp}apres[- ]demain{END}"), |_| Some(today + day(2))))
            .or_else(|| ctx.find(&format!("{sp}demain{END}"), |_| Some(today + day(1))))
            .or_else(|| ctx.find(&format!(r"{START}dans\s+{NUM}\s+(jours?|semaines?|mois|ans?){END}"), |m| {
                let n = num(&m.s(1));
                match &m.s(2)[..2] {
                    "jo" => Some(today + day(n)),
                    "se" => Some(today + Duration::weeks(n)),
                    "mo" => today.checked_add_months(Months::new(n as u32)),
                    _ => today.checked_add_months(Months::new(n as u32 * 12)),
                }
            }))
            // « 22/12 », « 22/12/2027 », « le 3.01 », « 16-12 »
            .or_else(|| ctx.find(&format!(r"{sp}(?:{WD}\s+)?(?:le\s+)?(\d{{1,2}})[/.-](\d{{1,2}})(?:[/.-](\d{{2,4}}))?{END}"), |m| {
                date_from(today, m.s(2).parse().ok()?, m.s(3).parse().ok()?, year_of(&m.s(4)))
            }))
            // « 22 décembre », « mardi 1er avril 2027 »
            .or_else(|| ctx.find(&format!(r"{sp}(?:{WD}\s+)?(?:le\s+)?{DAYNUM}\s+{MONTH}(?:\s+(\d{{4}}))?{END}"), |m| {
                let d = date_from(today, day_num(&m.s(2)), month_of(&m.s(3)), m.s(4).parse().ok())?;
                if m.has(1) && d.weekday() != weekday_of(&m.s(1)) {
                    hints.push(format!("Attention : le {} {} {} est un {}, pas un {}.", d.day(), MONTH_NAMES[d.month0() as usize], d.year(), day_name(d.weekday()), m.s(1)));
                }
                Some(d)
            }))
            // « mardi 22 » : le prochain mardi qui tombe un 22
            .or_else(|| ctx.find(&format!(r"{sp}(?:{WD}|{WD_ABBR})\s+{DAYNUM}{END}(?!\s*(?:h|:|/|\.\d|heures?|min))"), |m| {
                let wd = weekday_of(&if m.has(1) { m.s(1) } else { m.s(2) });
                let n = day_num(&m.s(3));
                let found = months_from(today).take(28).filter_map(|x| x.with_day(n)).find(|d| *d >= today && d.weekday() == wd)?;
                if let Some(plain) = next_day_of_month(today, n).filter(|x| *x != found) {
                    hints.push(format!("Le prochain {} ({}) n'est pas un {} : c'est donc le {}.", if n == 1 { "1er".into() } else { n.to_string() }, long(plain, today), day_name(wd), long(found, today)));
                }
                Some(found)
            }))
            .or_else(|| ctx.find(&format!(r"{sp}{DAYNUM}\s+du mois prochain{END}"), |m| months_from(today).nth(1)?.with_day(day_num(&m.s(1)))))
            // « le 22 » : le prochain 22
            .or_else(|| ctx.find(&format!(r"{START}(?:(?:pour|ce|des|jusqu'au|avant)\s+)*le\s+{DAYNUM}{END}(?!\s*(?:h|:|/|heures?|min|\d))"), |m| next_day_of_month(today, day_num(&m.s(1)))))
            // « lundi et jeudi » sans « tous les » : le premier, avec une précision
            .or_else(|| ctx.find(&format!(r"{sp}{WD}\s*(?:et|,|ou)\s*(?:le\s+)?{WD}{END}"), |m| {
                let mut l = [m.s(1), m.s(2)].map(|w| (next_weekday(today, weekday_of(&w), false), w));
                l.sort();
                hints.push(format!("Seul le {} est retenu. Pour chaque semaine, écrivez « tous les {}s et {}s ».", l[0].1, l[0].1, l[1].1));
                Some(l[0].0)
            }))
            // « lundi », « ce lundi », « lundi prochain », « lundi en huit »
            .or_else(|| ctx.find(&format!(r"{sp}{WD}(?:\s+(prochain|suivant|qui vient|d'apres|en huit|de la semaine prochaine))?(?:\s+(matin|midi|apres[- ]midi|aprem|soir))?{END}"), |m| {
                let wd = weekday_of(&m.s(1));
                let before: String = folded[..m.at(1).start].iter().collect();
                let this = matches!(before.split_whitespace().next_back(), Some("ce" | "cet" | "cette"));
                let d = match m.s(2).as_str() {
                    "d'apres" | "en huit" => next_weekday(today, wd, this) + day(7),
                    "de la semaine prochaine" => next_weekday(next_weekday(today, Weekday::Mon, false), wd, true),
                    _ => next_weekday(today, wd, this),
                };
                if m.has(3) { part = Some(part_time(&m.s(3))); }
                Some(d)
            }))
            .or_else(|| ctx.find(&format!(r"{sp}(semaine prochaine|mois prochain|annee prochaine|week-?end(?: prochain)?|we){END}"), |m| {
                let v = m.s(1);
                if v.starts_with("we") {
                    let sat = next_weekday(today, Weekday::Sat, true);
                    end = Some(sat + day(1));
                    return Some(sat);
                }
                guess = true;
                if v.starts_with("semaine") { Some(next_weekday(today, Weekday::Mon, false)) }
                else if v.starts_with("mois") { months_from(today).nth(1) }
                else { NaiveDate::from_ymd_opt(today.year() + 1, 1, 1) }
            }))
            // « début janvier », « mi-mars », « fin juin », « en août »
            .or_else(|| ctx.find(&format!(r"{START}(debut|mi-?|fin|en|courant)\s*{MONTH}(?:\s+(\d{{4}}))?{END}"), |m| {
                let y: Option<i32> = m.s(3).parse().ok();
                let first = date_from(today.with_day(1)?, 1, month_of(&m.s(2)), y)?;
                guess = true;
                let d = match &m.s(1)[..2] { "mi" => first.with_day(15)?, "fi" => first + Months::new(1) - day(1), _ => first };
                if d < today && y.is_none() { d.with_year(d.year() + 1) } else { Some(d) }
            }))
            .or_else(|| ctx.find(&format!(r"{sp}(noel|reveillon|nouvel an|jour de l'an|saint[- ]valentin|toussaint|fete de la musique|halloween|paques|lundi de paques|ascension|pentecote|fete nationale){END}"), |m| holiday(&m.s(1), today)));
        p.hints = hints;
        p.end_date = p.end_date.or(end);
    }

    // Moments de la journée : « ce soir », « demain matin », « le matin »
    let is_this = |s: &str| matches!(s.split_whitespace().next(), Some("ce" | "cet" | "cette"));
    match p.time {
        None => {
            if let Some((this, t)) = ctx.find(&format!(r"{START}(?:ce|cet|cette|le|l'|en|dans l')?\s*(matin|matinee|midi|apres[- ]midi|aprem|soir|soiree|nuit){END}"), |m| Some((is_this(&m.s(0)), part_time(&m.s(1))))) {
                if this && p.date.is_none() { p.date = Some(today); }
                part = Some(t);
            }
            p.time = part;
        }
        // Heure déjà donnée : « ce soir à 8h » (= 20 h), « demain matin 9h »
        Some(t) => {
            if let Some((this, w)) = ctx.find(&format!(r"{START}(?:ce|cet|cette)?\s*(matin|apres[- ]midi|aprem|soir|nuit){END}"), |m| Some((is_this(&m.s(0)), m.s(1)))) {
                if this && p.date.is_none() { p.date = Some(today); }
                if w != "matin" && w != "nuit" && (1..=11).contains(&t.hour()) {
                    p.time = Some(t + Duration::hours(12));
                    // « de 8h à 10h ce soir » : la fin aussi
                    p.end_time = p.end_time.map(|e| if (1..=11).contains(&e.hour()) { e + Duration::hours(12) } else { e });
                }
            }
        }
    }

    // Heure sans date : aujourd'hui, ou demain si l'heure est passée
    if let (None, Some(t)) = (p.date, p.time) {
        p.date = Some(if t > now.time() { today } else { today + Duration::days(1) });
        guess = true;
        p.day_guessed = p.rrule.is_none();
    }
    if p.date.is_none() && p.rrule.is_some() { p.date = Some(today); }
    if p.end_date < p.date { p.end_date = None; }

    // Précisions utiles
    if let Some(d) = p.date.filter(|_| p.hints.is_empty()) {
        let far = (d - today).num_days();
        if d.year() == today.year() && d.month() != today.month() && far < 45 && !guess {
            p.hints.push(if d.month() == today.month() + 1 { format!("C'est le mois prochain : {}.", long(d, today)) } else { format!("En {}.", MONTH_NAMES[d.month0() as usize]) });
        } else if d.year() != today.year() && far < 60 {
            p.hints.push(format!("C'est l'année prochaine : {}.", long(d, today)));
        }
    }

    // Départ : « depuis Hyères », « au départ de Toulon », « en partant de la gare », « depuis ici »
    let from = "(?i:depuis|au d[ée]part d[e']|d[ée]part d[e']|en partant d[e'])";
    if let Some(d) = ctx.find(&format!(r"{START}(?:depuis|au depart de|depart de|en partant de)\s+(ma position|ici|chez moi|la maison|mon domicile){END}"), |m| {
        Some(if ["ma position", "ici"].contains(&m.s(1).as_str()) { "Ma position".to_string() } else { String::new() })
    })
    .or_else(|| ctx.search(true, &format!(r"{START}{from}\s*({NAME})"), |m| Some(m.s(1).trim().to_string())))
    .or_else(|| ctx.search(true, &format!("{START}{from}\\s*([^,;\u{1}]+)"), |m| Some(m.s(1).trim().trim_end_matches(['.', ' ']).to_string()).filter(|s| !s.is_empty())))
    {
        p.departure = d;
    } else if p.location.is_empty() {
        route(&mut ctx, &mut p);
    }

    // Lieu sans « @ » : « à Nice », « au Cabinet Martin » (un nom avec une majuscule), « à paris » (une ville connue)
    if p.location.is_empty() {
        let raw = ctx.search(true, &format!(r"{START}(à|a|au|aux|À|A|Au)\s+({NAME})"), |m| Some(place_name(&m.s(1), m.s(2).trim())));
        let found = raw.or_else(|| {
            let r = ctx.find(&format!(r"{START}(a|au|aux)\s+{}{END}(?!-)", cities_re(false)), |m| Some((m.s(1), m.at(2))))?;
            Some(place_name(&r.0, &ctx.original(r.1)))
        });
        p.location = found.unwrap_or_default();
    }

    // Façon d'y aller (seulement avec un lieu ou un départ : « Course à pied » reste un titre)
    if !p.location.is_empty() || !p.departure.is_empty() {
        p.travel_mode = ctx.find(&format!(r"{START}(?:a|en)\s+(pied|velo|bicyclette|voiture){END}"), |m| {
            Some(match m.s(1).as_str() { "pied" => "foot", "voiture" => "car", _ => "bike" }.to_string())
        }).unwrap_or_default();
    }

    p.title = clean_title(&ctx.text, &ctx.used);
    ctx.spans.sort_by_key(|r| r.start);
    p.spans = ctx.spans;
    p
}

/// « de Lyon à Paris », « du Mans au Havre », « de chez moi à Nice » : départ et lieu d'un coup.
fn route(ctx: &mut Ctx, p: &mut Parsed) {
    let to = r"(à|a|au|aux|jusqu'à|jusqu’à|jusqu'a|jusqu'au|jusqu’au|vers|→|->)";
    // De chez soi : le départ habituel du téléphone (vide)
    if ctx.find(&format!(r"{START}de\s+(?:chez moi|la maison|mon domicile)(?=\s+{to}\s)"), |_| Some(())).is_some() { return; }
    if ctx.find(&format!(r"{START}(?:d'ici|de ma position)(?=\s+{to}\s)"), |_| Some(())).is_some() {
        p.departure = "Ma position".into();
        return;
    }
    let folded: String = ctx.folded.iter().collect();
    let trip = re(&format!("{START}(?:{TRIP}){END}")).is_match(&folded).unwrap_or(false);
    let not_from: Vec<&str> = NOT_FROM.split('|').collect();
    let view = Ctx { text: ctx.text.clone(), folded: ctx.folded.clone(), used: vec![], spans: vec![] };
    let refused = |m: &M| not_from.contains(&view.word_before(m.at(0).start).as_str());
    let found = ctx.search(true, &format!(r"{START}([Dd]e|[Dd]u|[Dd]['’])\s*({NAME})\s+{to}\s+({NAME})"), |m| {
        let (a, b) = (place_name(&m.s(1), m.s(2).trim()), place_name(&m.s(3), m.s(4).trim()));
        (!refused(m) && (trip || is_place(&a))).then_some((a, b))
    })
    // Tout en minuscules : seulement entre deux villes connues
    .or_else(|| ctx.find(&format!(r"{START}(de|du|d')\s*{0}{END}\s+{to}\s+{0}{END}(?!-)", cities_re(true)), |m| {
        (!refused(m)).then(|| (place_name(&m.s(1), &view.original(m.at(2))), place_name(&m.s(3), &view.original(m.at(4)))))
    }));
    if let Some((a, b)) = found {
        p.departure = a;
        p.location = b;
    }
}

/// Le titre : le texte sans les parties comprises, sans petits mots orphelins, avec une majuscule.
fn clean_title(text: &[char], used: &[bool]) -> String {
    let left: String = text.iter().zip(used).map(|(c, u)| if *u { ' ' } else { *c }).collect();
    let mut words: Vec<&str> = left.split_whitespace().collect();
    loop {
        let last = words.last().map(|w| fold(w).into_iter().collect::<String>());
        if last.is_some_and(|w| DANGLING.contains(&w.as_str())) { words.pop(); }
        else if words.len() > 1 && [",", "-", "–", ":", ";", "·"].contains(&words[0]) { words.remove(0); }
        else { break; }
    }
    let t = words.join(" ");
    let t = t.trim_end_matches([',', ';', ':', '-', '–', '·']).trim();
    let mut c = t.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn villes_pendant_la_frappe() {
        let f = |s: &str| city_being_typed(s).map(|(i, l)| (s.chars().take(i).collect::<String>(), l[0]));
        assert_eq!(f("Dentiste à Ly"), Some(("Dentiste à ".into(), "Lyon")));
        assert_eq!(f("Réunion à Lyon"), None);
        assert_eq!(f("Dentiste de Lyon à mars"), Some(("Dentiste de Lyon à ".into(), "Marseille")));
        assert_eq!(f("Train depuis saint-ét").unwrap().1, "Saint-Étienne");
        assert_eq!(f("Déjeuner à mid"), None);
        assert_eq!(f("Rendez-vous de m"), None);
        assert_eq!(f("Dentiste mardi à 9h"), None);
    }


    fn d(m: u32, j: u32, y: i32) -> Option<NaiveDate> { NaiveDate::from_ymd_opt(y, m, j) }
    fn t(h: u32, m: u32) -> Option<NaiveTime> { NaiveTime::from_hms_opt(h, m, 0) }
    /// Vendredi 4 décembre 2026, 14 h (comme QuickParseTest.kt)
    fn p(s: &str) -> Parsed { parse(s, d(12, 4, 2026).unwrap().and_hms_opt(14, 0, 0).unwrap()) }
    /// Lundi 14 décembre 2026, 20 h (comme PlaceParseTest.kt)
    fn l(s: &str) -> Parsed { parse(s, d(12, 14, 2026).unwrap().and_hms_opt(20, 0, 0).unwrap()) }

    #[test]
    fn de_ville_a_ville() {
        // (phrase, titre, départ, lieu) : mêmes cas dans PlaceParseTest.kt
        for (s, title, from, to) in [
            ("Dentiste de Lyon à Paris de 8h à 10h", "Dentiste", "Lyon", "Paris"),
            ("dentiste de lyon à paris de 8h à 10h", "Dentiste", "Lyon", "Paris"),
            ("Dentiste de 8h à 10h de Lyon à Paris", "Dentiste", "Lyon", "Paris"),
            ("Dentiste mardi 8h-10h de La Seyne-sur-Mer à Aix-en-Provence", "Dentiste", "La Seyne-sur-Mer", "Aix-en-Provence"),
            ("rdv d'aix en provence a nice demain 9h", "Rdv", "Aix en Provence", "Nice"),
            ("Réunion du Mans au Havre jeudi 9h", "Réunion", "Le Mans", "Le Havre"),
            ("Réunion de Lyon jusqu'à Paris demain", "Réunion", "Lyon", "Paris"),
            ("Dentiste de Belgentier-sur-Gapeau à Toulon", "Dentiste", "Belgentier-sur-Gapeau", "Toulon"),
            ("Train de Trifouilly à Paris demain 8h", "Train", "Trifouilly", "Paris"),
            ("Dentiste de Lyon à Paris en voiture mardi 9h", "Dentiste", "Lyon", "Paris"),
            ("Dentiste de chez moi à Nice mardi 9h", "Dentiste", "", "Nice"),
            ("dentiste à toulon mardi 9h", "Dentiste", "", "Toulon"),
            // Pas des départs
            ("Anniversaire de Paul à Nice samedi", "Anniversaire de Paul", "", "Nice"),
            ("Anniversaire de Nancy à Paris samedi", "Anniversaire de Nancy", "", "Paris"),
            ("Rendez-vous Gare de Lyon à Paris 9h", "Rendez-vous Gare de Lyon", "", "Paris"),
            ("Appel avec l'équipe de Lyon à Paris 9h", "Appel avec l'équipe de Lyon", "", "Paris"),
            ("cours de piano à domicile mardi 10h", "Cours de piano à domicile", "", ""),
            ("circulation à sens unique mardi", "Circulation à sens unique", "", ""),
        ] {
            let r = p(s);
            assert_eq!((r.title.as_str(), r.departure.as_str(), r.location.as_str()), (title, from, to), "{s}");
        }
        let r = p("Dentiste de Lyon à Paris de 8h à 10h");
        assert_eq!((r.time, r.end_time, r.date, r.day_guessed), (t(8, 0), t(10, 0), d(12, 5, 2026), true));
        assert_eq!(r.spans, vec![9..24, 25..36]);
        assert_eq!(p("Dentiste de Lyon à Paris en voiture mardi 9h").travel_mode, "car");
    }

    #[test]
    fn dates() {
        for (s, title, date) in [
            ("Coiffeur vendredi 22", "Coiffeur", d(1, 22, 2027)),
            ("Réunion lundi 22", "Réunion", d(2, 22, 2027)),
            ("Rendez-vous le lundi", "Rendez-vous", d(12, 7, 2026)),
            ("rendez-vous ce lundi", "Rendez-vous", d(12, 7, 2026)),
            ("Rendez-vous lundi prochain", "Rendez-vous", d(12, 7, 2026)),
            ("rendez-vous 15/12", "Rendez-vous", d(12, 15, 2026)),
            ("rendez-vous le 15 décembre", "Rendez-vous", d(12, 15, 2026)),
            ("rendez-vous le 3 janvier", "Rendez-vous", d(1, 3, 2027)),
            ("rendez-vous le 22", "Rendez-vous", d(12, 22, 2026)),
            ("rendez-vous le 2", "Rendez-vous", d(1, 2, 2027)),
            ("Appeler maman demain", "Appeler maman", d(12, 5, 2026)),
            ("Courses après-demain", "Courses", d(12, 6, 2026)),
            ("Bilan dans 10 jours", "Bilan", d(12, 14, 2026)),
            ("Repas à noël", "Repas", d(12, 25, 2026)),
            ("Révision fin février", "Révision", d(2, 28, 2027)),
            ("Point lundi de la semaine prochaine", "Point", d(12, 7, 2026)),
            ("Acheter du pain", "Acheter du pain", None),
        ] {
            let r = p(s);
            assert_eq!((r.title.as_str(), r.date), (title, date), "{s}");
        }
        assert!(p("Coiffeur vendredi 22").hints[0].contains("janvier"));
        assert_eq!(l("Rdv 16-12 10h").date, d(12, 16, 2026));
        let r = p("Vacances du 21 au 27 décembre");
        assert_eq!((r.title.as_str(), r.date, r.end_date), ("Vacances", d(12, 21, 2026), d(12, 27, 2026)));
        let (a, b) = r.range(d(12, 4, 2026).unwrap(), 60);
        assert_eq!((a.date(), b.date()), (d(12, 21, 2026).unwrap(), d(12, 28, 2026).unwrap()));
    }

    #[test]
    fn heures() {
        for (s, title, date, time) in [
            ("Cinéma ce soir 20h45", "Cinéma", d(12, 4, 2026), t(20, 45)),
            ("Dîner ce soir à 8h", "Dîner", d(12, 4, 2026), t(20, 0)),
            ("Réunion demain matin 9h", "Réunion", d(12, 5, 2026), t(9, 0)),
            ("Déjeuner avec Marc vendredi midi", "Déjeuner avec Marc", d(12, 11, 2026), t(12, 0)),
            ("Kiné lundi et jeudi à 8h", "Kiné", d(12, 7, 2026), t(8, 0)),
            ("Réunion à 16h", "Réunion", d(12, 4, 2026), t(16, 0)),
            ("Réveil à 8h", "Réveil", d(12, 5, 2026), t(8, 0)),
            ("Dentiste à 9 heures 30 mardi", "Dentiste", d(12, 8, 2026), t(9, 30)),
            ("Rendez-vous vendredi à 15 heures", "Rendez-vous", d(12, 11, 2026), t(15, 0)),
            ("Four dans 30 min", "Four", d(12, 4, 2026), t(14, 30)),
        ] {
            let r = p(s);
            assert_eq!((r.title.as_str(), r.date, r.time), (title, date, time), "{s}");
        }
        let r = p("Sport mardi de 18h à 19h30");
        assert_eq!((r.title.as_str(), r.time, r.end_time), ("Sport", t(18, 0), t(19, 30)));
        assert_eq!(p("Kiné mardi 9h pendant 45 min").duration_min, Some(45));
        assert_eq!(p("Kiné mardi 9h rappel 2 h avant").reminder_min, Some(120));
        assert_eq!(p("Fête samedi de 8h à 11h du soir ce soir").time, t(20, 0));
        let (a, b) = p("Garde samedi de 22h à 6h").range(d(12, 4, 2026).unwrap(), 60);
        assert_eq!((b - a).num_hours(), 8);
    }

    #[test]
    fn repetitions() {
        for (s, title, date, rrule) in [
            ("Sport tous les lundis 18h", "Sport", d(12, 7, 2026), "FREQ=WEEKLY;BYDAY=MO"),
            ("Kiné tous les lundis et jeudis à 8h", "Kiné", d(12, 7, 2026), "FREQ=WEEKLY;BYDAY=MO,TH"),
            ("Garde alternée un week-end sur deux", "Garde alternée", d(12, 5, 2026), "FREQ=WEEKLY;INTERVAL=2"),
            ("Loyer le 5 de chaque mois", "Loyer", d(12, 5, 2026), "FREQ=MONTHLY;BYMONTHDAY=5"),
            ("Yoga tous les mardis jusqu'au 20 juin", "Yoga", d(12, 8, 2026), "FREQ=WEEKLY;BYDAY=TU;UNTIL=20270620T235959Z"),
            ("Piqûre tous les jours pendant 5 fois", "Piqûre", d(12, 4, 2026), "FREQ=DAILY;COUNT=5"),
        ] {
            let r = p(s);
            assert_eq!((r.title.as_str(), r.date, r.rrule.unwrap().format().as_str()), (title, date, rrule), "{s}");
        }
    }

    #[test]
    fn lieux() {
        for (s, title, from, to, mode) in [
            ("Réunion à Nice jeudi 9h depuis Hyères", "Réunion", "Hyères", "Nice", ""),
            ("Mariage à Aix-en-Provence samedi 15h en partant de La Seyne-sur-Mer", "Mariage", "La Seyne-sur-Mer", "Aix-en-Provence", ""),
            ("Rendez-vous le 18 décembre a 14h30 a Marseille depuis hyeres", "Rendez-vous", "hyeres", "Marseille", ""),
            ("Rdv à Toulon mardi 10h depuis ici", "Rdv", "Ma position", "Toulon", ""),
            ("Kiné à vélo mardi 18h à Toulon", "Kiné", "", "Toulon", "bike"),
            ("Boulangerie à pied à Hyères", "Boulangerie", "", "Hyères", "foot"),
            ("Course à pied dimanche 9h", "Course à pied", "", "", ""),
            ("Repas à Noël", "Repas", "", "", ""),
            ("Dîner chez Paul à Nice samedi 20h", "Dîner chez Paul", "", "Nice", ""),
            ("Réunion jeudi 10h @ Salle B", "Réunion", "", "Salle B", ""),
        ] {
            let r = l(s);
            assert_eq!((r.title.as_str(), r.departure.as_str(), r.location.as_str(), r.travel_mode.as_str()), (title, from, to, mode), "{s}");
        }
    }

    /// N'importe quoi ne doit jamais faire planter la fenêtre.
    #[test]
    fn jamais_de_panique() {
        let bits = ["de", "à", "du", "31", "32/13", "9999", "ans", "dans", "tous les", "lundi", "é", "🎉", "٣h", "25h", "@", "Lyon", "mois", "jusqu'au", "31 février", "pendant", "fois", "0", "du mois", "fin", "(", ",", "ÿ", "İ", "midi", "\u{1}"];
        let mut n = 7u64;
        for _ in 0..4000 {
            let mut s = String::new();
            for _ in 0..6 {
                n = n.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                s.push_str(bits[(n >> 33) as usize % bits.len()]);
                if n >> 60 != 3 { s.push(' '); }
            }
            let r = p(&s);
            r.range(d(12, 4, 2026).unwrap(), 60);
            assert!(r.spans.iter().all(|x| x.end <= s.chars().count()));
        }
        let start = std::time::Instant::now();
        for _ in 0..100 { p("Dentiste de Lyon à Paris mardi 22 décembre de 8h à 10h en voiture rappel 1 h avant"); }
        eprintln!("une phrase : {:?}", start.elapsed() / 100);
    }
}

//! Le formulaire d'un rendez-vous et ce qu'une phrase propose, sans rien dessiner : partagé entre la fenêtre egui
//! (`caledit.rs`, `calview.rs`) et l'appli Mac en Swift (branche `macOS`).

use crate::calendar::{self, Event, Freq, Occ, Rrule, Snapshot};
use crate::calfmt;
use crate::calsettings::Settings;
use crate::habits::{self, Habit};
use crate::phrase::Parsed;
use chrono::{Datelike, Duration, Local, NaiveDate, NaiveDateTime, NaiveTime, Weekday};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

/// Couleurs de Calendrimoi (`CalColors`).
pub const COLORS: [(u32, &str); 11] = [
    (0xFF4A55D6, "Indigo"), (0xFF1E88E5, "Bleu"), (0xFF00897B, "Sarcelle"), (0xFF43A047, "Vert"), (0xFFF4B400, "Jaune"), (0xFFF57C00, "Orange"),
    (0xFFE53935, "Rouge"), (0xFFD81B60, "Framboise"), (0xFF8E24AA, "Violet"), (0xFF6D4C41, "Brun"), (0xFF546E7A, "Ardoise"),
];

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Repeat {
    None,
    Daily,
    Weekdays,
    Weekly,
    Biweekly,
    Monthly,
    Yearly,
    /// Règle qu'on ne sait pas montrer telle quelle : gardée si l'on n'y touche pas.
    Custom,
}

pub const REPEATS: [(Repeat, &str); 8] = [
    (Repeat::None, "Jamais"), (Repeat::Daily, "Tous les jours"), (Repeat::Weekdays, "En semaine"), (Repeat::Weekly, "Toutes les semaines"),
    (Repeat::Biweekly, "Toutes les 2 semaines"), (Repeat::Monthly, "Tous les mois"), (Repeat::Yearly, "Tous les ans"), (Repeat::Custom, "Personnalisée"),
];

pub const WEEK: [Weekday; 7] = [Weekday::Mon, Weekday::Tue, Weekday::Wed, Weekday::Thu, Weekday::Fri, Weekday::Sat, Weekday::Sun];

/// Le 4e mardi du mois (−1 : le dernier).
pub fn nth_weekday(d: NaiveDate) -> (i32, Weekday) {
    let n = d.day0() as i32 / 7 + 1;
    let last = (d + Duration::days(7)).month() != d.month();
    (if n >= 5 || (n == 4 && last) { -1 } else { n }, d.weekday())
}

pub fn clock_text(t: NaiveTime) -> String {
    t.format("%-H:%M").to_string()
}

/// « 9:30 », « 9h30 », « 9 », « 930 ».
pub fn time(s: &str) -> Option<NaiveTime> {
    let s = s.trim().to_lowercase().replace('h', ":");
    let (h, m) = match s.split_once(':') {
        Some(x) => x,
        None if s.len() >= 3 && s.is_ascii() => s.split_at(s.len() - 2),
        None => (s.as_str(), "0"),
    };
    NaiveTime::from_hms_opt(h.trim().parse().ok()?, if m.trim().is_empty() { 0 } else { m.trim().parse().ok()? }, 0)
}

/// Ce que le formulaire a fait.
#[allow(clippy::large_enum_variant)]
pub enum Done {
    Saved(Event),
    Deleted,
    Closed,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Editor {
    /// Évènement modifié (None : nouveau).
    pub original: Option<Event>,
    /// On ne modifie que cette date d'une série.
    pub occurrence: Option<NaiveDate>,
    /// Il est déjà sur le téléphone (sinon : ajouté ici, pas encore parti).
    pub on_phone: bool,
    pub calendar: i64,
    pub title: String,
    pub location: String,
    pub notes: String,
    pub all_day: bool,
    pub date: NaiveDate,
    pub last_day: NaiveDate,
    pub start: String,
    pub end: String,
    pub repeat: Repeat,
    pub weekdays: Vec<Weekday>,
    /// Mensuel : « le 4e mardi » plutôt que « le 22 ».
    pub by_weekday: bool,
    pub until: Option<NaiveDate>,
    pub custom: String,
    pub departure: String,
    pub travel_mode: String,
    pub reminders: Vec<i32>,
    pub color: Option<i64>,
    pub error: Option<String>,
    pub ask_delete: bool,
    pub ask_close: bool,
    /// Déjà affiché (le titre ne prend le clavier qu'à l'ouverture).
    pub shown: bool,
    /// Le formulaire tel qu'il s'est ouvert, pour prévenir avant de tout perdre.
    pub clean: String,
}

impl Editor {
    pub fn new(snap: &Snapshot, start: NaiveDateTime) -> Editor {
        let cal = snap.calendars.iter().find(|c| c.id == snap.default_calendar && c.can_edit()).or_else(|| snap.calendars.iter().find(|c| c.can_edit()));
        let end = start + Duration::minutes(snap.default_duration.clamp(5, 24 * 60));
        let mut ed = Editor {
            original: None, occurrence: None, on_phone: false, calendar: cal.map(|c| c.id).unwrap_or(0), title: String::new(), location: String::new(), notes: String::new(),
            all_day: false, date: start.date(), last_day: end.date(), start: clock_text(start.time()), end: clock_text(end.time()), repeat: Repeat::None,
            weekdays: vec![start.weekday()], by_weekday: false, until: None, custom: String::new(), departure: String::new(), travel_mode: String::new(),
            reminders: snap.default_reminders.clone(), color: None, error: None, ask_delete: false, ask_close: false, shown: false, clean: String::new(),
        };
        ed.clean = ed.fingerprint();
        ed
    }

    /// Nouveau rendez-vous à 9 h ce jour-là.
    pub fn on_day(snap: &Snapshot, day: NaiveDate) -> Editor {
        Editor::new(snap, day.and_hms_opt(9, 0, 0).unwrap())
    }

    /// Formulaire rempli par une phrase (`day` : jour pris si elle n'en donne pas).
    pub fn from_phrase(snap: &Snapshot, day: NaiveDate, p: &Parsed) -> Editor {
        let mut ed = Editor::on_day(snap, day);
        ed.fill(snap, day, p, snap.default_duration);
        ed
    }

    /// Reprend ce qui a été compris d'une phrase.
    pub fn fill(&mut self, snap: &Snapshot, day: NaiveDate, p: &Parsed, minutes: i64) {
        let p = &on_chosen_day(p, day);
        let (start, end) = p.range(day, minutes.clamp(5, 24 * 60));
        self.title = p.title.clone();
        self.set_range(p.time.is_none(), start, end);
        self.weekdays = vec![self.date.weekday()];
        if let Some(r) = &p.rrule {
            self.set_rule(Some(r), &r.format());
        }
        if !p.location.is_empty() { self.location = p.location.clone(); }
        if !p.departure.is_empty() { self.departure = p.departure.clone(); }
        if !p.travel_mode.is_empty() { self.travel_mode = p.travel_mode.clone(); }
        self.reminders = p.reminder_min.map(|m| vec![m]).unwrap_or_else(|| default_reminders(snap, self.all_day));
    }

    pub fn set_range(&mut self, all_day: bool, start: NaiveDateTime, end: NaiveDateTime) {
        self.all_day = all_day;
        self.date = start.date();
        self.last_day = if all_day { (end - Duration::days(1)).date() } else { end.date() }.max(self.date);
        if !all_day {
            self.start = clock_text(start.time());
            self.end = clock_text(end.time());
        }
    }

    pub fn edit(e: &Event, on_phone: bool, occurrence: Option<NaiveDate>) -> Editor {
        let shift = occurrence.map(|d| d - e.start.date()).unwrap_or_default();
        let mut ed = Editor {
            original: Some(e.clone()), occurrence, on_phone, calendar: e.calendar, title: e.title.clone(), location: e.location.clone(), notes: e.notes.clone(),
            all_day: e.all_day, date: e.start.date(), last_day: e.end.date(), start: "9:00".into(), end: "10:00".into(), repeat: Repeat::None, weekdays: vec![],
            by_weekday: false, until: None, custom: String::new(), departure: e.departure.clone(), travel_mode: e.travel_mode.clone(), reminders: e.reminders.clone(),
            color: e.color, error: None, ask_delete: false, ask_close: false, shown: false, clean: String::new(),
        };
        ed.set_range(e.all_day, e.start + shift, e.end + shift);
        ed.weekdays = vec![ed.date.weekday()];
        if occurrence.is_none() {
            ed.set_rule(Rrule::parse(&e.rrule).as_ref(), &e.rrule);
        }
        ed.clean = ed.fingerprint();
        ed
    }

    /// Le même rendez-vous, en nouveau (à cette date-là).
    pub fn copy_of(e: &Event, start: NaiveDateTime, calendar: i64) -> Editor {
        let end = start + (e.end - e.start);
        let mut ed = Editor::edit(&Event { calendar, start, end, exdates: vec![], ..e.clone() }, false, None);
        ed.original = None;
        ed.clean = String::new(); // toujours à enregistrer : prévenir avant de fermer
        ed
    }

    pub fn set_rule(&mut self, r: Option<&Rrule>, raw: &str) {
        let Some(r) = r else { self.repeat = Repeat::None; return };
        self.until = r.until;
        let days: Vec<Weekday> = r.by_day.iter().filter(|d| d.0 == 0).map(|d| d.1).collect();
        let plain = r.count.is_none() && r.by_month.is_empty() && r.by_month_day.is_empty();
        let every = r.by_day.iter().all(|d| d.0 == 0);
        let day = self.date;
        self.by_weekday = false;
        self.repeat = match (r.freq, r.interval) {
            (Freq::Daily, 1) if plain && r.by_day.is_empty() => Repeat::Daily,
            (Freq::Weekly, 1) if plain && every && WEEK[..5].iter().all(|d| days.contains(d)) && days.len() == 5 => Repeat::Weekdays,
            (Freq::Weekly, 1) if plain && every => Repeat::Weekly,
            (Freq::Weekly, 2) if plain && every => Repeat::Biweekly,
            (Freq::Monthly, 1) if plain && r.by_day.is_empty() => Repeat::Monthly,
            (Freq::Monthly, 1) if plain && r.by_day == [nth_weekday(day)] => { self.by_weekday = true; Repeat::Monthly }
            (Freq::Monthly, 1) if r.count.is_none() && r.by_day.is_empty() && r.by_month.is_empty() && r.by_month_day == [day.day() as i32] => Repeat::Monthly,
            (Freq::Yearly, 1) if plain && r.by_day.is_empty() => Repeat::Yearly,
            _ => Repeat::Custom,
        };
        self.weekdays = if days.is_empty() { vec![day.weekday()] } else { days };
        if self.repeat == Repeat::Custom {
            self.custom = raw.to_string();
        }
    }

    pub fn rule(&self) -> String {
        let base = |freq| Rrule { freq, interval: 1, count: None, until: self.until, by_day: vec![], by_month_day: vec![], by_month: vec![] };
        let weekly = |interval, mut days: Vec<Weekday>| {
            days.sort_by_key(Weekday::num_days_from_monday);
            days.dedup();
            Rrule { interval, by_day: days.into_iter().map(|d| (0, d)).collect(), ..base(Freq::Weekly) }
        };
        match self.repeat {
            Repeat::None => return String::new(),
            Repeat::Custom => return self.custom.clone(),
            Repeat::Daily => base(Freq::Daily),
            Repeat::Weekdays => weekly(1, WEEK[..5].to_vec()),
            Repeat::Weekly => weekly(1, self.weekdays.clone()),
            Repeat::Biweekly => weekly(2, self.weekdays.clone()),
            Repeat::Monthly if self.by_weekday => Rrule { by_day: vec![nth_weekday(self.date)], ..base(Freq::Monthly) },
            Repeat::Monthly => base(Freq::Monthly),
            Repeat::Yearly => base(Freq::Yearly),
        }
        .format()
    }

    pub fn move_to(&mut self, day: NaiveDate) {
        self.last_day += day - self.date;
        self.date = day;
        if self.weekdays.len() <= 1 {
            self.weekdays = vec![day.weekday()];
        }
    }

    /// Début et fin écrits dans le formulaire.
    pub fn range(&self) -> Result<(NaiveDateTime, NaiveDateTime), String> {
        let last = self.last_day.max(self.date);
        if self.all_day {
            return Ok((self.date.and_time(NaiveTime::MIN), last.and_time(NaiveTime::MIN) + Duration::days(1)));
        }
        let s = self.date.and_time(time(&self.start).ok_or("Heure de début : écrivez par exemple 9:30.")?);
        let mut e = last.and_time(time(&self.end).ok_or("Heure de fin : écrivez par exemple 10:30.")?);
        if e <= s && last == self.date {
            e += Duration::days(1); // 23h → 1h : le lendemain
        }
        if e <= s { Err("La fin doit être après le début.".into()) } else { Ok((s, e)) }
    }

    /// L'évènement à enregistrer, ou ce qui ne va pas.
    pub fn build(&self, snap: &Snapshot) -> Result<Event, String> {
        if self.title.trim().is_empty() {
            return Err("Donnez un titre.".into());
        }
        if self.calendar == 0 {
            return Err("Aucun calendrier modifiable sur le téléphone.".into());
        }
        let (start, end) = self.range()?;
        let mut reminders = self.reminders.clone();
        reminders.sort();
        reminders.dedup();
        let (uid, mut exdates, old_color) = match &self.original {
            Some(o) => (o.uid.clone(), o.exdates.clone(), o.color),
            None => (Event::new_uid(), vec![], None),
        };
        exdates.retain(|d| *d >= start.date());
        // Couleur retirée : le téléphone garderait l'ancienne si elle n'était pas écrite
        let color = self.color.or_else(|| old_color.and_then(|_| snap.calendars.iter().find(|c| c.id == self.calendar)).map(|c| c.color as i32 as i64));
        Ok(Event {
            calendar: self.calendar, uid, title: self.title.trim().into(), location: self.location.trim().into(), notes: self.notes.trim().into(), all_day: self.all_day,
            start, end, rrule: if self.occurrence.is_some() { String::new() } else { self.rule() }, exdates, reminders, color,
            departure: self.departure.trim().into(), travel_mode: self.travel_mode.clone(), updated: 0,
        })
    }

    pub fn save(&mut self, snap: &Snapshot) -> Option<Done> {
        match self.build(snap) {
            Ok(e) => {
                match (&self.original, self.occurrence) {
                    (Some(series), Some(day)) => calendar::save_occurrence(series, day, e.clone()),
                    _ => calendar::save_event(e.clone()),
                }
                Some(Done::Saved(e))
            }
            Err(m) => { self.error = Some(m); None }
        }
    }

    pub fn fingerprint(&self) -> String {
        format!("{:?}", (&self.title, &self.location, &self.notes, &self.departure, &self.travel_mode, (self.all_day, self.date, self.last_day, &self.start, &self.end),
            (self.rule(), &self.reminders, self.color, self.calendar)))
    }

    pub fn changed(&self) -> bool {
        self.fingerprint() != self.clean
    }

    /// Clic sur un jour du calendrier pendant la saisie d'un nouveau rendez-vous : il devient sa date.
    pub fn pick_day(&mut self, day: NaiveDate) {
        if self.original.is_none() {
            self.move_to(day);
        }
    }
}

/// « de 8h à 10h » sans jour, avec un autre jour choisi dans le calendrier : c'est ce jour-là.
pub fn on_chosen_day(p: &Parsed, day: NaiveDate) -> Parsed {
    if p.day_guessed && day != Local::now().date_naive() { Parsed { date: None, ..p.clone() } } else { p.clone() }
}

pub fn default_reminders(snap: &Snapshot, all_day: bool) -> Vec<i32> {
    if all_day { snap.default_reminder_all_day.into_iter().collect() } else { snap.default_reminders.clone() }
}

// ---------- Ce qui se calcule à partir de la sauvegarde ----------

pub type Days = Arc<BTreeMap<NaiveDate, Vec<Occ>>>;

/// Ce qui se calcule à partir de la sauvegarde : refait seulement quand elle, les ajouts d'ici ou les réglages changent.
#[derive(Default)]
pub struct Cache {
    pub key: Option<(usize, u64, BTreeMap<i64, bool>, i64)>,
    pub snap: Arc<Snapshot>,
    pub events: Arc<Vec<Event>>,
    pub habits: Arc<Vec<Habit>>,
    pub waiting: Arc<HashSet<String>>,
    /// Lieux déjà utilisés, du plus récent au plus ancien.
    pub places: Arc<Vec<String>>,
    pub days: HashMap<(NaiveDate, NaiveDate), Days>,
    pub found: Option<(String, Arc<Vec<Occ>>)>,
}

impl Cache {
    pub fn update(&mut self, src: &Arc<Snapshot>, set: &Settings) {
        let now = Local::now().naive_local();
        let key = (Arc::as_ptr(src) as usize, calendar::version(), set.shown.clone(), now.and_utc().timestamp() / 3600);
        if self.key.as_ref() == Some(&key) {
            return;
        }
        let mut snap = (**src).clone();
        set.apply(&mut snap);
        let events = calendar::merged(&snap);
        let mut recent: Vec<&Event> = events.iter().filter(|e| !e.location.trim().is_empty()).collect();
        recent.sort_by_key(|e| std::cmp::Reverse(e.start));
        let mut places: Vec<String> = vec![];
        for e in recent {
            if !places.iter().any(|p| p == e.location.trim()) {
                places.push(e.location.trim().to_string());
            }
        }
        *self = Cache {
            key: Some(key),
            habits: Arc::new(habits::habits(&snap, &events, now)),
            waiting: Arc::new(calendar::waiting_uids(&snap)),
            places: Arc::new(places),
            events: Arc::new(events),
            snap: Arc::new(snap),
            days: HashMap::new(),
            found: None,
        };
    }

    /// Rendez-vous de chaque jour de la période.
    pub fn days(&mut self, from: NaiveDate, to: NaiveDate) -> Days {
        if self.days.len() > 24 {
            self.days.clear();
        }
        let (snap, events) = (self.snap.clone(), self.events.clone());
        self.days.entry((from, to)).or_insert_with(|| Arc::new(calendar::by_day(&calendar::occurrences(&snap, &events, from, to), from, to))).clone()
    }

    pub fn search(&mut self, q: &str) -> Arc<Vec<Occ>> {
        if let Some((k, l)) = &self.found
            && k == q {
                return l.clone();
            }
        let l = Arc::new(habits::search(&self.snap, &self.events, q, Local::now().date_naive()));
        self.found = Some((q.to_string(), l.clone()));
        l
    }
}

/// Une phrase comprise, complétée par les habitudes.
pub struct Proposal {
    pub editor: Editor,
    pub parsed: Parsed,
    /// Jour ou heure pris dans les habitudes (ou qui le seraient).
    pub predicted: Vec<String>,
    /// Durée et lieu repris des habitudes.
    pub from_habit: Vec<String>,
}

pub fn propose(snap: &Snapshot, all: &[Habit], day: NaiveDate, parsed: &Parsed, use_habit: bool, now: NaiveDateTime) -> Proposal {
    let mut p = on_chosen_day(parsed, day);
    // Un autre jour choisi dans le calendrier : c'est celui-là, pas le jour habituel
    if p.date.is_none() && day != now.date() {
        p.date = Some(day);
    }
    let habit = habits::habit_for(all, &p.title);
    let (habitual, predicted) = habits::with_habit(&p, habit, now);
    if use_habit {
        p = habitual;
    }
    // Le jour est décidé : `fill` ne doit plus le remplacer
    p.day_guessed = false;
    let mut from_habit = vec![];
    let minutes = habit.map(|h| h.duration_min).filter(|m| *m > 0 && p.time.is_some() && p.duration_min.is_none() && p.end_time.is_none());
    if let Some(m) = minutes.filter(|m| *m != snap.default_duration) {
        from_habit.push(calfmt::duration(m));
    }
    let mut ed = Editor::on_day(snap, day);
    ed.fill(snap, day, &p, minutes.unwrap_or(snap.default_duration));
    if let Some(h) = habit {
        if ed.location.is_empty() && !h.location.is_empty() {
            ed.location = h.location.clone();
            from_habit.push(h.location.clone());
        }
        if p.reminder_min.is_none() && h.all_day == ed.all_day {
            ed.reminders = h.reminders.clone();
        }
        if snap.calendars.iter().any(|c| c.id == h.calendar && c.can_edit()) {
            ed.calendar = h.calendar;
        }
    }
    Proposal { editor: ed, parsed: p, predicted, from_habit }
}

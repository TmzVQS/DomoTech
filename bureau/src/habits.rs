//! Habitudes (« Dentiste · 9h30 · 1 h ») et recherche, comme dans Calendrimoi (`data/Repo.kt`, à garder identiques).

use crate::calendar::{self, Event, Occ, Snapshot};
use crate::calfmt;
use crate::phrase::{fold_text, Parsed};
use chrono::{Datelike, Duration, Months, NaiveDate, NaiveDateTime, NaiveTime, Weekday};
use std::collections::HashMap;
use std::hash::Hash;

/// Habitude tirée des évènements passés : pour proposer un titre, une heure, une durée, un lieu.
#[derive(Clone, Debug)]
pub struct Habit {
    pub title: String,
    pub count: usize,
    pub last: NaiveDateTime,
    pub duration_min: i64,
    pub all_day: bool,
    pub location: String,
    pub calendar: i64,
    pub reminders: Vec<i32>,
    pub usual_time: Option<NaiveTime>,
    pub weekdays: HashMap<Weekday, usize>,
    /// Titre simplifié, pour comparer.
    pub key: String,
}

impl Habit {
    /// Jour habituel, seulement s'il revient nettement (au moins 3 fois, et 6 fois sur 10).
    pub fn usual_weekday(&self) -> Option<Weekday> {
        let (d, n) = self.weekdays.iter().max_by_key(|(d, n)| (**n, 7 - d.num_days_from_monday()))?;
        (*n >= 3 && n * 10 >= self.weekdays.values().sum::<usize>() * 6).then_some(*d)
    }
}

/// Le plus fréquent (à égalité : le premier rencontré).
fn most<T: Hash + Eq + Clone>(it: impl Iterator<Item = T>) -> Option<T> {
    let mut seen: Vec<(T, usize)> = vec![];
    let mut at: HashMap<T, usize> = HashMap::new();
    for v in it {
        match at.get(&v) {
            Some(i) => seen[*i].1 += 1,
            None => { at.insert(v.clone(), seen.len()); seen.push((v, 1)); }
        }
    }
    let top = seen.iter().map(|x| x.1).max()?;
    seen.into_iter().find(|x| x.1 == top).map(|x| x.0)
}

pub fn habits(snap: &Snapshot, events: &[Event], now: NaiveDateTime) -> Vec<Habit> {
    let mine: Vec<i64> = snap.calendars.iter().filter(|c| c.kind != "SUBSCRIPTION").map(|c| c.id).collect();
    let mut groups: HashMap<String, Vec<&Event>> = HashMap::new();
    for e in events.iter().filter(|e| mine.contains(&e.calendar) && !e.title.trim().is_empty()) {
        groups.entry(fold_text(e.title.trim())).or_default().push(e);
    }
    let mut out: Vec<Habit> = groups
        .into_iter()
        .map(|(key, mut l)| {
            l.sort_by_key(|e| std::cmp::Reverse(e.start));
            let last_past = l.iter().find(|e| e.start <= now).unwrap_or(&l[0]);
            let timed: Vec<&&Event> = l.iter().filter(|e| !e.all_day).collect();
            let mut weekdays = HashMap::new();
            for e in &l {
                *weekdays.entry(e.start.weekday()).or_insert(0) += 1;
            }
            Habit {
                title: last_past.title.trim().to_string(),
                count: l.len() + l.iter().filter(|e| !e.rrule.is_empty()).count() * 3,
                last: l[0].start,
                duration_min: most(timed.iter().map(|e| (e.end - e.start).num_minutes())).unwrap_or(0),
                all_day: timed.len() * 2 < l.len(),
                location: most(l.iter().map(|e| e.location.clone()).filter(|s| !s.trim().is_empty())).unwrap_or_default(),
                calendar: last_past.calendar,
                reminders: last_past.reminders.clone(),
                usual_time: most(timed.iter().map(|e| e.start.time())),
                weekdays,
                key,
            }
        })
        .collect();
    out.sort_by(|a, b| a.key.cmp(&b.key));
    out
}

pub fn habit_for<'a>(all: &'a [Habit], title: &str) -> Option<&'a Habit> {
    let f = fold_text(title.trim());
    if f.is_empty() { None } else { all.iter().find(|h| h.key == f) }
}

/// Complète une saisie avec l'habitude : l'heure habituelle si aucune n'est donnée, et le jour habituel si aucune
/// date n'est donnée. Renvoie aussi ce qui a été ajouté (pour le dire).
pub fn with_habit(p: &Parsed, h: Option<&Habit>, now: NaiveDateTime) -> (Parsed, Vec<String>) {
    let mut p = p.clone();
    let mut from = vec![];
    let Some(h) = h else { return (p, from) };
    let time = p.time.or(h.usual_time.filter(|_| !h.all_day && p.end_date.is_none()));
    if p.date.is_none() && p.rrule.is_none()
        && let Some(day) = h.usual_weekday() {
            // Aujourd'hui seulement si l'heure n'est pas passée
            let mut d = now.date();
            while d.weekday() != day || (d == now.date() && time.is_some_and(|t| t <= now.time())) {
                d += Duration::days(1);
            }
            p.date = Some(d);
            from.push(format!("le {}", calfmt::weekday(d)));
        }
    if p.time.is_none()
        && let Some(t) = time {
            // Comme une heure tapée sans date : demain si elle est déjà passée
            if p.date.is_none() && t <= now.time() {
                p.date = Some(now.date() + Duration::days(1));
            }
            p.time = Some(t);
            from.push(calfmt::clock(t));
        }
    (p, from)
}

/// Titres à proposer : si rien n'est tapé (« Mardi à 9h30 »), les habitudes qui collent au jour et à l'heure ;
/// sinon les titres qui commencent comme ce qui est tapé.
pub fn suggest<'a>(all: &'a [Habit], p: &Parsed, now: NaiveDateTime, limit: usize) -> Vec<&'a Habit> {
    let typed = fold_text(p.title.trim());
    let weight = |h: &Habit| h.count.min(12) as f64 * 0.5 + (1.0 - (now.date() - h.last.date()).num_days().clamp(0, 120) as f64 / 120.0) * 3.0;
    let mut l: Vec<(&Habit, f64)> = if typed.is_empty() {
        all.iter()
            .map(|h| {
                let mut s = weight(h);
                if let Some(d) = p.date {
                    let n = h.weekdays.get(&d.weekday()).copied().unwrap_or(0);
                    if n > 0 {
                        s += 2.0 * n as f64 / h.weekdays.values().sum::<usize>() as f64 + 1.0;
                    }
                }
                if let (Some(t), Some(u)) = (p.time, h.usual_time)
                    && (t - u).num_minutes().abs() <= 60 {
                        s += 2.5;
                    }
                if p.time.is_none() && h.all_day && p.date.is_some() {
                    s += 1.0;
                }
                (h, s)
            })
            .collect()
    } else {
        all.iter()
            .filter(|h| h.key != typed && (h.key.starts_with(&typed) || h.key.split([' ', '-', '\'']).any(|w| w.starts_with(&typed))))
            .map(|h| (h, weight(h) + if h.key.starts_with(&typed) { 3.0 } else { 0.0 }))
            .collect()
    };
    l.sort_by(|a, b| b.1.total_cmp(&a.1));
    l.into_iter().take(limit).map(|x| x.0).collect()
}

/// Mots cherchés, sans accents ni majuscules ; vide si moins de deux lettres.
pub fn search_words(q: &str) -> Vec<String> {
    let mut words: Vec<String> = fold_text(q).split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(String::from).collect();
    words.sort();
    words.dedup();
    if words.iter().map(|w| w.chars().count()).sum::<usize>() < 2 { vec![] } else { words }
}

/// Recherche dans les titres, lieux et notes, jours fériés compris, de −2 à +2 ans : à venir d'abord (le plus proche
/// en premier), puis le passé (le plus récent en premier).
pub fn search(snap: &Snapshot, events: &[Event], q: &str, today: NaiveDate) -> Vec<Occ> {
    let words = search_words(q);
    if words.is_empty() {
        return vec![];
    }
    let (from, to) = (today - Months::new(24), today + Months::new(24));
    let matches = |e: &Event| {
        let all = fold_text(&format!("{}\n{}\n{}", e.title, e.location, e.notes));
        words.iter().all(|w| all.contains(w))
    };
    // Évènements d'abord triés par le texte : seules leurs répétitions sont calculées
    let kept: Vec<Event> = events.iter().filter(|e| matches(e)).cloned().collect();
    let found = calendar::occurrences(snap, &kept, from, to).into_iter().filter(|o| !o.is_holiday() || matches(&o.event));
    let (mut future, mut past): (Vec<Occ>, Vec<Occ>) = found.partition(|o| o.end.date() >= today);
    future.sort_by_key(|o| o.start);
    past.sort_by_key(|o| std::cmp::Reverse(o.start));
    future.append(&mut past);
    future.truncate(200);
    future
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::calendar::{datetime, Cal};
    use crate::phrase::parse;

    /// Vendredi 4 décembre 2026, 14 h (comme `HabitTravelTest.kt`).
    fn now() -> NaiveDateTime {
        datetime("2026-12-04T14:00").unwrap()
    }
    fn d(m: u32, j: u32) -> Option<NaiveDate> {
        NaiveDate::from_ymd_opt(2026, m, j)
    }
    fn habit(time: Option<&str>, days: &[(Weekday, usize)], all_day: bool) -> Habit {
        Habit {
            title: "Dentiste".into(), count: 1, last: now() - Duration::days(7), duration_min: 60, all_day, location: String::new(), calendar: 1, reminders: vec![],
            usual_time: time.map(|t| t.parse().unwrap()), weekdays: days.iter().copied().collect(), key: "dentiste".into(),
        }
    }

    #[test]
    fn heure_et_jour_habituels() {
        let w = |s: &str, h: &Habit| with_habit(&parse(s, now()), Some(h), now());
        let (p, from) = w("Dentiste", &habit(Some("09:30:00"), &[(Weekday::Tue, 1)], false));
        assert_eq!((p.time.map(calfmt::clock), p.date, from), (Some("9h30".into()), d(12, 5), vec!["9h30".to_string()]));
        let (p, from) = w("Dentiste mardi à 11h", &habit(Some("09:30:00"), &[(Weekday::Tue, 4)], false));
        assert_eq!((p.time.map(calfmt::clock), p.date, from.len()), (Some("11h".into()), d(12, 8), 0));
        let (p, from) = w("Sport", &habit(Some("18:00:00"), &[(Weekday::Mon, 5), (Weekday::Fri, 1)], false));
        assert_eq!((p.date, from), (d(12, 7), vec!["le lundi".to_string(), "18h".into()]));
        assert_eq!(w("Sport", &habit(Some("09:00:00"), &[(Weekday::Fri, 4)], false)).0.date, d(12, 11));
        assert_eq!(w("Sport", &habit(Some("18:00:00"), &[(Weekday::Fri, 4)], false)).0.date, d(12, 4));
        assert!(w("Anniversaire", &habit(None, &[(Weekday::Mon, 1)], true)).0.time.is_none());
    }

    fn data() -> (Snapshot, Vec<Event>) {
        let snap = Snapshot { calendars: vec![Cal { id: 1, name: "Perso".into(), color: 0, kind: "LOCAL".into(), read_only: false, visible: true }], show_holidays: true, ..Default::default() };
        let ev = |title: &str, start: &str, min: i64, place: &str| {
            let s = datetime(start).unwrap();
            Event { calendar: 1, uid: format!("{title}{start}"), title: title.into(), location: place.into(), notes: String::new(), all_day: false, start: s, end: s + Duration::minutes(min),
                rrule: String::new(), exdates: vec![], reminders: vec![15], color: None, departure: String::new(), travel_mode: String::new(), updated: 0 }
        };
        let l = vec![
            ev("Dentiste", "2026-10-06T09:30", 45, "Nice"), ev("dentiste", "2026-11-10T09:30", 45, "Nice"), ev("Dentiste", "2026-12-15T10:00", 60, "Cannes"),
            ev("Cours de piano", "2026-12-02T17:00", 30, ""), ev("Réunion", "2026-12-08T14:00", 60, "Lyon"),
        ];
        (snap, l)
    }

    #[test]
    fn titres_proposes() {
        let (snap, ev) = data();
        let all = habits(&snap, &ev, now());
        let h = habit_for(&all, " DENTISTE ").unwrap();
        assert_eq!((h.duration_min, h.location.as_str(), h.usual_time.map(calfmt::clock), h.count), (45, "Nice", Some("9h30".into()), 3));
        let s = |t: &str| suggest(&all, &parse(t, now()), now(), 5).iter().map(|h| h.key.clone()).collect::<Vec<_>>();
        assert_eq!(s("den"), vec!["dentiste"]);
        assert_eq!(s("pia"), vec!["cours de piano"]);
        assert_eq!(s("mardi à 9h30")[0], "dentiste");
        assert!(s("dentiste").is_empty());
    }

    #[test]
    fn recherche() {
        let (snap, ev) = data();
        let s = |q: &str| search(&snap, &ev, q, now().date()).iter().map(|o| format!("{} {}", o.start.date(), o.event.title)).collect::<Vec<_>>();
        assert_eq!(s("DENT nice"), vec!["2026-11-10 dentiste", "2026-10-06 Dentiste"]);
        assert_eq!(s("dentiste")[0], "2026-12-15 Dentiste");
        assert_eq!(s("reunion"), vec!["2026-12-08 Réunion"]);
        assert_eq!(s("noel")[0], "2026-12-25 Noël");
        assert!(s("a").is_empty() && s("zzz").is_empty());
    }
}

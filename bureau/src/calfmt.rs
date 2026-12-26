//! Dates, durées et rappels écrits en clair (comme `Fmt` dans Calendrimoi).

use crate::calendar::Event;
use chrono::{Datelike, Duration, Local, NaiveDate, NaiveDateTime, NaiveTime, Timelike};

pub const MONTHS: [&str; 12] = ["janvier", "février", "mars", "avril", "mai", "juin", "juillet", "août", "septembre", "octobre", "novembre", "décembre"];
pub const DAYS: [&str; 7] = ["lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi", "dimanche"];

pub fn cap(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

pub fn weekday(d: NaiveDate) -> &'static str {
    DAYS[d.weekday().num_days_from_monday() as usize]
}

/// « mardi 8 décembre » (avec l'année si ce n'est pas celle d'aujourd'hui).
pub fn day_plain(d: NaiveDate) -> String {
    let base = format!("{} {} {}", weekday(d), if d.day() == 1 { "1er".into() } else { d.day().to_string() }, MONTHS[d.month0() as usize]);
    if d.year() != Local::now().year() { format!("{base} {}", d.year()) } else { base }
}

/// « Aujourd'hui · samedi 26 décembre », « Mardi 29 décembre ».
pub fn day_long(d: NaiveDate) -> String {
    match (d - Local::now().date_naive()).num_days() {
        0 => format!("Aujourd'hui · {}", day_plain(d)),
        1 => format!("Demain · {}", day_plain(d)),
        _ => cap(&day_plain(d)),
    }
}

pub fn month_year(d: NaiveDate) -> String {
    cap(&format!("{} {}", MONTHS[d.month0() as usize], d.year()))
}

pub fn hm(t: NaiveDateTime) -> String {
    clock(t.time())
}

pub fn clock(t: NaiveTime) -> String {
    if t.minute() == 0 { format!("{}h", t.hour()) } else { format!("{}h{:02}", t.hour(), t.minute()) }
}

/// « 45 min », « 1 h 30 », « 2 jours ».
pub fn duration(min: i64) -> String {
    const DAY: i64 = 24 * 60;
    match min {
        m if m < 60 => format!("{m} min"),
        m if m < DAY && m % 60 == 0 => format!("{} h", m / 60),
        m if m < DAY => format!("{} h {:02}", m / 60, m % 60),
        m if m % DAY == 0 => format!("{} jour{}", m / DAY, if m / DAY > 1 { "s" } else { "" }),
        m => format!("{} j {} h", m / DAY, m % DAY / 60),
    }
}

/// Journée entière : le jour même à 9 h, la veille à 18 h, 2 jours avant à 9 h, une semaine avant à 9 h.
pub const REMINDERS_ALL_DAY: [i32; 4] = [-540, 360, 24 * 60 + 900, 6 * 24 * 60 + 900];
pub const REMINDERS_QUICK: [i32; 5] = [15, 30, 60, 24 * 60, 2 * 24 * 60];
pub const REMINDERS_MORE: [i32; 5] = [0, 5, 10, 120, 7 * 24 * 60];

/// « 15 min avant », « 1 jour avant », « La veille à 18h »…
pub fn reminder(min: i32, all_day: bool) -> String {
    const DAY: i32 = 24 * 60;
    if all_day {
        let (day, m) = ((-min).div_euclid(DAY), (-min).rem_euclid(DAY) as u32);
        let t = clock(NaiveTime::from_hms_opt(m / 60, m % 60, 0).unwrap());
        return match day {
            0 => format!("Le jour même à {t}"),
            -1 => format!("La veille à {t}"),
            d if d < 0 => format!("{} jours avant à {t}", -d),
            d => format!("{d} jours après à {t}"),
        };
    }
    match min {
        0 => "Au début".into(),
        m if m < 0 => format!("{} après", duration(-m as i64)),
        m if m % (7 * DAY) == 0 => format!("{} semaine{} avant", m / (7 * DAY), if m / (7 * DAY) > 1 { "s" } else { "" }),
        m => format!("{} avant", duration(m as i64)),
    }
}

/// « 8h – 10h », « toute la journée », « 23h → dimanche 27 décembre 1h ».
pub fn when(all_day: bool, start: NaiveDateTime, end: NaiveDateTime) -> String {
    if all_day {
        let last = (end - Duration::days(1)).date();
        return if last <= start.date() { "toute la journée".into() } else { format!("jusqu'au {}", day_plain(last)) };
    }
    let midnight = end.time() == NaiveTime::MIN && end.date() == start.date() + Duration::days(1);
    if end == start {
        hm(start)
    } else if end.date() == start.date() || midnight {
        format!("{} – {}", hm(start), hm(end))
    } else {
        format!("{} → {} {}", hm(start), day_plain(end.date()), hm(end))
    }
}

pub fn when_label(e: &Event) -> String {
    when(e.all_day, e.start, e.end)
}

/// « Dans 3 jours », « Dans 2 h », « En cours », « Demain »…
pub fn relative(start: NaiveDateTime, end: NaiveDateTime, all_day: bool, now: NaiveDateTime) -> String {
    if now >= start && now < end {
        return "En cours".into();
    }
    if now >= end {
        return "Terminé".into();
    }
    let days = (start.date() - now.date()).num_days();
    if all_day || days >= 1 {
        return match days {
            0 => "Aujourd'hui".into(),
            1 => "Demain".into(),
            2..=13 => format!("Dans {days} jours"),
            14..=60 => format!("Dans {} semaines", days / 7),
            _ => format!("Dans {} mois", (start.year() * 12 + start.month() as i32) - (now.year() * 12 + now.month() as i32)),
        };
    }
    // Arrondi au-dessus : à 4 min 57 s du début, on lit « Dans 5 min »
    let sec = (start - now).num_seconds();
    let min = (sec + 59) / 60;
    match min {
        _ if sec < 30 => "Maintenant".into(),
        m if m < 60 => format!("Dans {m} min"),
        m if m % 60 == 0 || m >= 180 => format!("Dans {} h", (m + 30) / 60),
        m => format!("Dans {} h {:02}", m / 60, m % 60),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn textes() {
        let t = |s| crate::calendar::datetime(s).unwrap();
        assert_eq!(REMINDERS_ALL_DAY.map(|m| reminder(m, true)), ["Le jour même à 9h", "La veille à 18h", "2 jours avant à 9h", "7 jours avant à 9h"]);
        assert_eq!([0, 15, 90, 1440, 2880, 10080].map(|m| reminder(m, false)), ["Au début", "15 min avant", "1 h 30 avant", "1 jour avant", "2 jours avant", "1 semaine avant"]);
        assert_eq!(when(false, t("2026-12-28T22:00"), t("2026-12-29T00:00")), "22h – 0h");
        let now = t("2026-12-28T08:00");
        assert_eq!(relative(t("2026-12-28T09:30"), t("2026-12-28T10:00"), false, now), "Dans 1 h 30");
        assert_eq!(relative(t("2026-12-28T07:30"), t("2026-12-28T10:00"), false, now), "En cours");
        assert_eq!(relative(t("2026-12-29T07:30"), t("2026-12-29T10:00"), false, now), "Demain");
        assert_eq!(relative(t("2027-03-01T00:00"), t("2027-03-02T00:00"), true, now), "Dans 3 mois");
    }
}

//! Fabrique une fausse sauvegarde Calendrimoi (rendez-vous inventés) pour essayer la page Calendrier :
//! `cargo run --example calendrier_demo -- <fichier.sauvegarde> <mot de passe>`

use chrono::{Duration, Local};
use serde_json::json;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (file, password) = (&args[1], &args[2]);
    let today = Local::now().date_naive();
    let monday = today - Duration::days(chrono::Datelike::weekday(&today).num_days_from_monday() as i64);
    let mut n = 0;
    let mut ev = |cal: i64, title: &str, day: i64, from: &str, to: &str, place: &str, rrule: &str, reminders: &[i32]| {
        n += 1;
        let d = monday + Duration::days(day);
        json!({ "calendar": cal, "uid": format!("demo-{n}"), "title": title, "location": place, "allDay": from.is_empty(),
            "start": if from.is_empty() { format!("{d}T00:00") } else { format!("{d}T{from}") },
            "end": if from.is_empty() { format!("{}T00:00", d + Duration::days(to.parse().unwrap())) } else { format!("{d}T{to}") },
            "rrule": rrule, "exdates": [], "reminders": reminders, "updated": 1 })
    };
    let events = vec![
        ev(1, "Dentiste", 8, "09:30", "10:15", "Nice", "", &[60]), ev(1, "Dentiste", -20, "09:30", "10:15", "Nice", "", &[60]), ev(1, "Dentiste", -48, "09:30", "10:15", "Nice", "", &[60]),
        ev(1, "Dentiste", -76, "09:30", "10:15", "Nice", "", &[60]), ev(1, "Sport", -21, "18:00", "19:30", "Gymnase, Hyères", "FREQ=WEEKLY;BYDAY=MO,TH", &[30]),
        ev(2, "Réunion d'équipe", -14, "14:00", "15:30", "Toulon", "FREQ=WEEKLY;BYDAY=TU", &[15]), ev(2, "Point projet", 1, "14:30", "15:00", "", "", &[]),
        ev(2, "Appel fournisseur", 1, "15:00", "16:00", "", "", &[]), ev(1, "Déjeuner avec Léa", 3, "12:30", "14:00", "Le Lavandou", "", &[]),
        ev(1, "Marché", 6, "09:00", "10:30", "Hyères", "FREQ=WEEKLY;BYDAY=SU", &[]), ev(1, "Cinéma", 5, "20:30", "23:00", "La Garde", "", &[60]),
        ev(1, "Vacances", 9, "", "4", "Annecy", "", &[]), ev(1, "Anniversaire de Paul", 12, "", "1", "", "FREQ=YEARLY", &[-540]),
    ];
    let o = json!({ "format": 1, "created": Local::now().timestamp_millis(),
        "prefs": { "default_duration": 60, "default_reminders": "30", "holidays": true, "home_address": "Hyères", "travel_mode": "car", "leave_alert": true },
        "defaultCalendar": 1, "ordinateurs": {},
        "data": { "calendars": [
            { "id": 1, "name": "Personnel", "color": 0xFF4A55D6u32 as i32, "kind": "LOCAL", "visible": true, "readOnly": false },
            { "id": 2, "name": "Travail", "color": 0xFFF57C00u32 as i32, "kind": "LOCAL", "visible": true, "readOnly": false } ],
          "events": events } });
    std::fs::write(file, entrepot::calendar::encrypt(o.to_string().as_bytes(), password)).unwrap();
}

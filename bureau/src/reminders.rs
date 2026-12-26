//! Rappels des rendez-vous sur l'ordinateur, tant que DomoTech tourne (fenêtre ouverte ou non) : « 30 min avant »…
//! et « Il est l'heure de partir » (trajet calculé d'avance), comme dans Calendrimoi (`notify/Reminders.kt`, `Leave.kt`).
//!
//! Linux : notification du bureau. Mac et Windows : petite fenêtre en haut à droite, ouverte par un second
//! exemplaire de DomoTech (`--rappel`, texte reçu sur l'entrée standard, réponse sur la sortie standard). Le système
//! du Mac refuse les notifications d'une appli sans signature de développeur (vérifié sur macOS 27).

use crate::calendar::{self, Event, Occ, Snapshot};
use crate::calfmt;
use crate::calsettings::{self, Settings};
use crate::state::Shared;
use crate::store::{Source, Store};
use crate::travel::{self, Mode};
use chrono::{Duration, Local, NaiveDate, NaiveDateTime, TimeZone};
use eframe::egui;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// Rendez-vous regardés pour l'heure de départ : ceux des 36 prochaines heures.
const HORIZON_H: i64 = 36;
/// « Départ dans 15 min ».
const EARLY: i64 = 15;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Reminder,
    /// Il est l'heure de partir (minutes de trajet).
    Leave(i64),
    Early(i64),
}

#[derive(Clone, Debug)]
pub struct Due {
    pub occ: Occ,
    pub at: NaiveDateTime,
    pub kind: Kind,
}

fn occ_key(o: &Occ) -> String {
    format!("{}|{}", o.event.uid, o.start)
}

fn from<'a>(snap: &'a Snapshot, set: &'a Settings, e: &'a Event) -> &'a str {
    travel::departure(&e.departure, set.home(snap))
}

/// Trajet d'un rendez-vous : la clé change si le lieu, le départ ou la façon d'y aller change.
fn trip_key(snap: &Snapshot, set: &Settings, o: &Occ) -> String {
    format!("{}|{}|{}|{}", occ_key(o), o.event.location.trim(), from(snap, set, &o.event), set.mode(snap, &o.event.travel_mode).id())
}

/// Rendez-vous qui ont un lieu et dont il faut connaître l'heure de départ.
fn to_leave(snap: &Snapshot, set: &Settings, events: &[Event], now: NaiveDateTime) -> Vec<Occ> {
    if !set.leave(snap) {
        return vec![];
    }
    let end = now + Duration::hours(HORIZON_H);
    calendar::occurrences(snap, events, now.date(), end.date())
        .into_iter()
        .filter(|o| !o.event.all_day && !o.is_holiday() && !o.event.location.trim().is_empty() && o.start > now && o.start <= end && !from(snap, set, &o.event).is_empty())
        .collect()
}

/// Rappels tombés après `after` et jusqu'à `now`, dans l'ordre. `trips` : minutes de trajet connues.
pub fn due(snap: &Snapshot, set: &Settings, events: &[Event], trips: &HashMap<String, i64>, after: NaiveDateTime, now: NaiveDateTime) -> Vec<Due> {
    let hit = |at: NaiveDateTime| at > after && at <= now;
    let mut out: Vec<Due> = vec![];
    // Un rappel peut arriver jusqu'à une semaine avant, ou le jour même après minuit (journée entière)
    for o in calendar::occurrences(snap, events, after.date() - Duration::days(1), now.date() + Duration::days(16)) {
        if o.is_holiday() || o.end <= now || (!snap.remind_linked && o.cal.as_ref().is_some_and(|c| c.kind == "DEVICE")) {
            continue;
        }
        // Plusieurs rappels du même rendez-vous à la fois : un seul
        if let Some(at) = o.event.reminders.iter().map(|m| o.start - Duration::minutes(*m as i64)).filter(|at| hit(*at)).max() {
            out.push(Due { occ: o, at, kind: Kind::Reminder });
        }
    }
    for o in to_leave(snap, set, events, after) {
        let Some(&min) = trips.get(&trip_key(snap, set, &o)) else { continue };
        let leave = travel::leave_at(o.start, min);
        if o.start <= now {
            continue;
        }
        if hit(leave) {
            out.push(Due { occ: o, at: leave, kind: Kind::Leave(min) });
        } else if set.early(snap) && hit(leave - Duration::minutes(EARLY)) {
            out.push(Due { occ: o, at: leave - Duration::minutes(EARLY), kind: Kind::Early(min) });
        }
    }
    out.sort_by_key(|d| d.at);
    out
}

// ---------- Ce qui est montré ----------

/// Un rappel tel qu'il s'affiche.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Card {
    pub title: String,
    pub text: String,
    pub place: String,
    pub color: u32,
    /// Bouton « Y aller » (ouvre l'itinéraire dans le navigateur).
    pub go: bool,
    pub snooze: i64,
    /// Rang parmi les rappels déjà à l'écran (pour les empiler).
    #[serde(default)]
    pub rank: usize,
}

fn card_for(d: &Due, snap: &Snapshot, set: &Settings, now: NaiveDateTime) -> Card {
    let o = &d.occ;
    let mode = set.mode(snap, &o.event.travel_mode);
    let trip = |m: i64| format!("{} à {} · {} {}", o.event.title, calfmt::hm(o.start), calfmt::duration(m), mode.label().to_lowercase());
    let (title, text) = match d.kind {
        Kind::Leave(m) => ("Il est l'heure de partir".to_string(), trip(m)),
        Kind::Early(m) => (format!("Départ dans {EARLY} min"), trip(m)),
        Kind::Reminder if o.event.all_day => (o.event.title.clone(), format!("{} · toute la journée", calfmt::day_long(o.start.date()))),
        Kind::Reminder => (o.event.title.clone(), format!("{} · {}", calfmt::relative(o.start, o.end, false, now), calfmt::when(false, o.start, o.end))),
    };
    Card { title, text, place: o.event.location.clone(), color: o.color(), go: !o.event.location.trim().is_empty(), snooze: snap.snooze_min.max(1), rank: 0 }
}

/// Jour à montrer dans le calendrier (rappel cliqué).
static OPEN_DAY: Mutex<Option<NaiveDate>> = Mutex::new(None);

pub fn take_open() -> Option<NaiveDate> {
    OPEN_DAY.lock().unwrap().take()
}

/// Rappels à l'écran en ce moment.
static SHOWN: AtomicUsize = AtomicUsize::new(0);

/// Affiche un rappel et attend la réponse : « go », « snooze », « open », ou vide (fermé).
fn show(card: &Card) -> anyhow::Result<String> {
    #[cfg(all(unix, not(target_os = "macos")))]
    if let Ok(r) = show_native(card) {
        return Ok(r);
    }
    show_window(card)
}

#[cfg(all(unix, not(target_os = "macos")))]
fn show_native(card: &Card) -> anyhow::Result<String> {
    use notify_rust::{Hint, Notification, Timeout, Urgency};
    let mut n = Notification::new();
    let body = if card.place.is_empty() { card.text.clone() } else { format!("{}\n{}", card.text, card.place) };
    // Le corps accepte un peu de balisage : les signes du texte ne doivent pas en être
    let body = body.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    n.appname("DomoTech").summary(&card.title).body(&body).icon("x-office-calendar").urgency(Urgency::Critical).timeout(Timeout::Never)
        .hint(Hint::SoundName("message-new-instant".into())).action("default", "Ouvrir");
    if card.go {
        n.action("go", "Y aller");
    }
    n.action("snooze", &format!("Dans {} min", card.snooze));
    let mut answer = String::new();
    n.show()?.wait_for_action(|a| answer = match a { "go" | "snooze" => a.to_string(), "default" => "open".into(), _ => String::new() });
    Ok(answer)
}

fn show_window(card: &Card) -> anyhow::Result<String> {
    use std::io::Write;
    let mut child = std::process::Command::new(std::env::current_exe()?)
        .arg(WINDOW_ARG)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()?;
    child.stdin.take().unwrap().write_all(serde_json::to_string(card)?.as_bytes())?;
    let out = child.wait_with_output()?;
    anyhow::ensure!(out.status.success(), "la fenêtre du rappel s'est arrêtée");
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// Montre un rappel et fait ce qui est demandé (dans son propre fil).
fn present(mut card: Card, day: NaiveDate, end: Option<NaiveDateTime>, trip: (String, Mode), shared: Arc<Shared>, ctx: egui::Context) {
    std::thread::spawn(move || loop {
        card.rank = SHOWN.fetch_add(1, Ordering::SeqCst);
        let answer = show(&card);
        SHOWN.fetch_sub(1, Ordering::SeqCst);
        match answer.as_deref() {
            Ok("go") => {
                // Coordonnées du lieu, pour ouvrir l'itinéraire plutôt qu'une recherche
                let _ = travel::estimate(&trip.0, &card.place, trip.1);
                crate::system::open_url(&travel::map_url(&trip.0, &card.place, trip.1));
            }
            Ok("snooze") => {
                std::thread::sleep(std::time::Duration::from_secs(card.snooze as u64 * 60));
                if end.is_none_or(|e| e > Local::now().naive_local()) {
                    continue;
                }
            }
            Ok("open") => {
                *OPEN_DAY.lock().unwrap() = Some(day);
                crate::app::request_open(&ctx);
            }
            Ok(_) => {}
            Err(e) => shared.log(format!("Rappel « {} » impossible à afficher : {e}", card.title)),
        }
        return;
    });
}

/// Rappel d'essai (bouton des réglages du calendrier).
pub fn try_one(shared: Arc<Shared>, ctx: egui::Context) {
    let card = Card { title: "Essai de rappel".into(), text: "Vos rendez-vous s'afficheront comme ceci.".into(), color: 0xFF4A55D6, snooze: 1, ..Default::default() };
    present(card, Local::now().date_naive(), None, (String::new(), Mode::Car), shared, ctx);
}

// ---------- Surveillance ----------

static STORE: Mutex<Option<Store>> = Mutex::new(None);

/// Dossier des sauvegardes (change si l'utilisateur le déplace).
pub fn set_store(s: Store) {
    *STORE.lock().unwrap() = Some(s);
}

fn local(ms: i64) -> Option<NaiveDateTime> {
    Local.timestamp_millis_opt(ms).single().map(|t| t.naive_local())
}

pub fn start(shared: Arc<Shared>, ctx: egui::Context) {
    std::thread::spawn(move || {
        // Trajets connus : minutes, et quand ils ont été calculés
        let mut trips: HashMap<String, (i64, Instant)> = HashMap::new();
        let mut last: Option<NaiveDateTime> = None;
        loop {
            std::thread::sleep(std::time::Duration::from_secs(15));
            let set = calsettings::get();
            if !set.reminders {
                continue;
            }
            let Some(path) = STORE.lock().unwrap().as_ref().and_then(|s| s.latest(Source::Calendrimoi)) else { continue };
            // Mot de passe non retenu : la sauvegarde ouverte dans la fenêtre sert quand même
            let snap = match calendar::saved_password().and_then(|pw| calendar::open(&path, &pw).ok()).or_else(calendar::current) {
                Some(o) => o.2,
                None => continue,
            };
            let mut snap = (*snap).clone();
            set.apply(&mut snap);
            let events = calendar::merged(&snap);
            let now = Local::now().naive_local();
            refresh_trips(&mut trips, &snap, &set, &events, now);

            // Après une veille : ce qui est tombé depuis deux heures au plus
            let after = last.or_else(|| local(set.reminded).filter(|_| set.reminded > 0)).unwrap_or(now - Duration::minutes(1)).max(now - Duration::hours(2)).min(now);
            let minutes = trips.iter().filter(|(_, v)| v.0 > 0).map(|(k, v)| (k.clone(), v.0)).collect();
            let list = due(&snap, &set, &events, &minutes, after, now);
            for d in &list {
                let e = &d.occ.event;
                let trip = (from(&snap, &set, e).to_string(), set.mode(&snap, &e.travel_mode));
                present(card_for(d, &snap, &set, now), d.occ.start.date(), Some(d.occ.end), trip, shared.clone(), ctx.clone());
            }
            last = Some(now);
            // Retenu pour le prochain lancement : à chaque rappel, sinon toutes les 10 minutes
            let ms = Local::now().timestamp_millis();
            if !list.is_empty() || ms - set.reminded > 600_000 {
                calsettings::update(|s| s.reminded = ms);
            }
        }
    });
}

/// Calcule les trajets qui manquent ou qui sont vieux (3 h ; 30 min quand le départ approche).
fn refresh_trips(trips: &mut HashMap<String, (i64, Instant)>, snap: &Snapshot, set: &Settings, events: &[Event], now: NaiveDateTime) {
    let list = to_leave(snap, set, events, now);
    let keys: Vec<String> = list.iter().map(|o| trip_key(snap, set, o)).collect();
    trips.retain(|k, _| keys.contains(k));
    for (o, k) in list.iter().zip(keys) {
        let max = if o.start - Duration::hours(3) < now { 30 * 60 } else { 3 * 3600 };
        if trips.get(&k).is_some_and(|t| t.1.elapsed().as_secs() < max) {
            continue;
        }
        let old = trips.get(&k).map(|t| t.0);
        match travel::estimate(from(snap, set, &o.event), &o.event.location, set.mode(snap, &o.event.travel_mode)) {
            Ok(t) => { trips.insert(k, (t.minutes, Instant::now())); }
            // Hors ligne, lieu introuvable : l'ancien calcul est gardé, sinon nouvel essai dans 30 min
            Err(_) => { trips.insert(k, (old.unwrap_or(-1), Instant::now())); }
        }
    }
}

// ---------- Fenêtre du rappel (second exemplaire) ----------

pub const WINDOW_ARG: &str = "--rappel";
const SIZE: egui::Vec2 = egui::vec2(360.0, 152.0);

struct Popup {
    card: Card,
    placed: bool,
    since: Instant,
}

fn answer(s: &str) -> ! {
    use std::io::Write;
    println!("{s}");
    let _ = std::io::stdout().flush();
    std::process::exit(0)
}

/// Petite fenêtre du rappel : texte lu sur l'entrée standard.
pub fn window() -> eframe::Result {
    let mut text = String::new();
    let _ = std::io::Read::read_to_string(&mut std::io::stdin(), &mut text);
    let Ok(card) = serde_json::from_str::<Card>(&text) else { std::process::exit(2) };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_title("Rappel DomoTech").with_inner_size(SIZE).with_resizable(false).with_decorations(false)
            .with_always_on_top().with_active(false).with_taskbar(false).with_transparent(true),
        persist_window: false,
        ..Default::default()
    };
    sound();
    eframe::run_native("DomoTech-rappel", options, Box::new(move |cc| {
        crate::look::install(&cc.egui_ctx);
        Ok(Box::new(Popup { card, placed: false, since: Instant::now() }))
    }))
}

/// Son discret du système.
fn sound() {
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("afplay").arg("/System/Library/Sounds/Glass.aiff").spawn();
    #[cfg(target_os = "windows")]
    let _ = std::process::Command::new("rundll32").args(["user32.dll,MessageBeep"]).spawn();
}

impl eframe::App for Popup {
    fn persist_egui_memory(&self) -> bool {
        false
    }

    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        [0.0; 4]
    }

    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        crate::look::dev_capture(ui.ctx());
        if !self.placed
            && let Some(screen) = ui.input(|i| i.viewport().monitor_size) {
                let y = 44.0 + (self.card.rank % 5) as f32 * (SIZE.y + 10.0);
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::OuterPosition(egui::pos2(screen.x - SIZE.x - 16.0, y)));
                self.placed = true;
            }
        // Oublié à l'écran : il se ferme tout seul après une demi-heure
        if self.since.elapsed().as_secs() > 1800 || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            answer("");
        }
        ui.ctx().request_repaint_after(std::time::Duration::from_secs(if self.placed { 60 } else { 0 }));
        if let Some(a) = popup(ui, &self.card) {
            answer(a);
        }
    }
}

/// Contenu de la petite fenêtre ; renvoie la réponse choisie.
fn popup(ui: &mut egui::Ui, card: &Card) -> Option<&'static str> {
    use crate::look::Weight;
    use egui::RichText;
    let p = crate::look::pal(ui);
    let mut out = None;
    egui::Frame::new().fill(p.card).stroke(egui::Stroke::new(1.0, p.border)).corner_radius(14).inner_margin(14).show(ui, |ui| {
        ui.set_min_size(ui.available_size());
        let c = card.color;
        let bar = egui::Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8);
        ui.horizontal_top(|ui| {
            let (r, _) = ui.allocate_exact_size(egui::vec2(4.0, 62.0), egui::Sense::hover());
            ui.painter().rect_filled(r, 2.0, bar);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 3.0;
                ui.add(egui::Label::new(RichText::new(&card.title).size(16.0).semibold()).truncate());
                ui.add(egui::Label::new(&card.text).truncate());
                if !card.place.is_empty() {
                    ui.add(egui::Label::new(RichText::new(&card.place).size(12.5).color(p.weak)).truncate());
                }
            });
        });
        ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
            ui.horizontal(|ui| {
                if card.go && crate::look::primary(ui, "Y aller").clicked() { out = Some("go"); }
                if ui.button(format!("Dans {} min", card.snooze)).on_hover_text("Me le rappeler plus tard").clicked() { out = Some("snooze"); }
                if ui.button("Voir").on_hover_text("Ouvrir le calendrier").clicked() { out = Some("open"); }
                if ui.button("OK").clicked() { out = Some(""); }
            });
        });
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::calendar::{datetime, Cal};

    fn t(s: &str) -> NaiveDateTime {
        datetime(s).unwrap()
    }

    fn data() -> (Snapshot, Vec<Event>) {
        let cal = |id, kind: &str| Cal { id, name: "Perso".into(), color: 0, kind: kind.into(), read_only: false, visible: true };
        let snap = Snapshot { calendars: vec![cal(1, "LOCAL"), cal(2, "DEVICE")], home: "Hyères".into(), leave_alert: true, remind_linked: true, snooze_min: 10, show_holidays: true, ..Default::default() };
        let ev = |uid: &str, cal, start: &str, reminders: &[i32], place: &str| Event {
            calendar: cal, uid: uid.into(), title: uid.into(), location: place.into(), notes: String::new(), all_day: false, start: t(start), end: t(start) + Duration::hours(1),
            rrule: String::new(), exdates: vec![], reminders: reminders.to_vec(), color: None, departure: String::new(), travel_mode: String::new(), updated: 0,
        };
        let mut day = ev("Anniversaire", 1, "2026-12-29T00:00", &[-540, 360], "");
        day.all_day = true;
        day.end = t("2026-12-30T00:00");
        (snap, vec![ev("Dentiste", 1, "2026-12-28T14:00", &[30, 1440], "Toulon"), ev("Google", 2, "2026-12-28T16:00", &[15], ""), day])
    }

    #[test]
    fn rappels_a_l_heure() {
        let (mut snap, ev) = data();
        let set = Settings::default();
        let f = |snap: &Snapshot, a: &str, b: &str| due(snap, &set, &ev, &HashMap::new(), t(a), t(b)).iter().map(|d| format!("{} {}", d.at.format("%d %H:%M"), d.occ.event.title)).collect::<Vec<_>>();
        assert_eq!(f(&snap, "2026-12-28T13:29", "2026-12-28T13:30"), vec!["28 13:30 Dentiste"]);
        // Déjà envoyé : pas deux fois
        assert!(f(&snap, "2026-12-28T13:30", "2026-12-28T13:31").is_empty());
        assert_eq!(f(&snap, "2026-12-27T13:59", "2026-12-27T14:00"), vec!["27 14:00 Dentiste"]);
        // Journée entière : la veille à 18 h, et le jour même à 9 h
        assert_eq!(f(&snap, "2026-12-28T17:59", "2026-12-28T18:00"), vec!["28 18:00 Anniversaire"]);
        assert_eq!(f(&snap, "2026-12-29T08:59", "2026-12-29T09:00"), vec!["29 09:00 Anniversaire"]);
        assert_eq!(f(&snap, "2026-12-28T15:44", "2026-12-28T15:46"), vec!["28 15:45 Google"]);
        snap.remind_linked = false;
        assert!(f(&snap, "2026-12-28T15:44", "2026-12-28T15:46").is_empty());
    }

    #[test]
    fn heure_de_partir() {
        let (snap, ev) = data();
        let mut set = Settings::default();
        let o = to_leave(&snap, &set, &ev, t("2026-12-28T08:00"));
        assert_eq!(o.len(), 1);
        let trips = HashMap::from([(trip_key(&snap, &set, &o[0]), 33)]);
        let kinds = |set: &Settings, a: &str, b: &str| due(&snap, set, &ev, &trips, t(a), t(b)).iter().map(|d| d.kind).collect::<Vec<_>>();
        // 14 h − 33 min, arrondi : 13h25
        assert_eq!(kinds(&set, "2026-12-28T13:24", "2026-12-28T13:25"), vec![Kind::Leave(33)]);
        assert!(kinds(&set, "2026-12-28T13:09", "2026-12-28T13:10").is_empty());
        set.early = Some(true);
        assert_eq!(kinds(&set, "2026-12-28T13:09", "2026-12-28T13:10"), vec![Kind::Early(33)]);
        // Départ habituel changé : l'ancien trajet ne compte plus
        set.home = Some("Nice".into());
        assert!(kinds(&set, "2026-12-28T13:24", "2026-12-28T13:25").is_empty());
        set.home = None;
        set.leave = Some(false);
        assert!(kinds(&set, "2026-12-28T13:24", "2026-12-28T13:25").is_empty());
        let d = Due { occ: o[0].clone(), at: t("2026-12-28T13:25"), kind: Kind::Leave(33) };
        let c = card_for(&d, &snap, &Settings::default(), t("2026-12-28T13:25"));
        assert_eq!((c.title.as_str(), c.text.as_str(), c.go), ("Il est l'heure de partir", "Dentiste à 14h · 33 min en voiture", true));
    }
}

//! Page « Calendrier » : les rendez-vous de Calendrimoi (téléphone), le mois et le jour choisi,
//! et un formulaire pour en ajouter, modifier ou supprimer (envoyés au téléphone à son prochain passage).

use crate::look::Weight;
use crate::calendar::{self, Cal, Event, Freq, Occ, Snapshot};
use crate::look::{self, card, card_title, pal};
use crate::store::{Source, Store};
use chrono::{Datelike, Duration, Local, Months, NaiveDate, NaiveDateTime, NaiveTime};
use eframe::egui::{self, Color32, RichText, Sense, Vec2};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Instant, SystemTime};

const MONTHS: [&str; 12] = ["janvier", "février", "mars", "avril", "mai", "juin", "juillet", "août", "septembre", "octobre", "novembre", "décembre"];
const DAYS: [&str; 7] = ["lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi", "dimanche"];

fn cap(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

pub fn day_long(d: NaiveDate) -> String {
    let today = Local::now().date_naive();
    let base = format!("{} {} {}", DAYS[d.weekday().num_days_from_monday() as usize], if d.day() == 1 { "1er".into() } else { d.day().to_string() }, MONTHS[d.month0() as usize]);
    let base = if d.year() != today.year() { format!("{base} {}", d.year()) } else { base };
    match (d - today).num_days() {
        0 => format!("Aujourd'hui · {base}"),
        1 => format!("Demain · {base}"),
        _ => cap(&base),
    }
}

fn hm(t: NaiveDateTime) -> String {
    if t.minute() == 0 { format!("{}h", t.hour()) } else { format!("{}h{:02}", t.hour(), t.minute()) }
}

use chrono::Timelike;

fn color(argb: u32) -> Color32 {
    Color32::from_rgb((argb >> 16) as u8, (argb >> 8) as u8, argb as u8)
}

/// Rappel en clair (avec une heure : minutes avant).
fn reminder_label(m: i32) -> String {
    match m {
        0 => "Au début".into(),
        m if m % 1440 == 0 => format!("{} jour{} avant", m / 1440, if m / 1440 > 1 { "s" } else { "" }),
        m if m >= 60 && m % 60 == 0 => format!("{} h avant", m / 60),
        m if m >= 60 => format!("{} h {:02} avant", m / 60, m % 60),
        m => format!("{m} min avant"),
    }
}

/// Formulaire d'un rendez-vous.
struct Editor {
    /// Évènement modifié (None : nouveau).
    original: Option<Event>,
    /// Il est déjà sur le téléphone (sinon : ajouté ici, pas encore parti).
    on_phone: bool,
    calendar: i64,
    title: String,
    location: String,
    notes: String,
    all_day: bool,
    date: NaiveDate,
    last_day: NaiveDate,
    start: String,
    end: String,
    repeat: Option<Freq>,
    /// Règle d'origine gardée telle quelle si l'on ne change pas la répétition.
    keep_rule: Option<String>,
    reminders: Vec<i32>,
    error: Option<String>,
    ask_delete: bool,
}

impl Editor {
    fn new(snap: &Snapshot, day: NaiveDate) -> Editor {
        let cal = snap.calendars.iter().find(|c| c.id == snap.default_calendar && c.can_edit())
            .or_else(|| snap.calendars.iter().find(|c| c.can_edit()))
            .map(|c| c.id).unwrap_or(0);
        let start = NaiveTime::from_hms_opt(9, 0, 0).unwrap();
        let end = start + Duration::minutes(snap.default_duration.clamp(5, 24 * 60));
        Editor {
            original: None, on_phone: false, calendar: cal, title: String::new(), location: String::new(), notes: String::new(), all_day: false,
            date: day, last_day: day, start: "9:00".into(), end: format!("{}:{:02}", end.hour(), end.minute()), repeat: None, keep_rule: None,
            reminders: snap.default_reminders.clone(), error: None, ask_delete: false,
        }
    }

    fn edit(e: &Event, on_phone: bool) -> Editor {
        let rule = calendar::Rrule::parse(&e.rrule);
        let last = if e.all_day { (e.end - Duration::days(1)).date() } else { e.end.date() };
        Editor {
            original: Some(e.clone()), on_phone, calendar: e.calendar, title: e.title.clone(), location: e.location.clone(), notes: e.notes.clone(),
            all_day: e.all_day, date: e.start.date(), last_day: last.max(e.start.date()),
            start: format!("{}:{:02}", e.start.hour(), e.start.minute()), end: format!("{}:{:02}", e.end.hour(), e.end.minute()),
            repeat: rule.as_ref().map(|r| r.freq), keep_rule: rule.map(|_| e.rrule.clone()), reminders: e.reminders.clone(), error: None, ask_delete: false,
        }
    }

    fn time(s: &str) -> Option<NaiveTime> {
        let s = s.trim().to_lowercase().replace('h', ":");
        let (h, m) = s.split_once(':').unwrap_or((&s, "0"));
        NaiveTime::from_hms_opt(h.trim().parse().ok()?, if m.trim().is_empty() { 0 } else { m.trim().parse().ok()? }, 0)
    }

    /// L'évènement à enregistrer, ou ce qui ne va pas.
    fn build(&self) -> Result<Event, String> {
        if self.title.trim().is_empty() {
            return Err("Donnez un titre.".into());
        }
        if self.calendar == 0 {
            return Err("Aucun calendrier modifiable sur le téléphone.".into());
        }
        let (start, end) = if self.all_day {
            let s = self.date.and_time(NaiveTime::MIN);
            (s, self.last_day.max(self.date).and_time(NaiveTime::MIN) + Duration::days(1))
        } else {
            let a = Self::time(&self.start).ok_or("Heure de début : écrivez par exemple 9:30.")?;
            let b = Self::time(&self.end).ok_or("Heure de fin : écrivez par exemple 10:30.")?;
            let s = self.date.and_time(a);
            let mut e = self.last_day.max(self.date).and_time(b);
            if e <= s && self.last_day <= self.date {
                e += Duration::days(1); // 23h → 1h : le lendemain
            }
            if e <= s {
                return Err("La fin doit être après le début.".into());
            }
            (s, e)
        };
        let base = self.original.clone().unwrap_or(Event {
            calendar: self.calendar, uid: Event::new_uid(), title: String::new(), location: String::new(), notes: String::new(), all_day: false,
            start, end, rrule: String::new(), exdates: vec![], reminders: vec![], color: None, departure: String::new(), travel_mode: String::new(), updated: 0,
        });
        let original_freq = self.keep_rule.as_deref().and_then(calendar::Rrule::parse).map(|r| r.freq);
        let rrule = match (&self.keep_rule, self.repeat) {
            (Some(r), f) if f == original_freq && self.original.as_ref().is_some_and(|o| o.start.date() == self.date) => r.clone(),
            (_, f) => calendar::simple_rule(f, self.date),
        };
        let mut reminders = self.reminders.clone();
        reminders.sort();
        reminders.dedup();
        Ok(Event {
            calendar: self.calendar, title: self.title.trim().into(), location: self.location.trim().into(), notes: self.notes.trim().into(),
            all_day: self.all_day, start, end, rrule, reminders, ..base
        })
    }
}

type Loaded = Result<(PathBuf, Option<SystemTime>, Snapshot), calendar::Error>;

pub struct CalendarPage {
    password: String,
    remember: bool,
    /// Sauvegarde lue (et ce qui l'a produite), ou l'erreur.
    data: Option<Loaded>,
    loading: Option<Arc<Mutex<Option<Loaded>>>>,
    /// Mot de passe entré dans la fenêtre (s'il n'est pas retenu)
    session_password: Option<String>,
    last_check: Option<Instant>,
    month: NaiveDate,
    selected: NaiveDate,
    editor: Option<Editor>,
    message: Option<String>,
}

impl Default for CalendarPage {
    fn default() -> Self {
        let today = Local::now().date_naive();
        CalendarPage {
            password: String::new(), remember: true, data: None, loading: None, session_password: None, last_check: None,
            month: today.with_day(1).unwrap(), selected: today, editor: None, message: None,
        }
    }
}

impl CalendarPage {
    fn password(&self) -> Option<String> {
        self.session_password.clone().or_else(calendar::saved_password)
    }

    /// Relit la sauvegarde si une plus récente est arrivée (vérifié toutes les 3 secondes).
    fn refresh(&mut self, store: &Store, ctx: &egui::Context) {
        if let Some(slot) = &self.loading {
            let done = slot.lock().unwrap().take();
            if let Some(r) = done {
                if let Ok((_, _, s)) = &r {
                    let n = calendar::acknowledge(s);
                    if n > 0 {
                        self.message = Some(format!("Le téléphone a pris {n} modification{} faite{} ici.", if n > 1 { "s" } else { "" }, if n > 1 { "s" } else { "" }));
                    }
                }
                if matches!(r, Err(calendar::Error::WrongPassword)) {
                    self.session_password = None;
                }
                self.data = Some(r);
                self.loading = None;
            }
            return;
        }
        if self.last_check.is_some_and(|t| t.elapsed().as_secs() < 3) {
            return;
        }
        self.last_check = Some(Instant::now());
        let Some(path) = store.latest(Source::Calendrimoi) else { return };
        let stamp = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
        if let Some(Ok((p, s, _))) = &self.data
            && *p == path && *s == stamp {
                return;
            }
        if matches!(self.data, Some(Err(calendar::Error::WrongPassword))) && self.session_password.is_none() && calendar::saved_password().is_none() {
            return;
        }
        let Some(pw) = self.password() else { return };
        let slot = Arc::new(Mutex::new(None));
        self.loading = Some(slot.clone());
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let r = std::fs::read(&path).map_err(|e| calendar::Error::Damaged(e.to_string())).and_then(|b| calendar::read(&b, &pw)).map(|s| (path, stamp, s));
            *slot.lock().unwrap() = Some(r);
            ctx.request_repaint();
        });
    }

    pub fn show(&mut self, ui: &mut egui::Ui, store: &Store) {
        let ctx = ui.ctx().clone();
        self.refresh(store, &ctx);
        ctx.request_repaint_after(std::time::Duration::from_secs(3));
        look::title(ui, "Calendrier");
        if store.latest(Source::Calendrimoi).is_none() {
            look::subtitle(ui, "Les rendez-vous de Calendrimoi, sur l'ordinateur.");
            ui.add_space(16.0);
            card(ui, |ui| {
                card_title(ui, "Pas encore de calendrier reçu", None);
                ui.label("1. Sur le téléphone, dans Calendrimoi › Réglages › Sauvegarde : choisissez un mot de passe (la sauvegarde se met à jour toute seule).");
                ui.label("2. Dans DomoTech sur le téléphone : ajoutez Calendrimoi aux applis envoyées (dossier Téléchargements › Calendrimoi).");
                ui.label("3. Le calendrier apparaît ici dès le premier envoi. Ce que vous ajoutez ici part ensuite sur le téléphone tout seul.");
            });
            return;
        }
        match &self.data {
            None if self.password().is_none() => return self.password_form(ui, None),
            None => {
                ui.add_space(20.0);
                ui.horizontal(|ui| { ui.spinner(); ui.label("Lecture du calendrier…"); });
                return;
            }
            Some(Err(calendar::Error::WrongPassword)) if self.loading.is_none() => return self.password_form(ui, Some("Mot de passe incorrect.".into())),
            Some(Err(e)) if !matches!(e, calendar::Error::WrongPassword) => {
                let msg = e.to_string();
                card(ui, |ui| { ui.colored_label(pal(ui).bad, format!("Impossible de lire le calendrier : {msg}")); });
                return;
            }
            _ => {}
        }
        let Some(Ok((_, _, snap))) = &self.data else {
            ui.spinner();
            return;
        };
        let snap = snap.clone();
        // Essais (version de développement) : ouvre le formulaire d'un rendez-vous
        if cfg!(debug_assertions) && self.editor.is_none() && self.message.is_none()
            && let Ok(t) = std::env::var("ENTREPOT_CALENDRIER_ESSAI") {
                let mut ed = match snap.events.iter().find(|e| e.title == t) { Some(e) => Editor::edit(e, true), None => Editor::new(&snap, self.selected) };
                if ed.original.is_none() { ed.title = t; }
                self.editor = Some(ed);
                self.message = Some(String::new());
            }
        self.calendar(ui, &snap);
    }

    fn password_form(&mut self, ui: &mut egui::Ui, error: Option<String>) {
        let p = pal(ui);
        look::subtitle(ui, "La sauvegarde de Calendrimoi est chiffrée.");
        ui.add_space(16.0);
        card(ui, |ui| {
            card_title(ui, "Mot de passe de sauvegarde", None);
            ui.label("C'est celui choisi dans Calendrimoi › Réglages › Sauvegarde. Il sert à lire le calendrier ici, et à chiffrer ce que vous y ajoutez pour le téléphone.");
            ui.add_space(8.0);
            let field = ui.add(egui::TextEdit::singleline(&mut self.password).password(true).hint_text("Mot de passe").desired_width(300.0));
            look::toggle(ui, &mut self.remember, "Le retenir dans le trousseau de l'ordinateur (nécessaire pour envoyer vos ajouts au téléphone)");
            if let Some(e) = error {
                ui.colored_label(p.bad, e);
            }
            ui.add_space(4.0);
            let go = look::primary(ui, "Ouvrir").clicked() || (field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)));
            if go && !self.password.is_empty() {
                let pw = std::mem::take(&mut self.password);
                if self.remember
                    && let Some(e) = calendar::keyring_entry() {
                        let _ = e.set_password(&pw);
                    }
                self.session_password = Some(pw);
                self.data = None;
                self.last_check = None;
            }
        });
    }

    fn calendar(&mut self, ui: &mut egui::Ui, snap: &Snapshot) {
        let p = pal(ui);
        let today = Local::now().date_naive();
        let waiting = calendar::waiting_uids(snap);
        // Où en est-on avec le téléphone
        let mut status = match snap.created {
            Some(t) => format!("Calendrier du téléphone au {} à {}.", t.date().format("%d/%m"), hm(t)),
            None => "Calendrier du téléphone.".into(),
        };
        if !waiting.is_empty() {
            status += &format!(" {} modification{} faite{} ici partira au téléphone à son prochain passage (DomoTech, même Wi-Fi).",
                waiting.len(), if waiting.len() > 1 { "s" } else { "" }, if waiting.len() > 1 { "s" } else { "" })
                .replace("partira", if waiting.len() > 1 { "partiront" } else { "partira" });
        }
        look::subtitle(ui, &status);
        if calendar::saved_password().is_none() {
            ui.colored_label(p.warn, "Mot de passe non retenu : vos ajouts ne pourront partir au téléphone que s'il est retenu dans le trousseau.");
        }
        if let Some(m) = &self.message {
            ui.colored_label(p.good, m);
        }
        ui.add_space(10.0);

        // Barre : mois, navigation, nouveau
        ui.horizontal(|ui| {
            if ui.add(egui::Button::new("‹").min_size(Vec2::new(32.0, 30.0))).on_hover_text("Mois précédent").clicked() {
                self.month = self.month - Months::new(1);
            }
            ui.label(RichText::new(cap(&format!("{} {}", MONTHS[self.month.month0() as usize], self.month.year()))).size(17.0).semibold());
            if ui.add(egui::Button::new("›").min_size(Vec2::new(32.0, 30.0))).on_hover_text("Mois suivant").clicked() {
                self.month = self.month + Months::new(1);
            }
            if (self.month != today.with_day(1).unwrap() || self.selected != today) && ui.add(egui::Button::new(RichText::new("Aujourd'hui").color(p.accent)).frame(false)).clicked() {
                self.month = today.with_day(1).unwrap();
                self.selected = today;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if snap.calendars.iter().any(|c| c.can_edit()) && look::primary(ui, "+ Nouveau rendez-vous").clicked() {
                    self.editor = Some(Editor::new(snap, self.selected));
                }
            });
        });
        ui.add_space(8.0);

        let first = self.month - Duration::days(self.month.weekday().num_days_from_monday() as i64);
        let last = first + Duration::days(41);
        let events = calendar::merged(snap);
        let occs = calendar::occurrences(snap, &events, first, last);
        let days = calendar::by_day(&occs, first, last);

        let wide = ui.available_width() > 760.0;
        let grid_w = if wide { (ui.available_width() - 14.0) * 0.64 } else { ui.available_width() };
        let mut clicked_day = None;
        let mut open_new = None;
        let layout = if wide { egui::Layout::left_to_right(egui::Align::Min) } else { egui::Layout::top_down(egui::Align::Min) };
        ui.with_layout(layout, |ui| {
            ui.vertical(|ui| {
                ui.set_width(grid_w);
                let gap = 4.0;
                let cw = ((grid_w - gap * 6.0) / 7.0).floor();
                ui.spacing_mut().item_spacing = Vec2::new(gap, gap);
                ui.horizontal(|ui| {
                    for d in DAYS {
                        ui.add_sized([cw, 18.0], egui::Label::new(RichText::new(cap(&d[..3])).size(11.5).color(p.weak).semibold()));
                    }
                });
                for w in 0..6 {
                    ui.horizontal(|ui| {
                        for i in 0..7 {
                            let d = first + Duration::days(w * 7 + i);
                            let (rect, resp) = ui.allocate_exact_size(Vec2::new(cw, 84.0), Sense::click());
                            let painter = ui.painter_at(rect);
                            let in_month = d.month() == self.month.month();
                            let bg = if d == self.selected { p.accent_soft } else if resp.hovered() { p.track } else { p.card };
                            painter.rect_filled(rect, 8.0, bg);
                            let num_color = if d == today { p.accent } else if in_month { p.text } else { p.weak };
                            painter.text(rect.left_top() + Vec2::new(7.0, 5.0), egui::Align2::LEFT_TOP, d.day().to_string(),
                                egui::FontId::proportional(if d == today { 14.5 } else { 13.0 }), num_color);
                            if let Some(list) = days.get(&d) {
                                let max = 3usize;
                                for (k, o) in list.iter().take(max).enumerate() {
                                    let y = rect.top() + 26.0 + k as f32 * 17.0;
                                    let c = color(o.color());
                                    painter.circle_filled(egui::pos2(rect.left() + 10.0, y + 7.0), 3.5, c);
                                    let label = if o.event.all_day || o.start.date() != d { o.event.title.clone() } else { format!("{} {}", hm(o.start), o.event.title) };
                                    // Une ligne, coupée au bord de la case (le dessin est limité à la case)
                                    painter.text(egui::pos2(rect.left() + 18.0, y), egui::Align2::LEFT_TOP, label, egui::FontId::proportional(11.5), if in_month { p.text } else { p.weak });
                                }
                                if list.len() > max {
                                    painter.text(egui::pos2(rect.left() + 18.0, rect.top() + 26.0 + max as f32 * 17.0), egui::Align2::LEFT_TOP,
                                        format!("+{}", list.len() - max), egui::FontId::proportional(11.0), p.weak);
                                }
                            }
                            if resp.clicked() {
                                clicked_day = Some(d);
                            }
                            if resp.double_clicked() {
                                open_new = Some(d);
                            }
                            resp.on_hover_text("Double-clic : nouveau rendez-vous ce jour-là");
                        }
                    });
                }
            });
            ui.add_space(14.0);
            ui.vertical(|ui| {
                self.day_panel(ui, snap, &days, &waiting);
            });
        });
        if let Some(d) = clicked_day {
            self.selected = d;
            if let Some(ed) = self.editor.as_mut().filter(|e| e.original.is_none()) {
                // Formulaire ouvert : le jour touché devient sa date
                let span = (ed.last_day - ed.date).num_days();
                ed.date = d;
                ed.last_day = d + Duration::days(span);
            }
            if d.month() != self.month.month() {
                self.month = d.with_day(1).unwrap();
            }
        }
        if let Some(d) = open_new
            && snap.calendars.iter().any(|c| c.can_edit()) {
                self.editor = Some(Editor::new(snap, d));
            }
        self.editor_window(ui.ctx(), snap);
    }

    fn day_panel(&mut self, ui: &mut egui::Ui, snap: &Snapshot, days: &std::collections::BTreeMap<NaiveDate, Vec<Occ>>, waiting: &std::collections::HashSet<String>) {
        let p = pal(ui);
        let list = match days.get(&self.selected) {
            Some(l) => l.clone(),
            None => {
                // Jour hors de la grille : calculé à part
                let ev = calendar::merged(snap);
                calendar::occurrences(snap, &ev, self.selected, self.selected)
            }
        };
        card(ui, |ui| {
            card_title(ui, &day_long(self.selected), None);
            if list.is_empty() {
                ui.label(RichText::new("Rien de prévu.").color(p.weak));
            }
            for o in &list {
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(Vec2::new(4.0, 36.0), Sense::hover());
                    ui.painter().rect_filled(r, 2.0, color(o.color()));
                    ui.vertical(|ui| {
                        ui.label(RichText::new(&o.event.title).size(14.5).semibold());
                        let when = if o.event.all_day {
                            let (a, b) = o.days();
                            if a == b { "Toute la journée".to_string() } else { format!("Du {} au {}", a.format("%d/%m"), b.format("%d/%m")) }
                        } else if o.end.date() != o.start.date() {
                            format!("{} → {} {}", hm(o.start), o.end.format("%d/%m"), hm(o.end))
                        } else {
                            format!("{} – {}", hm(o.start), hm(o.end))
                        };
                        let mut sub = vec![when];
                        if let Some(c) = &o.cal { sub.push(c.name.clone()) } else { sub.push("Jour férié".into()) }
                        ui.label(RichText::new(sub.join(" · ")).size(12.0).color(p.weak));
                        if !o.event.location.is_empty() {
                            ui.label(RichText::new(format!("Lieu : {}", o.event.location)).size(12.0).color(p.weak));
                        }
                        if let Some(r) = calendar::Rrule::parse(&o.event.rrule) {
                            ui.label(RichText::new(format!("Répétition : {}", r.describe())).size(12.0).color(p.weak));
                        }
                        if !o.event.reminders.is_empty() && !o.event.all_day {
                            ui.label(RichText::new(format!("Rappels : {}", o.event.reminders.iter().map(|m| reminder_label(*m)).collect::<Vec<_>>().join(", "))).size(12.0).color(p.weak));
                        }
                        if !o.event.notes.is_empty() {
                            ui.label(RichText::new(&o.event.notes).size(12.0).color(p.weak));
                        }
                        if waiting.contains(&o.event.uid) {
                            ui.label(RichText::new("En attente du téléphone").size(12.0).color(p.warn));
                        }
                        if o.cal.as_ref().is_some_and(Cal::can_edit) {
                            ui.horizontal(|ui| {
                                if ui.small_button("Modifier").clicked() {
                                    let on_phone = snap.events.iter().any(|e| e.uid == o.event.uid);
                                    self.editor = Some(Editor::edit(&o.event, on_phone));
                                }
                                if !o.event.rrule.is_empty() && ui.small_button("Retirer cette date").on_hover_text("La série continue, sans ce jour-là").clicked() {
                                    let mut e = o.event.clone();
                                    e.exdates.push(o.start.date());
                                    calendar::save_event(e);
                                    self.message = Some("Date retirée de la série.".into());
                                }
                            });
                        } else if o.cal.as_ref().is_some_and(|c| !c.can_edit()) {
                            ui.label(RichText::new("Abonnement en lecture seule").size(11.5).color(p.weak));
                        }
                    });
                });
            }
        });
        // À venir (deux semaines)
        ui.add_space(10.0);
        let today = Local::now().date_naive();
        let ev = calendar::merged(snap);
        let next: Vec<Occ> = calendar::occurrences(snap, &ev, today, today + Duration::days(14))
            .into_iter()
            .filter(|o| o.end > Local::now().naive_local())
            .take(8)
            .collect();
        card(ui, |ui| {
            card_title(ui, "À venir", Some("les deux prochaines semaines"));
            if next.is_empty() {
                ui.label(RichText::new("Rien de prévu.").color(p.weak));
            }
            for o in next {
                let line = format!("{} · {}{}", cap(&format!("{} {}", &DAYS[o.start.weekday().num_days_from_monday() as usize][..3], o.start.day())),
                    if o.event.all_day { String::new() } else { format!("{} ", hm(o.start)) }, o.event.title);
                let r = ui.add(egui::Label::new(RichText::new(line).color(if o.is_holiday() { p.weak } else { p.text })).sense(Sense::click()));
                if r.on_hover_text("Voir ce jour").clicked() {
                    self.selected = o.start.date();
                    self.month = o.start.date().with_day(1).unwrap();
                }
            }
        });
    }

    fn editor_window(&mut self, ctx: &egui::Context, snap: &Snapshot) {
        let Some(ed) = self.editor.as_mut() else { return };
        let mut open = true;
        let mut close = false;
        let mut saved: Option<String> = None;
        let title = if ed.original.is_some() { "Modifier le rendez-vous" } else { "Nouveau rendez-vous" };
        egui::Window::new(title).open(&mut open).collapsible(false).resizable(false).default_width(420.0).anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO).show(ctx, |ui| {
            let p = pal(ui);
            ui.spacing_mut().item_spacing.y = 8.0;
            let t = ui.add(egui::TextEdit::singleline(&mut ed.title).hint_text("Titre (ex. : Dentiste)").desired_width(f32::INFINITY).font(egui::TextStyle::Heading));
            if ed.original.is_none() && ed.title.is_empty() {
                t.request_focus();
            }
            let editable: Vec<&Cal> = snap.calendars.iter().filter(|c| c.can_edit()).collect();
            if editable.len() > 1 {
                ui.horizontal_wrapped(|ui| {
                    for c in editable {
                        let sel = c.id == ed.calendar;
                        look::dot(ui, color(c.color), 5.0);
                        if ui.selectable_label(sel, RichText::new(&c.name).color(if sel { p.text } else { p.weak })).clicked() {
                            ed.calendar = c.id;
                        }
                        ui.add_space(6.0);
                    }
                });
            }
            look::toggle(ui, &mut ed.all_day, "Toute la journée");
            ui.horizontal(|ui| {
                let span = (ed.last_day - ed.date).num_days();
                if ui.small_button("‹").on_hover_text("Jour précédent").clicked() { ed.date -= Duration::days(1); ed.last_day = ed.date + Duration::days(span); }
                ui.label(RichText::new(day_long(ed.date)).semibold());
                if ui.small_button("›").on_hover_text("Jour suivant").clicked() { ed.date += Duration::days(1); ed.last_day = ed.date + Duration::days(span); }
                if ed.original.is_none() {
                    ui.label(RichText::new("(ou cliquez un jour du mois)").size(11.5).color(p.weak));
                }
            });
            if ed.all_day {
                ui.horizontal(|ui| {
                    ui.label("Jusqu'au");
                    if ui.small_button("−").clicked() && ed.last_day > ed.date { ed.last_day -= Duration::days(1); }
                    ui.label(ed.last_day.max(ed.date).format("%d/%m/%Y").to_string());
                    if ui.small_button("+").clicked() { ed.last_day = ed.last_day.max(ed.date) + Duration::days(1); }
                });
            } else {
                ui.horizontal(|ui| {
                    ui.label("De");
                    ui.add(egui::TextEdit::singleline(&mut ed.start).desired_width(72.0).hint_text("9:00"));
                    ui.label("à");
                    ui.add(egui::TextEdit::singleline(&mut ed.end).desired_width(72.0).hint_text("10:00"));
                    for m in [30, 60, 90, 120] {
                        if ui.small_button(if m < 60 { format!("{m} min") } else if m % 60 == 0 { format!("{} h", m / 60) } else { "1 h 30".into() }).clicked()
                            && let Some(s) = Editor::time(&ed.start) {
                                let e = s + Duration::minutes(m);
                                ed.end = format!("{}:{:02}", e.hour(), e.minute());
                            }
                    }
                });
            }
            ui.horizontal_wrapped(|ui| {
                ui.label("Répéter :");
                for (f, l) in [(None, "Jamais"), (Some(Freq::Daily), "Chaque jour"), (Some(Freq::Weekly), "Chaque semaine"), (Some(Freq::Monthly), "Chaque mois"), (Some(Freq::Yearly), "Chaque année")] {
                    if ui.selectable_label(ed.repeat == f, l).clicked() {
                        ed.repeat = f;
                    }
                }
            });
            if !ed.all_day {
                ui.horizontal_wrapped(|ui| {
                    ui.label("Rappels :");
                    for m in [15, 30, 60, 1440, 2880] {
                        let on = ed.reminders.contains(&m);
                        if ui.selectable_label(on, reminder_label(m)).clicked() {
                            if on { ed.reminders.retain(|x| *x != m) } else { ed.reminders.push(m) }
                        }
                    }
                });
            }
            ui.add(egui::TextEdit::singleline(&mut ed.location).hint_text("Lieu (adresse, ville…)").desired_width(f32::INFINITY));
            ui.add(egui::TextEdit::multiline(&mut ed.notes).hint_text("Notes").desired_rows(2).desired_width(f32::INFINITY));
            if let Some(e) = &ed.error {
                ui.colored_label(p.bad, e);
            }
            ui.horizontal(|ui| {
                if look::primary(ui, "Enregistrer").clicked() {
                    match ed.build() {
                        Ok(e) => {
                            saved = Some(e.title.clone());
                            calendar::save_event(e);
                            close = true;
                        }
                        Err(m) => ed.error = Some(m),
                    }
                }
                if ui.button("Annuler").clicked() {
                    close = true;
                }
                if let Some(o) = &ed.original {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ed.ask_delete {
                            if ui.button(RichText::new("Oui, supprimer").color(p.bad)).clicked() {
                                calendar::delete_event(&o.uid, ed.on_phone);
                                saved = Some(String::new());
                                close = true;
                            }
                            ui.label(if o.rrule.is_empty() { "Supprimer ?" } else { "Toute la série ?" });
                        } else if ui.button(RichText::new("Supprimer").color(p.bad)).clicked() {
                            ed.ask_delete = true;
                        }
                    });
                }
            });
            ui.label(RichText::new("Enregistré ici tout de suite, puis envoyé au téléphone à son prochain passage.").size(11.5).color(p.weak));
        });
        if let Some(t) = saved {
            self.message = Some(if t.is_empty() { "Supprimé : le téléphone le retirera à son prochain passage.".into() } else { format!("« {t} » enregistré : il partira au téléphone à son prochain passage.") });
        }
        if close || !open {
            self.editor = None;
        }
    }
}

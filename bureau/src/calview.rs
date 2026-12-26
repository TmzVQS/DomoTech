//! Page « Calendrier » : Calendrimoi sur l'ordinateur. Rendez-vous écrit en une phrase, vues Mois / Semaine / Jour /
//! Agenda / Année, recherche, temps de trajet. Ce qui est changé ici part au téléphone à son prochain passage.

use crate::caledit::{self, color, Done, Editor};
use crate::calendar::{self, Cal, Event, Occ, Opened, Snapshot};
use crate::calfmt::{self, cap, day_long, day_plain, hm, month_year, weekday, when, when_label, DAYS, MONTHS};
use crate::calsettings::{self, Settings};
use crate::habits::{self, Habit};
use crate::look::{self, card, card_title, pal, Weight};
use crate::phrase::{self, Parsed};
use crate::reminders;
use crate::state::Shared;
use crate::store::{Source, Store};
use crate::travel;
use crate::tripui;
use chrono::{Datelike, Duration, Local, Months, NaiveDate, NaiveDateTime, NaiveTime, Timelike};
use eframe::egui::{self, Align2, Color32, FontId, RichText, Sense, Stroke, Vec2};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::Instant;

#[derive(Clone, Copy, Debug, PartialEq)]
enum View {
    Month,
    Week,
    Day,
    Agenda,
    Year,
}

const VIEWS: [(View, &str, &str); 5] =
    [(View::Month, "Mois", "mois"), (View::Week, "Semaine", "semaine"), (View::Day, "Jour", "jour"), (View::Agenda, "Agenda", "agenda"), (View::Year, "Année", "annee")];

type Days = Arc<BTreeMap<NaiveDate, Vec<Occ>>>;

/// Ce qui se calcule à partir de la sauvegarde : refait seulement quand elle, les ajouts d'ici ou les réglages changent.
#[derive(Default)]
struct Cache {
    key: Option<(usize, u64, BTreeMap<i64, bool>, i64)>,
    snap: Arc<Snapshot>,
    events: Arc<Vec<Event>>,
    habits: Arc<Vec<Habit>>,
    waiting: Arc<HashSet<String>>,
    /// Lieux déjà utilisés, du plus récent au plus ancien.
    places: Arc<Vec<String>>,
    days: HashMap<(NaiveDate, NaiveDate), Days>,
    found: Option<(String, Arc<Vec<Occ>>)>,
}

impl Cache {
    fn update(&mut self, src: &Arc<Snapshot>, set: &Settings) {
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
    fn days(&mut self, from: NaiveDate, to: NaiveDate) -> Days {
        if self.days.len() > 24 {
            self.days.clear();
        }
        let (snap, events) = (self.snap.clone(), self.events.clone());
        self.days.entry((from, to)).or_insert_with(|| Arc::new(calendar::by_day(&calendar::occurrences(&snap, &events, from, to), from, to))).clone()
    }

    fn search(&mut self, q: &str) -> Arc<Vec<Occ>> {
        if let Some((k, l)) = &self.found
            && k == q {
                return l.clone();
            }
        let l = Arc::new(habits::search(&self.snap, &self.events, q, Local::now().date_naive()));
        self.found = Some((q.to_string(), l.clone()));
        l
    }
}

/// Rendez-vous regardé dans sa fenêtre, et la question posée (modifier ou supprimer une série).
struct Detail {
    occ: Occ,
    ask: Option<Ask>,
}

#[derive(Clone, Copy, PartialEq)]
enum Ask {
    Edit,
    Delete,
}

type Slot = Arc<Mutex<Option<Result<Opened, calendar::Error>>>>;

pub struct CalendarPage {
    password: String,
    remember: bool,
    data: Option<Result<Opened, calendar::Error>>,
    loading: Option<Slot>,
    /// Mot de passe entré dans la fenêtre (s'il n'est pas retenu)
    session_password: Option<String>,
    last_check: Option<Instant>,
    view: View,
    selected: NaiveDate,
    editor: Option<Editor>,
    detail: Option<Detail>,
    message: Option<String>,
    /// Rendez-vous écrit en une phrase.
    phrase: String,
    /// Jour et heure habituels appliqués (« Pas comme d'habitude » les retire pour ce titre).
    use_habit: bool,
    habit_title: String,
    search: String,
    options: bool,
    agenda_days: i64,
    cache: Cache,
}

impl Default for CalendarPage {
    fn default() -> Self {
        let dev = |k: &str| std::env::var(k).ok().filter(|_| cfg!(debug_assertions));
        let view = dev("ENTREPOT_VUE_ESSAI").unwrap_or_else(|| calsettings::get().view);
        CalendarPage {
            password: String::new(), remember: true, data: None, loading: None, session_password: None, last_check: None,
            view: VIEWS.iter().find(|v| v.2 == view).map(|v| v.0).unwrap_or(View::Month), selected: dev("ENTREPOT_JOUR_ESSAI").and_then(|d| d.parse().ok()).unwrap_or_else(|| Local::now().date_naive()),
            editor: None, detail: None, message: None, phrase: dev("ENTREPOT_PHRASE_ESSAI").unwrap_or_default(), use_habit: true, habit_title: String::new(),
            search: dev("ENTREPOT_RECHERCHE_ESSAI").unwrap_or_default(), options: dev("ENTREPOT_OPTIONS_ESSAI").is_some(), agenda_days: 60, cache: Cache::default(),
        }
    }
}

/// Une phrase comprise, complétée par les habitudes.
struct Proposal {
    editor: Editor,
    parsed: Parsed,
    /// Jour ou heure pris dans les habitudes (ou qui le seraient).
    predicted: Vec<String>,
    /// Durée et lieu repris des habitudes.
    from_habit: Vec<String>,
}

fn propose(snap: &Snapshot, all: &[Habit], day: NaiveDate, parsed: &Parsed, use_habit: bool, now: NaiveDateTime) -> Proposal {
    let mut p = caledit::on_chosen_day(parsed, day);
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

/// Le texte avec ce qui a été compris en couleur.
fn highlighted(ui: &egui::Ui, text: &str, p: &Parsed, font: FontId) -> egui::text::LayoutJob {
    let c = pal(ui);
    let mut job = egui::text::LayoutJob::default();
    let on = |i: usize| p.spans.iter().any(|s| s.contains(&i));
    let chars: Vec<(usize, char)> = text.chars().enumerate().collect();
    for run in chars.chunk_by(|a, b| on(a.0) == on(b.0)) {
        let lit = on(run[0].0);
        let mut f = egui::TextFormat::simple(font.clone(), if lit { c.accent } else { c.text });
        if lit { f.background = c.accent_soft; }
        job.append(&run.iter().map(|x| x.1).collect::<String>(), 0.0, f);
    }
    job
}

/// Pastille cliquable (habitudes, villes).
fn chip(ui: &mut egui::Ui, text: &str, sub: &str) -> bool {
    let p = pal(ui);
    let label = if sub.is_empty() { text.to_string() } else { format!("{text}  ·  {sub}") };
    ui.add(egui::Button::new(RichText::new(label).color(p.accent)).fill(p.accent_soft).stroke(Stroke::NONE).corner_radius(12)).clicked()
}

/// Place de chaque rendez-vous du jour côte à côte : (colonne, nombre de colonnes).
fn lanes(list: &[(NaiveDateTime, NaiveDateTime)]) -> Vec<(usize, usize)> {
    let mut out = vec![(0, 1); list.len()];
    let mut order: Vec<usize> = (0..list.len()).collect();
    order.sort_by_key(|i| (list[*i].0, std::cmp::Reverse(list[*i].1)));
    let mut group: Vec<usize> = vec![];
    let mut ends: Vec<NaiveDateTime> = vec![];
    for i in order {
        let (s, e) = list[i];
        if ends.iter().all(|x| *x <= s) {
            for g in group.drain(..) { out[g].1 = ends.len().max(1); }
            ends.clear();
        }
        match ends.iter().position(|x| *x <= s) {
            Some(l) => { ends[l] = e; out[i].0 = l; }
            None => { out[i].0 = ends.len(); ends.push(e); }
        }
        group.push(i);
    }
    for g in group { out[g].1 = ends.len().max(1); }
    out
}

/// Largeur sous laquelle la recherche passe sous les vues.
const TOOLBAR: f32 = 700.0;

/// Hauteur de fenêtre qui reste sous la barre de navigation. Volontairement indépendante du défilement et de ce qui
/// s'ouvre au-dessus (phrase, options) : les cases ne changent pas de taille pendant qu'on écrit.
fn room(ui: &egui::Ui) -> f32 {
    ui.ctx().content_rect().height() - if ui.available_width() < TOOLBAR { 333.0 } else { 295.0 }
}

/// Bords de 7 colonnes qui remplissent exactement `width` (au pixel près, sans reste à droite) : (début, largeur).
fn columns(width: f32, gap: f32) -> [(f32, f32); 7] {
    let x = |i: usize| (i as f32 * (width + gap) / 7.0).round();
    std::array::from_fn(|i| (x(i), x(i + 1) - gap - x(i)))
}

/// Semaines à montrer pour un mois (4 à 6) : pas de ligne entière du mois suivant.
fn weeks(month: NaiveDate) -> i64 {
    let last = month + Months::new(1) - Duration::days(1);
    ((last - monday(month)).num_days() + 7) / 7
}

fn monday(d: NaiveDate) -> NaiveDate {
    d - Duration::days(d.weekday().num_days_from_monday() as i64)
}

fn plural(n: usize) -> &'static str {
    if n > 1 { "s" } else { "" }
}

impl CalendarPage {
    fn password(&self) -> Option<String> {
        self.session_password.clone().or_else(calendar::saved_password)
    }

    /// Montre un jour (rappel cliqué).
    pub fn go_to(&mut self, day: NaiveDate) {
        self.selected = day;
        self.search.clear();
        if self.view == View::Year {
            self.view = View::Month;
        }
    }

    /// Relit la sauvegarde si une plus récente est arrivée (vérifié toutes les 3 secondes).
    fn refresh(&mut self, store: &Store, ctx: &egui::Context) {
        if let Some(slot) = &self.loading {
            let done = slot.lock().unwrap().take();
            if let Some(r) = done {
                if let Ok((_, _, s)) = &r {
                    let n = calendar::acknowledge(s);
                    if n > 0 {
                        self.message = Some(format!("Le téléphone a pris {n} modification{0} faite{0} ici.", plural(n)));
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
        if matches!(self.data, Some(Err(calendar::Error::WrongPassword))) && self.password().is_none() {
            return;
        }
        let Some(pw) = self.password() else { return };
        let slot = Arc::new(Mutex::new(None));
        self.loading = Some(slot.clone());
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let r = calendar::open(&path, &pw);
            *slot.lock().unwrap() = Some(r);
            ctx.request_repaint();
        });
    }

    pub fn show(&mut self, ui: &mut egui::Ui, store: &Store, shared: &Arc<Shared>) {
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
        let set = calsettings::get();
        self.cache.update(&snap.clone(), &set);
        self.dev_window();
        self.calendar(ui, &set, shared);
    }

    /// Essais (version de développement) : ouvre un rendez-vous ou le formulaire.
    fn dev_window(&mut self) {
        if !cfg!(debug_assertions) || self.editor.is_some() || self.detail.is_some() || self.message.is_some() {
            return;
        }
        let today = Local::now().date_naive();
        let snap = self.cache.snap.clone();
        let find = |t: &str| calendar::occurrences(&snap, &self.cache.events, today, today + Duration::days(60)).into_iter().find(|o| o.event.title == t);
        if let Ok(t) = std::env::var("ENTREPOT_DETAIL_ESSAI") {
            self.detail = find(&t).map(|occ| Detail { occ, ask: None });
            self.message = Some(String::new());
        } else if let Ok(t) = std::env::var("ENTREPOT_CALENDRIER_ESSAI") {
            self.editor = Some(match find(&t) {
                Some(o) => Editor::edit(&o.event, true, None),
                None => { let mut ed = Editor::on_day(&snap, self.selected); ed.title = t; ed }
            });
            self.message = Some(String::new());
        }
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
                if self.remember {
                    calendar::remember_password(&pw);
                }
                self.session_password = Some(pw);
                self.data = None;
                self.last_check = None;
            }
        });
    }

    fn calendar(&mut self, ui: &mut egui::Ui, set: &Settings, shared: &Arc<Shared>) {
        let p = pal(ui);
        let snap = self.cache.snap.clone();
        let waiting = self.cache.waiting.len();
        // Où en est-on avec le téléphone
        let mut status = match snap.created {
            Some(t) => format!("Calendrier du téléphone au {} à {}.", t.date().format("%d/%m"), hm(t)),
            None => "Calendrier du téléphone.".into(),
        };
        if waiting > 0 {
            status += &format!(" {waiting} modification{0} faite{0} ici {1} au téléphone à son prochain passage (DomoTech, même Wi-Fi).", plural(waiting), if waiting > 1 { "partiront" } else { "partira" });
        }
        look::subtitle(ui, &status);
        if calendar::saved_password().is_none() {
            ui.colored_label(p.warn, "Mot de passe non retenu : vos ajouts ne pourront partir au téléphone que s'il est retenu dans le trousseau.");
        }
        if let Some(m) = self.message.as_ref().filter(|m| !m.is_empty()) {
            ui.colored_label(p.good, m);
        }
        ui.add_space(10.0);
        let can_add = snap.calendars.iter().any(Cal::can_edit);
        if can_add {
            self.phrase_card(ui, &snap, set);
            ui.add_space(12.0);
        }

        // Vues, recherche, options
        let full = ui.available_width();
        ui.horizontal_wrapped(|ui| {
            let before = self.view;
            look::segmented(ui, &mut self.view, &VIEWS.map(|v| (v.0, v.1)));
            if self.view != before {
                self.search.clear();
                calsettings::update(|s| s.view = VIEWS.iter().find(|v| v.0 == self.view).unwrap().2.into());
            }
            // Étroit : la recherche prend sa propre ligne, avec « Options » au bout
            let width = ui.available_width();
            let search = if full < TOOLBAR {
                ui.end_row();
                full - 130.0 - if self.search.is_empty() { 0.0 } else { 90.0 }
            } else { (width - 210.0).clamp(90.0, 190.0) };
            ui.add(look::field(ui, &mut self.search).hint_text("Rechercher").desired_width(search));
            if !self.search.is_empty() && ui.button("Effacer").clicked() { self.search.clear(); }
            if ui.selectable_label(self.options, "Options").on_hover_text("Calendriers affichés, départ habituel, rappels").clicked() { self.options = !self.options; }
        });
        ui.add_space(8.0);
        if self.options {
            self.options_card(ui, &snap, set, shared);
            ui.add_space(10.0);
        }
        if self.search.trim().is_empty() {
            self.navigation(ui, &snap, can_add);
            ui.add_space(8.0);
            match self.view {
                View::Month => self.month(ui, &snap),
                View::Week => { let m = monday(self.selected); self.timeline(ui, &snap, &(0..7).map(|i| m + Duration::days(i)).collect::<Vec<_>>()) }
                View::Day => self.timeline(ui, &snap, &[self.selected]),
                View::Agenda => self.agenda(ui),
                View::Year => self.year(ui),
            }
        } else {
            self.results(ui);
        }
        self.windows(ui.ctx(), &snap, set);
    }

    /// Mois ou semaine montrés, flèches, « Aujourd'hui », nouveau rendez-vous.
    fn navigation(&mut self, ui: &mut egui::Ui, snap: &Snapshot, can_add: bool) {
        let p = pal(ui);
        let today = Local::now().date_naive();
        let step = |d: NaiveDate, s: i64| match self.view {
            View::Month => { let m = d.with_day(1).unwrap(); if s > 0 { m + Months::new(1) } else { m - Months::new(1) } }
            View::Week => d + Duration::days(7 * s),
            View::Day => d + Duration::days(s),
            View::Agenda => d + Duration::days(30 * s),
            View::Year => { let y = NaiveDate::from_ymd_opt(d.year(), 1, 1).unwrap(); if s > 0 { y + Months::new(12) } else { y - Months::new(12) } }
        };
        let narrow = ui.available_width() < 620.0;
        let title = match self.view {
            View::Month => month_year(self.selected),
            View::Year => self.selected.year().to_string(),
            View::Day => day_long(self.selected),
            View::Agenda => format!("À partir du {}", day_plain(self.selected)),
            View::Week => {
                let (a, b) = (monday(self.selected), monday(self.selected) + Duration::days(6));
                let first = if a.month() == b.month() { a.day().to_string() } else { format!("{} {}", a.day(), MONTHS[a.month0() as usize]) };
                let short = format!("Du {first} au {} {}", b.day(), MONTHS[b.month0() as usize]);
                if narrow { short } else { format!("{short} {} · semaine {}", b.year(), a.iso_week().week()) }
            }
        };
        // Ce qui tient à côté du titre : le bouton entier, le bouton court, ou une deuxième ligne
        let title_w = ui.painter().layout_no_wrap(title.clone(), FontId::new(17.0, look::semibold()), p.text).size().x;
        let left = title_w + 100.0 + if self.selected != today { 120.0 } else { 0.0 };
        let room = ui.available_width() - left;
        let new_label = if room > 215.0 { "+ Nouveau rendez-vous" } else { "+ Nouveau" };
        if room < 120.0 {
            ui.horizontal(|ui| {
                if ui.add(egui::Button::new("‹").min_size(Vec2::new(32.0, 30.0))).on_hover_text("Avant").clicked() { self.selected = step(self.selected, -1); }
                if ui.add(egui::Button::new("›").min_size(Vec2::new(32.0, 30.0))).on_hover_text("Après").clicked() { self.selected = step(self.selected, 1); }
                ui.add(egui::Label::new(RichText::new(title).size(17.0).semibold()).truncate());
            });
            ui.horizontal(|ui| {
                if self.selected != today && ui.button(RichText::new("Aujourd'hui").color(p.accent)).clicked() { self.selected = today; }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if can_add && look::primary(ui, "+ Nouveau rendez-vous").clicked() { self.editor = Some(Editor::on_day(snap, self.selected)); }
                });
            });
            return;
        }
        ui.horizontal(|ui| {
            if ui.add(egui::Button::new("‹").min_size(Vec2::new(32.0, 30.0))).on_hover_text("Avant").clicked() { self.selected = step(self.selected, -1); }
            ui.label(RichText::new(title).size(17.0).semibold());
            if ui.add(egui::Button::new("›").min_size(Vec2::new(32.0, 30.0))).on_hover_text("Après").clicked() { self.selected = step(self.selected, 1); }
            if self.selected != today && ui.add(egui::Button::new(RichText::new("Aujourd'hui").color(p.accent)).frame(false)).clicked() { self.selected = today; }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if can_add && look::primary(ui, new_label).clicked() {
                    self.editor = Some(Editor::on_day(snap, self.selected));
                }
            });
        });
    }

    // ---------- Rendez-vous en une phrase ----------

    /// « Dentiste de Lyon à Paris mardi de 8h à 10h » : compris au fil de la frappe, ajouté avec Entrée.
    fn phrase_card(&mut self, ui: &mut egui::Ui, snap: &Snapshot, set: &Settings) {
        let p = pal(ui);
        let (mut add, mut more) = (false, false);
        let mut write: Option<String> = None;
        let now = Local::now().naive_local();
        let all = self.cache.habits.clone();
        let input = egui::Id::unique("phrase-rdv");
        card(ui, |ui| {
            let mut layouter = |ui: &egui::Ui, buf: &dyn egui::TextBuffer, _wrap: f32| {
                let mut job = highlighted(ui, buf.as_str(), &phrase::parse_cached(buf.as_str()), FontId::proportional(16.0));
                job.wrap.max_width = f32::INFINITY;
                ui.fonts_mut(|f| f.layout_job(job))
            };
            let field = ui.add(egui::TextEdit::singleline(&mut self.phrase).id(input).font(FontId::proportional(16.0)).background_color(p.track).margin(egui::Margin::symmetric(10, 8))
                .desired_width(f32::INFINITY).hint_text("Écrivez le rendez-vous : Dentiste de Lyon à Paris mardi de 8h à 10h").layouter(&mut layouter));
            if field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) { add = true; }
            if field.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape)) { self.phrase.clear(); }
            let empty = self.phrase.trim().is_empty();
            if empty && !field.has_focus() && !field.lost_focus() { return; }

            let parsed = phrase::parse_cached(&self.phrase);
            if parsed.title != self.habit_title {
                self.habit_title = parsed.title.clone();
                self.use_habit = true;
            }
            let prop = propose(snap, &all, self.selected, &parsed, self.use_habit, now);

            // Ville en train d'être écrite, sinon titres habituels
            let city = phrase::city_being_typed(&self.phrase);
            let typing = city.is_some();
            if let Some((at, cities)) = city {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("Ville :").size(12.0).color(p.weak));
                    for c in cities {
                        if chip(ui, c, "") { write = Some(format!("{}{c} ", self.phrase.chars().take(at).collect::<String>())); }
                    }
                });
            } else {
                let titles = habits::suggest(&all, &parsed, now, 5);
                if !titles.is_empty() {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(if empty { "Vos habitudes :" } else if parsed.title.is_empty() { "C'est peut-être :" } else { "Compléter :" }).size(12.0).color(p.weak));
                        for h in titles {
                            let time = h.usual_time.filter(|_| parsed.time.is_none() && !h.all_day).map(calfmt::clock);
                            let length = (h.duration_min > 0 && !h.all_day).then(|| calfmt::duration(h.duration_min));
                            let sub = time.iter().chain(length.iter()).cloned().collect::<Vec<_>>().join(" · ");
                            if chip(ui, &h.title, &sub) {
                                // Ce qui a été compris reste, et l'heure habituelle s'ajoute
                                let chars: Vec<char> = self.phrase.chars().collect();
                                let rest = parsed.spans.iter().map(|s| chars[s.clone()].iter().collect::<String>().trim().to_string()).collect::<Vec<_>>().join(" ");
                                let at = time.filter(|_| !empty).map(|t| format!("à {t}")).unwrap_or_default();
                                write = Some([h.title.as_str(), &rest, &at].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" ") + " ");
                            }
                        }
                    });
                }
            }
            if empty { return; }

            ui.add_space(4.0);
            match prop.editor.build(snap) {
                Ok(e) => {
                    ui.label(RichText::new(&e.title).size(15.0).semibold());
                    ui.label(format!("{} · {}", day_long(e.start.date()), when_label(&e)));
                    if let Some(r) = calendar::Rrule::parse(&e.rrule) { ui.label(format!("Répétition : {}", r.describe())); }
                    if !e.location.is_empty() { ui.label(format!("Lieu : {}", e.location)); }
                    if !e.reminders.is_empty() { ui.label(RichText::new(format!("Rappel : {}", e.reminders.iter().map(|m| calfmt::reminder(*m, e.all_day)).collect::<Vec<_>>().join(", "))).color(p.weak)); }
                    let from = travel::departure(&e.departure, set.home(snap));
                    if !e.location.is_empty() && typing {
                        ui.label(RichText::new("Finissez le nom de la ville pour voir le temps de trajet.").size(12.5).color(p.weak));
                    } else if !e.location.is_empty() {
                        tripui::trip_info(ui, "phrase", from, &e.location, (!e.all_day).then_some(e.start), set.mode(snap, &e.travel_mode), 0.9);
                    } else if !e.departure.is_empty() {
                        ui.label(RichText::new(format!("Départ : {} (ajoutez un lieu : « à Nice »)", e.departure)).color(p.weak));
                    }
                    if !prop.from_habit.is_empty() { ui.label(RichText::new(format!("Comme d'habitude : {}", prop.from_habit.join(" · "))).size(12.0).color(p.weak)); }
                }
                Err(_) if prop.parsed.title.is_empty() => { ui.label(RichText::new("Ajoutez un titre, par exemple « Dentiste ».").color(p.weak)); }
                Err(m) => { ui.colored_label(p.bad, m); }
            }
            for h in &parsed.hints { ui.colored_label(p.warn, h); }
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                if look::primary(ui, "Ajouter").clicked() { add = true; }
                if ui.button("Plus d'options").on_hover_text("Ouvre le formulaire déjà rempli : adresse, calendrier, rappels, notes…").clicked() { more = true; }
                if ui.button("Effacer").clicked() { self.phrase.clear(); }
                if !prop.predicted.is_empty() {
                    // « le mardi à 9h30 »
                    let what = prop.predicted.iter().map(|w| if w.starts_with("le ") { w.clone() } else { format!("à {w}") }).collect::<Vec<_>>().join(" ");
                    if self.use_habit {
                        if ui.button("Pas comme d'habitude").on_hover_text(format!("Retirer : {what}")).clicked() { self.use_habit = false; }
                    } else if ui.button(format!("Comme d'habitude : {what}")).clicked() {
                        self.use_habit = true;
                    }
                }
            });
        });
        if let Some(t) = write {
            // Le curseur se remet à la fin, prêt à continuer
            let mut st = egui::TextEdit::load_state(ui.ctx(), input).unwrap_or_default();
            st.cursor.set_char_range(Some(egui::text::CCursorRange::one(egui::text::CCursor::new(t.chars().count()))));
            st.store(ui.ctx(), input);
            ui.memory_mut(|m| m.request_focus(input));
            self.phrase = t;
            return;
        }
        if !(add || more) || self.phrase.trim().is_empty() { return; }
        let ed = propose(snap, &all, self.selected, &phrase::parse_cached(&self.phrase), self.use_habit, now).editor;
        if more {
            self.editor = Some(ed);
            self.phrase.clear();
        } else if let Ok(e) = ed.build(snap) {
            self.message = Some(format!("« {} » ajouté : {} · {}. Il partira au téléphone à son prochain passage.", e.title, day_long(e.start.date()), when_label(&e)));
            self.selected = e.start.date();
            calendar::save_event(e);
            self.phrase.clear();
        }
    }

    // ---------- Options ----------

    fn options_card(&mut self, ui: &mut egui::Ui, snap: &Snapshot, set: &Settings, shared: &Arc<Shared>) {
        let p = pal(ui);
        card(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            card_title(ui, "Calendriers affichés", Some("sur cet ordinateur seulement"));
            ui.horizontal_wrapped(|ui| {
                for c in &snap.calendars {
                    let mut on = c.visible;
                    look::dot(ui, color(c.color), 5.0);
                    if ui.checkbox(&mut on, &c.name).changed() { calsettings::update(|s| { s.shown.insert(c.id, on); }); }
                    ui.add_space(6.0);
                }
            });
            card_title(ui, "Temps de trajet", Some("départ habituel et façon de se déplacer"));
            let mut home = set.home(snap).to_string();
            if travel::is_here(&home) { home.clear(); }
            if tripui::place_field(ui, "habituel", &mut home, "Votre ville ou votre adresse", "", &self.cache.places) {
                calsettings::update(|s| s.home = Some(home.clone()));
            }
            if let Some(m) = tripui::mode_picker(ui, set.mode(snap, "")) { calsettings::update(|s| s.mode = Some(m.id().into())); }
            if set.home.is_some() || set.mode.is_some() {
                if look::link(ui, "Reprendre ceux de Calendrimoi").clicked() { calsettings::update(|s| { s.home = None; s.mode = None; }); }
            } else {
                ui.label(RichText::new("Repris de Calendrimoi. Un changement ici ne vaut que pour cet ordinateur.").size(12.0).color(p.weak));
            }
            card_title(ui, "Rappels sur cet ordinateur", None);
            let mut on = set.reminders;
            if look::toggle(ui, &mut on, "Prévenir avant les rendez-vous").changed() { calsettings::update(|s| s.reminders = on); }
            if on {
                let (mut leave, mut early) = (set.leave(snap), set.early(snap));
                if look::toggle(ui, &mut leave, "Dire quand il est l'heure de partir (rendez-vous avec un lieu)").changed() { calsettings::update(|s| s.leave = Some(leave)); }
                if leave && look::toggle(ui, &mut early, "Et aussi 15 minutes avant de partir").changed() { calsettings::update(|s| s.early = Some(early)); }
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Essayer").clicked() { reminders::try_one(shared.clone(), ui.ctx().clone()); }
                    let open = if cfg!(target_os = "linux") { "tant que DomoTech est ouvert, même réduit" } else { "tant que DomoTech tourne, même fenêtre fermée" };
                    ui.label(RichText::new(format!("Les rappels arrivent {open}. Le téléphone continue aussi de prévenir.")).size(12.0).color(p.weak));
                });
            }
            ui.label(RichText::new("Les adresses et les trajets viennent d'OpenStreetMap : seuls le départ et le lieu lui sont envoyés, sans rien qui vous identifie.").size(12.0).color(p.weak));
        });
    }

    // ---------- Vues ----------

    fn open(&mut self, o: &Occ) {
        self.detail = Some(Detail { occ: o.clone(), ask: None });
    }

    fn month(&mut self, ui: &mut egui::Ui, snap: &Snapshot) {
        let p = pal(ui);
        let today = Local::now().date_naive();
        let month = self.selected.with_day(1).unwrap();
        let first = monday(month);
        let weeks = weeks(month);
        let days = self.cache.days(first, first + Duration::days(weeks * 7 - 1));
        // Le détail du jour se met à côté seulement si les cases restent assez larges pour être lues ; sinon dessous
        let full = ui.available_width();
        let wide = full >= 900.0;
        let side = if wide { (full * 0.3).clamp(250.0, 340.0) } else { 0.0 };
        let grid_w = if wide { full - side - 14.0 } else { full };
        const GAP: f32 = 4.0;
        // Les semaines remplissent la hauteur de la fenêtre ; dessous, on laisse dépasser le détail du jour
        let free = room(ui) - 22.0 - if wide { 32.0 } else { 60.0 };
        let ch = (free / weeks as f32 - GAP).floor().clamp(72.0, 150.0);
        let cols = columns(grid_w, GAP);
        // Cases étroites : le titre seul, sur un fond de couleur (l'heure est dans l'infobulle et le détail du jour)
        let compact = cols[0].1 < 104.0;
        let mut clicked_day = None;
        let mut open_new = None;
        let selected = self.selected;
        let grid = |ui: &mut egui::Ui| {
            ui.spacing_mut().item_spacing = Vec2::new(GAP, GAP);
            let (head, _) = ui.allocate_exact_size(Vec2::new(grid_w, 18.0), Sense::hover());
            for ((x, w), d) in cols.iter().zip(DAYS) {
                ui.painter().text(egui::pos2(head.left() + x + w / 2.0, head.center().y), Align2::CENTER_CENTER, cap(&d[..3]), FontId::new(11.5, look::semibold()), p.weak);
            }
            for w in 0..weeks {
                ui.horizontal(|ui| {
                    for (i, (_, cw)) in cols.iter().enumerate() {
                        let d = first + Duration::days(w * 7 + i as i64);
                        let (rect, resp) = ui.allocate_exact_size(Vec2::new(*cw, ch), Sense::click());
                        let painter = ui.painter_at(rect);
                        let in_month = d.month() == month.month();
                        let bg = if d == selected { p.accent_soft } else if resp.hovered() { p.track } else { p.card };
                        painter.rect_filled(rect, 8.0, bg);
                        let num_color = if d == today { p.accent } else if in_month { p.text } else { p.weak };
                        painter.text(rect.left_top() + Vec2::new(7.0, 5.0), Align2::LEFT_TOP, d.day().to_string(), FontId::proportional(if d == today { 14.5 } else { 13.0 }), num_color);
                        let list = days.get(&d).map(Vec::as_slice).unwrap_or_default();
                        let label = |o: &Occ| if o.event.all_day || o.start.date() != d { o.event.title.clone() } else { format!("{} {}", hm(o.start), o.event.title) };
                        // Autant de rendez-vous que la case en contient ; la dernière ligne dit combien il en reste
                        const LINE: f32 = 17.0;
                        let fits = (((ch - 28.0) / LINE).floor() as usize).max(1);
                        let shown = if list.len() > fits { fits - 1 } else { list.len() };
                        let text = if in_month { p.text } else { p.weak };
                        for (k, o) in list.iter().take(shown).enumerate() {
                            let y = rect.top() + 26.0 + k as f32 * LINE;
                            let c = color(o.color());
                            if compact {
                                let bar = egui::Rect::from_min_size(egui::pos2(rect.left() + 3.0, y), Vec2::new(cw - 6.0, LINE - 2.0));
                                painter.rect_filled(bar, 4, c.gamma_multiply(if in_month { 0.24 } else { 0.12 }));
                                let g = look::elided(&painter, &o.event.title, FontId::proportional(10.5), text, bar.width() - 6.0, 1);
                                painter.galley(egui::pos2(bar.left() + 3.0, bar.center().y - g.size().y / 2.0), g, text);
                            } else {
                                painter.circle_filled(egui::pos2(rect.left() + 10.0, y + 7.0), 3.5, c);
                                let g = look::elided(&painter, &label(o), FontId::proportional(11.5), text, cw - 18.0 - 5.0, 1);
                                painter.galley(egui::pos2(rect.left() + 18.0, y), g, text);
                            }
                        }
                        if list.len() > shown {
                            let more = list.len() - shown;
                            let more = if compact { format!("+{more}") } else { format!("+{more} autre{}", plural(more)) };
                            painter.text(egui::pos2(rect.left() + if compact { 6.0 } else { 18.0 }, rect.top() + 26.0 + shown as f32 * LINE), Align2::LEFT_TOP, more, FontId::proportional(11.0), p.weak);
                        }
                        if resp.clicked() { clicked_day = Some(d); }
                        if resp.double_clicked() { open_new = Some(d); }
                        resp.on_hover_ui(|ui| {
                            for o in list { ui.label(label(o)); }
                            ui.label(RichText::new("Double-clic : nouveau rendez-vous ce jour-là").size(12.0).color(p.weak));
                        });
                    }
                });
            }
        };
        if wide {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 14.0;
                ui.allocate_ui_with_layout(Vec2::new(grid_w, 0.0), egui::Layout::top_down(egui::Align::Min), grid);
                ui.allocate_ui_with_layout(Vec2::new(side, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                    ui.set_width(side);
                    self.day_card(ui);
                    ui.add_space(10.0);
                    self.next_card(ui);
                });
            });
        } else {
            ui.scope(grid);
            ui.add_space(10.0);
            if full >= 560.0 {
                // Assez de place pour les deux cartes côte à côte
                let half = (full - 12.0) / 2.0;
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
                    ui.allocate_ui_with_layout(Vec2::new(half, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| self.day_card(ui));
                    ui.allocate_ui_with_layout(Vec2::new(half, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| self.next_card(ui));
                });
            } else {
                self.day_card(ui);
                ui.add_space(10.0);
                self.next_card(ui);
            }
        }
        if let Some(d) = clicked_day {
            self.selected = d;
            if let Some(ed) = &mut self.editor { ed.pick_day(d); }
        }
        if let Some(d) = open_new
            && snap.calendars.iter().any(Cal::can_edit) {
                self.editor = Some(Editor::on_day(snap, d));
            }
    }

    /// Un rendez-vous dans une liste ; cliquer l'ouvre.
    fn row(&mut self, ui: &mut egui::Ui, o: &Occ) {
        let p = pal(ui);
        let waiting = self.cache.waiting.contains(&o.event.uid);
        let r = ui.scope(|ui| {
            ui.horizontal(|ui| {
                let (bar, _) = ui.allocate_exact_size(Vec2::new(4.0, 34.0), Sense::hover());
                ui.painter().rect_filled(bar, 2.0, color(o.color()));
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.add(egui::Label::new(RichText::new(&o.event.title).size(14.5).semibold()).truncate().selectable(false));
                    let mut sub = vec![cap(&when(o.event.all_day, o.start, o.end))];
                    if o.is_holiday() { sub = vec!["Jour férié".into()]; }
                    if !o.event.location.is_empty() { sub.push(o.event.location.clone()); }
                    ui.add(egui::Label::new(RichText::new(sub.join(" · ")).size(12.0).color(p.weak)).truncate().selectable(false));
                    if waiting { ui.label(RichText::new("En attente du téléphone").size(12.0).color(p.warn)); }
                });
            });
        }).response.interact(Sense::click());
        if !o.is_holiday() {
            if r.hovered() { ui.painter().rect_filled(r.rect.expand(3.0), 6, p.accent_soft); }
            if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() { self.open(o); }
        }
    }

    /// Le jour choisi, en détail.
    fn day_card(&mut self, ui: &mut egui::Ui) {
        let p = pal(ui);
        let day = self.selected;
        let list = self.cache.days(day, day).get(&day).cloned().unwrap_or_default();
        card(ui, |ui| {
            card_title(ui, &day_long(day), None);
            if list.is_empty() { ui.label(RichText::new("Rien de prévu.").color(p.weak)); }
            for o in &list {
                ui.add_space(6.0);
                self.row(ui, o);
            }
        });
    }

    fn next_card(&mut self, ui: &mut egui::Ui) {
        let p = pal(ui);
        let now = Local::now().naive_local();
        let next: Vec<Occ> = self.cache.days(now.date(), now.date() + Duration::days(14)).iter()
            .flat_map(|(d, l)| l.iter().filter(move |o| o.start.date() == *d || *d == now.date())).filter(|o| o.end > now).take(8).cloned().collect();
        card(ui, |ui| {
            card_title(ui, "À venir", Some("les deux prochaines semaines"));
            if next.is_empty() { ui.label(RichText::new("Rien de prévu.").color(p.weak)); }
            for o in next {
                let day = cap(&format!("{} {}", &weekday(o.start.date())[..3], o.start.day()));
                let line = format!("{day} · {}{}", if o.event.all_day { String::new() } else { format!("{} ", hm(o.start)) }, o.event.title);
                let r = ui.add(egui::Label::new(RichText::new(line).color(if o.is_holiday() { p.weak } else { p.text })).truncate().sense(Sense::click()));
                if r.on_hover_text("Voir ce jour").clicked() { self.selected = o.start.date(); }
            }
        });
    }

    /// Semaine ou jour, heure par heure : cliquer un trou pour ajouter, un rendez-vous pour l'ouvrir.
    fn timeline(&mut self, ui: &mut egui::Ui, snap: &Snapshot, days: &[NaiveDate]) {
        const HOUR: f32 = 46.0;
        // Fenêtre étroite : les heures prennent moins de place, les jours en gagnent
        let left = if ui.available_width() < 560.0 { 34.0 } else { 44.0 };
        let p = pal(ui);
        let now = Local::now().naive_local();
        let map = self.cache.days(days[0], days[days.len() - 1]);
        let cw = ((ui.available_width() - left - 12.0) / days.len() as f32).floor();
        let free = room(ui);
        let mut opened: Option<Occ> = None;
        let mut new_at: Option<NaiveDateTime> = None;
        let mut picked = None;
        card(ui, |ui| {
            let cw = cw - 36.0 / days.len() as f32;
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            // Jours, puis ce qui dure toute la journée
            let top = ui.cursor().top();
            ui.horizontal_top(|ui| {
                ui.add_space(left);
                // Bandeaux « toute la journée » : bas et sans grandes marges, pour que le titre se lise même étroit
                ui.spacing_mut().button_padding = Vec2::new(4.0, 2.0);
                ui.spacing_mut().interact_size.y = 20.0;
                for d in days {
                    ui.allocate_ui_with_layout(Vec2::new(cw, 24.0), egui::Layout::top_down(egui::Align::Center), |ui| {
                        ui.set_width(cw);
                        if days.len() > 1 {
                            let c = if *d == now.date() { p.accent } else if *d == self.selected { p.text } else { p.weak };
                            let r = ui.add(egui::Label::new(RichText::new(if cw < 62.0 { format!("{} {}", cap(&weekday(*d)[..1]), d.day()) } else { format!("{} {}", cap(&weekday(*d)[..3]), d.day()) }).color(c).semibold()).sense(Sense::click()));
                            if r.on_hover_text("Voir ce jour").clicked() { picked = Some(*d); }
                        }
                        for o in map.get(d).into_iter().flatten().filter(|o| o.event.all_day) {
                            let c = color(o.color());
                            let b = egui::Button::new(RichText::new(&o.event.title).size(11.5).color(p.text)).fill(c.gamma_multiply(0.22)).stroke(Stroke::NONE).corner_radius(5).truncate().min_size(Vec2::new(cw - 4.0, 18.0));
                            if ui.add(b).on_hover_text(&o.event.title).clicked() && !o.is_holiday() { opened = Some(o.clone()); }
                            ui.add_space(2.0);
                        }
                    });
                }
            });
            ui.add_space(4.0);
            let height = (free - (ui.cursor().top() - top) - 68.0).clamp(260.0, 24.0 * HOUR);
            // Ouvre sur la matinée, ou plus tôt s'il y a un rendez-vous avant
            let earliest = map.iter().flat_map(|(d, l)| l.iter().filter(move |o| !o.event.all_day && o.start.date() == *d)).map(|o| o.start.hour()).min().unwrap_or(8).min(8);
            egui::ScrollArea::vertical().id_salt(("heures", days[0], days.len())).max_height(height).min_scrolled_height(height).auto_shrink(false).vertical_scroll_offset_once(ui, ("defile", days[0], days.len()), earliest as f32 * HOUR - 8.0).show(ui, |ui| {
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(left + cw * days.len() as f32, 24.0 * HOUR), Sense::click());
                let painter = ui.painter_at(rect);
                let line = Stroke::new(1.0, p.border);
                for h in 0..24 {
                    let y = rect.top() + h as f32 * HOUR;
                    painter.hline(rect.left() + left..=rect.right(), y, line);
                    if h > 0 { painter.text(egui::pos2(rect.left() + left - 8.0, y), Align2::RIGHT_CENTER, format!("{h}h"), FontId::proportional(11.0), p.weak); }
                }
                let mut over = false;
                for (i, d) in days.iter().enumerate() {
                    let x = rect.left() + left + i as f32 * cw;
                    painter.vline(x, rect.y_range(), line);
                    let (d0, d1) = (d.and_time(NaiveTime::MIN), d.and_time(NaiveTime::MIN) + Duration::days(1));
                    let list: Vec<&Occ> = map.get(d).into_iter().flatten().filter(|o| !o.event.all_day).collect();
                    // Au moins une demi-heure à l'écran, pour rester lisible
                    let spans: Vec<_> = list.iter().map(|o| { let s = o.start.max(d0); (s, o.end.min(d1).max(s + Duration::minutes(30))) }).collect();
                    for ((o, (s, e)), (lane, n)) in list.iter().zip(&spans).zip(lanes(&spans)) {
                        let y = |t: NaiveDateTime| rect.top() + ((t - d0).num_minutes() as f32 / 60.0 * HOUR).min(24.0 * HOUR);
                        let w = (cw - 4.0) / n as f32;
                        let r = egui::Rect::from_min_max(egui::pos2(x + 2.0 + lane as f32 * w, y(*s) + 1.0), egui::pos2(x + 2.0 + (lane + 1) as f32 * w - 2.0, y(*e) - 1.0));
                        let c = color(o.color());
                        let resp = ui.interact(r, egui::Id::unique((&o.event.uid, o.start, i)), Sense::click());
                        over |= resp.hovered();
                        painter.rect_filled(r, 5, p.card);
                        painter.rect_filled(r, 5, c.gamma_multiply(if resp.hovered() { 0.38 } else { 0.24 }));
                        painter.rect_filled(egui::Rect::from_min_size(r.min, Vec2::new(3.0, r.height())), 2, c);
                        let inside = ui.painter_at(r.shrink2(Vec2::new(2.0, 0.0)));
                        // Case étroite : petite police, début seulement, et « … » plutôt que des lettres coupées
                        let tight = r.width() < 84.0;
                        let at = r.min + Vec2::new(if tight { 5.0 } else { 8.0 }, 3.0);
                        let width = r.right() - 3.0 - at.x;
                        let size = if tight { 11.0 } else { 12.5 };
                        let rows = ((r.height() - 5.0) / (size * 1.25)).floor() as usize;
                        let g = look::elided(&painter, &o.event.title, FontId::proportional(size), p.text, width, rows);
                        let below = g.size().y;
                        inside.galley(at, g, p.text);
                        if r.height() > below + 18.0 {
                            let place = if o.event.location.is_empty() || days.len() > 1 { String::new() } else { format!(" · {}", o.event.location) };
                            let hours = if tight { hm(o.start) } else { format!("{}{place}", when(false, o.start, o.end)) };
                            let g = look::elided(&painter, &hours, FontId::proportional(11.0), p.weak, width, 1);
                            inside.galley(at + Vec2::new(0.0, below + 1.0), g, p.weak);
                        }
                        if resp.on_hover_text(format!("{}\n{}", o.event.title, when(false, o.start, o.end))).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() { opened = Some((*o).clone()); }
                    }
                    if *d == now.date() {
                        let y = rect.top() + (now.num_seconds_from_midnight() as f32 / 3600.0) * HOUR;
                        painter.hline(x..=x + cw, y, Stroke::new(1.5, p.bad));
                        painter.circle_filled(egui::pos2(x, y), 3.5, p.bad);
                    }
                }
                // Un trou : à la demi-heure
                let at = |pos: egui::Pos2| {
                    let i = ((pos.x - rect.left() - left) / cw).floor();
                    let half = ((pos.y - rect.top()) / HOUR * 2.0).floor() as u32;
                    (i >= 0.0 && (i as usize) < days.len() && half < 48).then(|| days[i as usize].and_hms_opt(half / 2, half % 2 * 30, 0).unwrap())
                };
                if !over && opened.is_none() && resp.clicked() { new_at = resp.interact_pointer_pos().and_then(at); }
            });
        });
        if let Some(d) = picked { self.selected = d; self.view = View::Day; }
        if let Some(o) = opened { self.open(&o); }
        if let Some(t) = new_at.filter(|_| snap.calendars.iter().any(Cal::can_edit)) {
            self.selected = t.date();
            self.editor = Some(Editor::new(snap, t));
        }
    }

    /// Liste des jours où il y a quelque chose.
    fn agenda(&mut self, ui: &mut egui::Ui) {
        let p = pal(ui);
        let from = self.selected;
        let days = self.cache.days(from, from + Duration::days(self.agenda_days));
        card(ui, |ui| {
            if days.is_empty() { ui.label(RichText::new("Rien de prévu.").color(p.weak)); }
            let mut month = from.month();
            for (d, l) in days.iter() {
                if d.month() != month {
                    month = d.month();
                    ui.add_space(10.0);
                    ui.label(RichText::new(month_year(*d)).size(16.0).semibold());
                }
                ui.add_space(8.0);
                ui.label(RichText::new(day_long(*d)).color(if *d == Local::now().date_naive() { p.accent } else { p.weak }).semibold());
                for o in l {
                    ui.add_space(4.0);
                    self.row(ui, o);
                }
            }
            ui.add_space(10.0);
            if self.agenda_days < 700 && ui.button("Voir plus loin").clicked() { self.agenda_days += 90; }
        });
    }

    fn year(&mut self, ui: &mut egui::Ui) {
        let p = pal(ui);
        let today = Local::now().date_naive();
        let start = NaiveDate::from_ymd_opt(self.selected.year(), 1, 1).unwrap();
        let days = self.cache.days(start, start + Months::new(12) - Duration::days(1));
        let cols = ((ui.available_width() / 210.0).floor() as usize).clamp(2, 4);
        let w = ((ui.available_width() - 12.0 * (cols - 1) as f32) / cols as f32).floor();
        let mut go = None;
        for row in 0..12usize.div_ceil(cols) {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                for m in (row * cols..(row + 1) * cols).take_while(|m| *m < 12) {
                    let month = start + Months::new(m as u32);
                    let cell = (w - 20.0) / 7.0;
                    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 34.0 + 6.0 * 22.0 + 8.0), Sense::click());
                    let painter = ui.painter_at(rect);
                    painter.rect_filled(rect, 12, p.card);
                    painter.text(rect.min + Vec2::new(12.0, 10.0), Align2::LEFT_TOP, cap(MONTHS[m]), FontId::new(14.0, look::semibold()), if month.month() == today.month() && month.year() == today.year() { p.accent } else { p.text });
                    let first = monday(month);
                    let mut hovered = None;
                    for i in 0..42 {
                        let d = first + Duration::days(i);
                        if d.month() != month.month() { continue; }
                        let c = rect.min + Vec2::new(10.0 + (i % 7) as f32 * cell + cell / 2.0, 34.0 + (i / 7) as f32 * 22.0 + 10.0);
                        let area = egui::Rect::from_center_size(c, Vec2::new(cell, 22.0));
                        let list = days.get(&d);
                        if resp.hover_pos().is_some_and(|q| area.contains(q)) { hovered = Some(d); painter.circle_filled(c, 10.0, p.track); }
                        if d == today { painter.circle_filled(c, 10.0, p.accent); }
                        let holiday = list.is_some_and(|l| l.iter().any(Occ::is_holiday));
                        painter.text(c, Align2::CENTER_CENTER, d.day().to_string(), FontId::proportional(11.5), if d == today { Color32::WHITE } else if holiday { p.warn } else { p.text });
                        for (k, o) in list.into_iter().flatten().filter(|o| !o.is_holiday()).take(3).enumerate() {
                            painter.circle_filled(c + Vec2::new(k as f32 * 5.0 - 4.0, 9.5), 1.8, color(o.color()));
                        }
                    }
                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() { go = Some((hovered.unwrap_or(month), hovered.is_some())); }
                }
            });
            // Même écart en hauteur qu'en largeur
            ui.add_space(12.0 - ui.spacing().item_spacing.y);
        }
        if let Some((d, day)) = go {
            self.selected = d;
            self.view = if day { View::Day } else { View::Month };
        }
    }

    fn results(&mut self, ui: &mut egui::Ui) {
        let p = pal(ui);
        let list = self.cache.search(self.search.trim());
        let today = Local::now().date_naive();
        card(ui, |ui| {
            if habits::search_words(&self.search).is_empty() {
                ui.label(RichText::new("Écrivez au moins deux lettres : titre, lieu ou notes.").color(p.weak));
                return;
            }
            if list.is_empty() { ui.label(RichText::new("Rien trouvé (de deux ans en arrière à deux ans en avant).").color(p.weak)); }
            let mut last: Option<(NaiveDate, bool)> = None;
            for o in list.iter() {
                let (d, past) = (o.start.date(), o.end.date() < today);
                if last.map(|l| l.1) != Some(past) {
                    ui.add_space(6.0);
                    ui.label(RichText::new(if past { "Passés" } else { "À venir" }).size(16.0).semibold());
                }
                if last != Some((d, past)) { ui.label(RichText::new(day_long(d)).color(p.weak).semibold()); }
                last = Some((d, past));
                self.row(ui, o);
                ui.add_space(4.0);
            }
        });
    }

    // ---------- Fenêtres ----------

    fn windows(&mut self, ctx: &egui::Context, snap: &Snapshot, set: &Settings) {
        self.detail_window(ctx, snap, set);
        let places = self.cache.places.clone();
        let Some(ed) = &mut self.editor else { return };
        match ed.window(ctx, snap, set, &places) {
            None => {}
            Some(d) => {
                self.editor = None;
                match d {
                    Done::Saved(e) => {
                        self.selected = e.start.date();
                        self.message = Some(format!("« {} » enregistré : il partira au téléphone à son prochain passage.", e.title));
                    }
                    Done::Deleted => self.message = Some("Supprimé : le téléphone le retirera à son prochain passage.".into()),
                    Done::Closed => {}
                }
            }
        }
    }

    fn detail_window(&mut self, ctx: &egui::Context, snap: &Snapshot, set: &Settings) {
        let Some(det) = &mut self.detail else { return };
        let o = det.occ.clone();
        let e = &o.event;
        let on_phone = snap.events.iter().any(|x| x.uid == e.uid);
        let day = o.start.date();
        let series = !e.rrule.is_empty();
        let mut open = true;
        let mut close = false;
        let mut edit: Option<Editor> = None;
        let mut said: Option<&str> = None;
        egui::Window::new("Rendez-vous").id(egui::Id::unique("detail-rdv")).open(&mut open).collapsible(false).resizable(false).default_width(420.0)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO).show(ctx, |ui| {
                let p = pal(ui);
                ui.set_width((ctx.content_rect().width() - 60.0).min(420.0));
                ui.spacing_mut().item_spacing.y = 6.0;
                ui.horizontal(|ui| {
                    look::dot(ui, color(o.color()), 6.0);
                    ui.add(egui::Label::new(RichText::new(&e.title).size(21.0).semibold()).wrap());
                });
                if let Some(c) = &o.cal { ui.label(RichText::new(&c.name).size(12.5).color(p.weak)); }
                ui.label(format!("{} · {}", day_long(day), when(e.all_day, o.start, o.end)));
                ui.label(RichText::new(calfmt::relative(o.start, o.end, e.all_day, Local::now().naive_local())).color(p.accent));
                if let Some(r) = calendar::Rrule::parse(&e.rrule) { ui.label(format!("Répétition : {}", r.describe())); }
                if !e.reminders.is_empty() {
                    ui.label(format!("Rappels : {}", e.reminders.iter().map(|m| calfmt::reminder(*m, e.all_day)).collect::<Vec<_>>().join(", ")));
                }
                if !e.location.trim().is_empty() {
                    ui.separator();
                    ui.add(egui::Label::new(format!("Lieu : {}", e.location)).wrap());
                    let (from, mode) = (travel::departure(&e.departure, set.home(snap)), set.mode(snap, &e.travel_mode));
                    tripui::trip_info(ui, "detail", from, &e.location, (!e.all_day).then_some(o.start), mode, 0.0);
                    ui.horizontal(|ui| {
                        if ui.button("Y aller").on_hover_text("Ouvre l'itinéraire dans le navigateur (OpenStreetMap)").clicked() { crate::system::open_url(&travel::map_url(from, &e.location, mode)); }
                        if ui.button("Voir le plan").clicked() { crate::system::open_url(&travel::map_url("", &e.location, mode)); }
                        if ui.button("Copier l'adresse").clicked() { ui.ctx().copy_text(e.location.clone()); }
                    });
                }
                if !e.notes.is_empty() {
                    ui.separator();
                    egui::ScrollArea::vertical().max_height(140.0).show(ui, |ui| ui.add(egui::Label::new(&e.notes).wrap()));
                }
                if self.cache.waiting.contains(&e.uid) { ui.label(RichText::new("En attente du téléphone").size(12.0).color(p.warn)); }
                ui.separator();
                let can_edit = o.cal.as_ref().is_some_and(Cal::can_edit);
                if !can_edit { ui.label(RichText::new("Calendrier en lecture seule.").size(12.0).color(p.weak)); }
                match det.ask {
                    None => {
                        ui.horizontal(|ui| {
                            if can_edit && look::primary(ui, "Modifier").clicked() {
                                if series { det.ask = Some(Ask::Edit) } else { edit = Some(Editor::edit(e, on_phone, None)) }
                            }
                            let target = if can_edit { Some(e.calendar) } else { snap.calendars.iter().find(|c| c.id == snap.default_calendar && c.can_edit()).or(snap.calendars.iter().find(|c| c.can_edit())).map(|c| c.id) };
                            if let Some(cal) = target
                                && ui.button(if can_edit { "Dupliquer" } else { "Copier chez moi" }).clicked() {
                                    edit = Some(Editor::copy_of(&Event { rrule: String::new(), ..e.clone() }, o.start, cal));
                                }
                            if can_edit {
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if ui.button(RichText::new("Supprimer…").color(p.bad)).clicked() { det.ask = Some(Ask::Delete); }
                                });
                            }
                        });
                    }
                    Some(Ask::Edit) => {
                        ui.label("Ce rendez-vous se répète. Modifier :");
                        ui.horizontal_wrapped(|ui| {
                            if ui.button(format!("Seulement le {}", day_plain(day))).clicked() { edit = Some(Editor::edit(e, on_phone, Some(day))); }
                            if ui.button("Toute la série").clicked() { edit = Some(Editor::edit(e, on_phone, None)); }
                            if ui.button("Annuler").clicked() { det.ask = None; }
                        });
                    }
                    Some(Ask::Delete) => {
                        ui.label(if series { "Ce rendez-vous se répète. Supprimer :" } else { "Supprimer ce rendez-vous ?" });
                        ui.horizontal_wrapped(|ui| {
                            if series {
                                if ui.button(format!("Seulement le {}", day_plain(day))).clicked() { calendar::delete_occurrence(e, day); said = Some("Date retirée de la série."); }
                                if ui.button("Cette date et les suivantes").clicked() { calendar::delete_following(e, day, on_phone); said = Some("Série arrêtée avant cette date."); }
                            }
                            if ui.button(RichText::new(if series { "Toute la série" } else { "Oui, supprimer" }).color(p.bad)).clicked() {
                                calendar::delete_event(&e.uid, on_phone);
                                said = Some("Supprimé : le téléphone le retirera à son prochain passage.");
                            }
                            if ui.button("Annuler").clicked() { det.ask = None; }
                        });
                    }
                }
            });
        if let Some(m) = said {
            self.message = Some(m.into());
            close = true;
        }
        if let Some(ed) = edit {
            self.editor = Some(ed);
            close = true;
        }
        if close || !open || (self.editor.is_none() && ctx.input(|i| i.key_pressed(egui::Key::Escape))) {
            self.detail = None;
        }
    }
}

/// Position de départ du défilement, donnée une seule fois (ensuite on défile librement).
trait ScrollOnce {
    fn vertical_scroll_offset_once(self, ui: &egui::Ui, key: (&str, NaiveDate, usize), y: f32) -> Self;
}

impl ScrollOnce for egui::ScrollArea {
    fn vertical_scroll_offset_once(self, ui: &egui::Ui, key: (&str, NaiveDate, usize), y: f32) -> Self {
        let id = egui::Id::unique(key);
        let done = ui.data(|d| d.get_temp::<bool>(id).unwrap_or(false));
        ui.data_mut(|d| d.insert_temp(id, true));
        if done { self } else { self.vertical_scroll_offset(y.max(0.0)) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colonnes_sans_reste() {
        // Toutes les largeurs possibles : les cases vont jusqu'au bord et diffèrent d'un pixel au plus
        for width in 414..=1240 {
            let c = columns(width as f32, 4.0);
            assert_eq!(c[6].0 + c[6].1, width as f32);
            let (min, max) = c.iter().fold((f32::MAX, 0f32), |(a, b), x| (a.min(x.1), b.max(x.1)));
            assert!(max - min <= 1.0 && min >= 50.0, "{width} : {c:?}");
        }
    }

    #[test]
    fn semaines_du_mois() {
        let m = |y, m| weeks(NaiveDate::from_ymd_opt(y, m, 1).unwrap());
        assert_eq!(m(2027, 2), 4); // février de 28 jours commençant un lundi
        assert_eq!(m(2026, 12), 5);
        assert_eq!(m(2026, 8), 6); // 1er août un samedi, 31 un lundi
    }
    use crate::calendar::datetime;

    fn snap() -> Snapshot {
        Snapshot { calendars: vec![Cal { id: 3, name: "Perso".into(), color: 0, kind: "LOCAL".into(), read_only: false, visible: true }], default_duration: 60, ..Default::default() }
    }

    fn run(ctx: &egui::Context, size: Vec2, events: Vec<egui::Event>, f: impl FnMut(&mut egui::Ui)) {
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)), events, ..Default::default() };
        ctx.run_ui(input, f).textures_delta.clear();
    }

    /// Comme au clavier : cliquer dans le champ, écrire, Entrée. Le rendez-vous est enregistré et le champ vidé.
    #[test]
    fn ecrire_puis_entree() {
        let _seul = calendar::TEST_LOCK.lock().unwrap();
        let snap = snap();
        let ctx = egui::Context::default();
        look::install(&ctx);
        let mut page = CalendarPage::default();
        let pos = egui::pos2(200.0, 40.0);
        let click = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        let key = |k| egui::Event::Key { key: k, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() };
        // Sans lieu : l'essai n'interroge pas le réseau
        for events in [vec![], vec![egui::Event::PointerMoved(pos)], vec![click(true)], vec![click(false)], vec![egui::Event::Text("Garage de 8h à 10h".into())], vec![key(egui::Key::Enter)], vec![]] {
            run(&ctx, Vec2::new(900.0, 600.0), events, |ui| page.phrase_card(ui, &snap, &Settings::default()));
        }
        let saved = calendar::with_pending(|p| p.ops.iter().filter_map(|o| o.event.clone()).find(|e| e.title == "Garage"));
        calendar::with_pending(|p| p.ops.retain(|o| o.event.as_ref().is_none_or(|e| e.title != "Garage")));
        let e = saved.expect("enregistré");
        assert_eq!((hm(e.start).as_str(), hm(e.end).as_str()), ("8h", "10h"));
        assert!(page.phrase.is_empty() && page.message.is_some_and(|m| m.contains("Garage")));
    }

    #[test]
    fn habitudes_dans_la_phrase() {
        let snap = snap();
        let now = datetime("2026-12-04T14:00").unwrap();
        let ev = |start: &str| { let s = datetime(start).unwrap(); let mut ed = Editor::new(&snap, s); ed.title = "Dentiste".into(); let mut e = ed.build(&snap).unwrap(); e.end = s + Duration::minutes(45); e.location = "Nice".into(); e.reminders = vec![120]; e };
        let all = habits::habits(&snap, &[ev("2026-11-10T09:30"), ev("2026-11-17T09:30"), ev("2026-11-24T09:30")], now);
        let f = |s: &str, day: NaiveDate, on| { let p = propose(&snap, &all, day, &phrase::parse(s, now), on, now); let e = p.editor.build(&snap).unwrap(); (e.start.to_string(), (e.end - e.start).num_minutes(), e.location, e.reminders) };
        assert_eq!(f("Dentiste", now.date(), true), ("2026-12-08 09:30:00".into(), 45, "Nice".into(), vec![120]));
        // Autre jour choisi dans le calendrier : c'est lui qui compte
        let day = NaiveDate::from_ymd_opt(2026, 12, 17).unwrap();
        assert_eq!(f("Dentiste", day, true).0, "2026-12-17 09:30:00");
        assert_eq!(f("Dentiste", day, false).0, "2026-12-17 00:00:00");
        assert_eq!(f("Dentiste demain 11h à Cannes", day, true), ("2026-12-05 11:00:00".into(), 45, "Cannes".into(), vec![120]));
    }

    #[test]
    fn rendez_vous_cote_a_cote() {
        let t = |a: &str, b: &str| (datetime(&format!("2026-12-28T{a}")).unwrap(), datetime(&format!("2026-12-28T{b}")).unwrap());
        assert_eq!(lanes(&[t("09:00", "10:00"), t("09:30", "11:00"), t("10:00", "10:30"), t("14:00", "15:00")]), vec![(0, 2), (1, 2), (0, 2), (0, 1)]);
        assert!(lanes(&[]).is_empty());
    }

    /// Toutes les vues se dessinent, en grand et en petit, avec des rendez-vous qui se chevauchent, longs ou de nuit.
    #[test]
    fn toutes_les_vues() {
        let _seul = calendar::TEST_LOCK.lock().unwrap();
        let mut s = snap();
        s.show_holidays = true;
        let base = s.clone();
        let day = Local::now().date_naive();
        let mk = |uid: &str, from: NaiveDateTime, min: i64, rrule: &str| {
            let mut ed = Editor::new(&base, from);
            ed.title = format!("Rendez-vous très long numéro {uid} à Saint-Étienne");
            Event { uid: uid.into(), end: from + Duration::minutes(min), rrule: rrule.into(), ..ed.build(&base).unwrap() }
        };
        let at = |h, m| day.and_hms_opt(h, m, 0).unwrap();
        s.events = vec![mk("1", at(9, 0), 60, ""), mk("2", at(9, 30), 0, "FREQ=DAILY"), mk("3", at(22, 0), 600, "FREQ=WEEKLY"), mk("4", at(0, 0), 5000, "")];
        let mut whole = mk("5", at(0, 0), 1440, "FREQ=YEARLY");
        whole.all_day = true;
        s.events.push(whole);
        let ctx = egui::Context::default();
        look::install(&ctx);
        let mut page = CalendarPage::default();
        let set = Settings::default();
        let shared = Arc::new(Shared::new(None));
        page.cache.update(&Arc::new(s.clone()), &set);
        for size in [Vec2::new(1000.0, 800.0), Vec2::new(420.0, 480.0)] {
            for (v, ..) in VIEWS {
                page.view = v;
                page.options = v == View::Day;
                for _ in 0..2 { run(&ctx, size, vec![], |ui| page.calendar(ui, &set, &shared)); }
            }
            page.search = "saint etienne".into();
            run(&ctx, size, vec![], |ui| page.calendar(ui, &set, &shared));
            page.search.clear();
            let o = calendar::occurrences(&s, &s.events, day, day).into_iter().find(|o| o.event.uid == "2").unwrap();
            for ask in [None, Some(Ask::Edit), Some(Ask::Delete)] {
                page.detail = Some(Detail { occ: o.clone(), ask });
                run(&ctx, size, vec![], |ui| page.calendar(ui, &set, &shared));
            }
            page.detail = None;
            page.editor = Some(Editor::edit(&o.event, true, None));
            run(&ctx, size, vec![], |ui| page.calendar(ui, &set, &shared));
            page.editor = None;
        }
    }
}

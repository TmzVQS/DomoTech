//! Formulaire d'un rendez-vous (comme `ui/EventDraft.kt` et `EventEditScreen` de Calendrimoi).

pub use crate::calform::*;
use crate::calendar::{self, Cal, Snapshot};
use crate::calendar::Rrule;
#[cfg(test)]
use crate::calendar::Event;
use crate::calfmt::{self, day_plain, REMINDERS_ALL_DAY, REMINDERS_MORE, REMINDERS_QUICK};
use crate::calsettings::Settings;
use crate::look::{self, pal, Weight};
use crate::phrase;
use crate::travel;
use crate::tripui;
use chrono::{Datelike, Duration, Local};
#[cfg(test)]
use chrono::NaiveDate;
use eframe::egui::{self, Color32, RichText, Sense, Vec2};

pub fn color(argb: u32) -> Color32 {
    Color32::from_rgb((argb >> 16) as u8, (argb >> 8) as u8, argb as u8)
}

impl Editor {
    /// La fenêtre du formulaire. `used` : lieux déjà utilisés, pour les suggestions.
    pub fn window(&mut self, ctx: &egui::Context, snap: &Snapshot, set: &Settings, used: &[String]) -> Option<Done> {
        let mut open = true;
        let mut done = None;
        let title = if self.original.is_some() { "Modifier le rendez-vous" } else { "Nouveau rendez-vous" };
        let screen = ctx.content_rect();
        egui::Window::new(title).id(egui::Id::unique("formulaire-rdv")).open(&mut open).collapsible(false).resizable(false).default_width(470.0)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO).show(ctx, |ui| {
                ui.spacing_mut().item_spacing.y = 8.0;
                egui::ScrollArea::vertical().max_height((screen.height() - 150.0).max(260.0)).show(ui, |ui| {
                    ui.set_width((screen.width() - 60.0).min(460.0));
                    self.form(ui, snap, set, used);
                });
                ui.separator();
                done = self.buttons(ui, snap);
            });
        if !open && done.is_none() {
            if self.changed() && !self.ask_close {
                self.ask_close = true;
            } else {
                done = Some(Done::Closed);
            }
        }
        done
    }

    fn form(&mut self, ui: &mut egui::Ui, snap: &Snapshot, set: &Settings, used: &[String]) {
        let p = pal(ui);
        if let Some(d) = self.occurrence {
            ui.label(RichText::new(format!("Vous modifiez seulement le {} : cette date sortira de la série.", day_plain(d))).color(p.weak));
        }
        let t = ui.add(look::field(ui, &mut self.title).hint_text("Titre (ex. : Dentiste)").desired_width(f32::INFINITY).font(egui::TextStyle::Heading));
        if !std::mem::replace(&mut self.shown, true) && self.original.is_none() && self.title.is_empty() {
            t.request_focus();
        }
        self.understood(ui, snap);

        let editable: Vec<&Cal> = snap.calendars.iter().filter(|c| c.can_edit()).collect();
        if editable.len() > 1 {
            ui.horizontal_wrapped(|ui| {
                for c in editable {
                    let sel = c.id == self.calendar;
                    look::dot(ui, color(c.color), 5.0);
                    if ui.selectable_label(sel, RichText::new(&c.name).color(if sel { p.text } else { p.weak })).clicked() {
                        self.calendar = c.id;
                    }
                    ui.add_space(6.0);
                }
            });
        }

        if look::toggle(ui, &mut self.all_day, "Toute la journée").changed() {
            self.reminders = default_reminders(snap, self.all_day);
        }
        self.dates(ui);
        if self.occurrence.is_none() {
            self.repetition(ui);
        }
        self.reminder_chips(ui);

        ui.label(RichText::new("Lieu et trajet").semibold());
        let home = set.home(snap).to_string();
        let from = travel::departure(&self.departure, &home).to_string();
        tripui::place_field(ui, "lieu", &mut self.location, "Lieu : adresse, ville, cabinet…", &from, used);
        let hint = if home.is_empty() || travel::is_here(&home) { "Départ : ville ou adresse (facultatif)".to_string() } else { format!("Départ (vide : {home}, départ habituel)") };
        tripui::place_field(ui, "depart", &mut self.departure, &hint, &home, used);
        if travel::is_here(&self.departure) {
            ui.label(RichText::new("« Ma position » : celle du téléphone. Ici, le trajet part de votre départ habituel.").size(12.0).color(p.weak));
        }
        if !self.location.trim().is_empty() {
            let mode = set.mode(snap, &self.travel_mode);
            if let Some(m) = tripui::mode_picker(ui, mode) {
                self.travel_mode = m.id().into();
            }
            let start = if self.all_day { None } else { self.range().ok().map(|r| r.0) };
            let trip = tripui::trip_info(ui, "formulaire", &from, &self.location, start, mode, 0.9);
            if let (Some(t), Some(s)) = (trip, start)
                && set.leave(snap) && set.reminders && s > Local::now().naive_local() {
                    ui.label(RichText::new(format!("Alerte « Il est l'heure de partir » à {}.", calfmt::hm(travel::leave_at(s, t.minutes)))).size(12.0).color(p.weak));
                }
        }
        ui.add(egui::TextEdit::multiline(&mut self.notes).background_color(p.track).margin(egui::Margin::symmetric(10, 6)).hint_text("Notes").desired_rows(2).desired_width(f32::INFINITY));

        ui.horizontal_wrapped(|ui| {
            ui.label("Couleur :");
            let base = snap.calendars.iter().find(|c| c.id == self.calendar).map(|c| c.color).unwrap_or(COLORS[0].0);
            let swatch = |ui: &mut egui::Ui, c: u32, on: bool, tip: &str| {
                let (r, resp) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
                ui.painter().circle_filled(r.center(), 8.0, color(c));
                if on { ui.painter().circle_stroke(r.center(), 10.5, egui::Stroke::new(2.0, p.text)); }
                resp.on_hover_text(tip).on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
            };
            let now = self.color.map(|c| c as u32);
            if swatch(ui, base, now.is_none(), "Celle du calendrier") { self.color = None; }
            for (c, name) in COLORS.iter().filter(|c| c.0 != base) {
                if swatch(ui, *c, now == Some(*c), name) { self.color = Some(*c as i32 as i64); }
            }
        });
    }

    /// Une phrase écrite dans le titre : proposée, jamais appliquée d'office.
    fn understood(&mut self, ui: &mut egui::Ui, snap: &Snapshot) {
        if self.original.is_some() || self.title.trim().is_empty() {
            return;
        }
        let parsed = phrase::parse_cached(&self.title);
        if parsed.understood() && !parsed.title.is_empty() {
            let mut ed = self.clone();
            ed.fill(snap, self.date, &parsed, snap.default_duration);
            if let Ok(e) = ed.build(snap) {
                let place = if e.location.is_empty() { String::new() } else { format!(" · {}", e.location) };
                let text = format!("Remplir : {} · {}{place}", calfmt::day_long(e.start.date()), calfmt::when_label(&e));
                if ui.button(RichText::new(text).color(pal(ui).accent)).clicked() {
                    *self = ed;
                }
            }
        }
    }

    fn dates(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.label(if self.all_day { "Du" } else { "Début" });
            let mut d = self.date;
            if tripui::date_button(ui, "debut", &mut d, None) {
                self.move_to(d);
            }
            if !self.all_day {
                let before = self.range().ok();
                if ui.add(look::field(ui, &mut self.start).desired_width(66.0).hint_text("9:00")).changed()
                    && let (Some((s, e)), Some(t)) = (before, time(&self.start)) {
                        // La durée reste la même
                        let end = self.date.and_time(t) + (e - s);
                        self.last_day = end.date();
                        self.end = clock_text(end.time());
                    }
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.label(if self.all_day { "au" } else { "Fin" });
            let mut d = self.last_day.max(self.date);
            tripui::date_button(ui, "fin", &mut d, Some(self.date));
            self.last_day = d;
            if !self.all_day {
                ui.add(look::field(ui, &mut self.end).desired_width(66.0).hint_text("10:00"));
                let now = self.range().ok().map(|(s, e)| (s, (e - s).num_minutes()));
                for m in [15, 30, 45, 60, 90, 120] {
                    if ui.selectable_label(now.is_some_and(|n| n.1 == m), calfmt::duration(m)).clicked()
                        && let Some(s) = time(&self.start).map(|t| self.date.and_time(t)) {
                            let e = s + Duration::minutes(m);
                            self.last_day = e.date();
                            self.end = clock_text(e.time());
                        }
                }
            }
        });
    }

    fn repetition(&mut self, ui: &mut egui::Ui) {
        let p = pal(ui);
        ui.horizontal_wrapped(|ui| {
            ui.label("Répéter :");
            for (r, l) in REPEATS {
                if (r != Repeat::Custom || !self.custom.is_empty()) && ui.selectable_label(self.repeat == r, l).clicked() {
                    self.repeat = r;
                }
            }
        });
        if matches!(self.repeat, Repeat::Weekly | Repeat::Biweekly) {
            ui.horizontal(|ui| {
                for d in WEEK {
                    let on = self.weekdays.contains(&d);
                    let name = calfmt::DAYS[d.num_days_from_monday() as usize];
                    if ui.selectable_label(on, calfmt::cap(&name[..3])).on_hover_text(name).clicked() {
                        if !on { self.weekdays.push(d) } else if self.weekdays.len() > 1 { self.weekdays.retain(|x| *x != d) }
                    }
                }
            });
        }
        if self.repeat == Repeat::Monthly {
            let (n, d) = nth_weekday(self.date);
            let rank = match n { -1 => "dernier".to_string(), 1 => "1er".into(), n => format!("{n}e") };
            let day = if self.date.day() == 1 { "1er".to_string() } else { self.date.day().to_string() };
            ui.horizontal(|ui| {
                if ui.selectable_label(!self.by_weekday, format!("Le {day}")).clicked() { self.by_weekday = false; }
                if ui.selectable_label(self.by_weekday, format!("Le {rank} {}", calfmt::DAYS[d.num_days_from_monday() as usize])).clicked() { self.by_weekday = true; }
            });
        }
        match self.repeat {
            Repeat::None => {}
            Repeat::Custom => { ui.label(RichText::new(Rrule::parse(&self.custom).map(|r| r.describe()).unwrap_or_default()).size(12.0).color(p.weak)); }
            _ => {
                ui.horizontal(|ui| {
                    let mut end = self.until.is_some();
                    if look::toggle(ui, &mut end, "Jusqu'au").changed() {
                        self.until = end.then(|| self.date + Duration::days(90));
                    }
                    if let Some(u) = &mut self.until { tripui::date_button(ui, "jusqu", u, Some(self.date)); }
                });
            }
        }
    }

    fn reminder_chips(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.label("Rappels :");
            let quick: &[i32] = if self.all_day { &REMINDERS_ALL_DAY } else { &REMINDERS_QUICK };
            let mut shown = quick.to_vec();
            shown.extend(self.reminders.iter().filter(|m| !quick.contains(m)));
            for m in shown {
                let on = self.reminders.contains(&m);
                if ui.selectable_label(on, calfmt::reminder(m, self.all_day)).clicked() {
                    if on { self.reminders.retain(|x| *x != m) } else { self.reminders.push(m) }
                }
            }
            if !self.all_day {
                ui.menu_button("Autre…", |ui| {
                    for m in REMINDERS_MORE {
                        if !self.reminders.contains(&m) && ui.button(calfmt::reminder(m, false)).clicked() { self.reminders.push(m); }
                    }
                });
            }
        });
    }

    fn buttons(&mut self, ui: &mut egui::Ui, snap: &Snapshot) -> Option<Done> {
        let p = pal(ui);
        let mut done = None;
        if let Some(e) = &self.error {
            ui.colored_label(p.bad, e);
        }
        if self.ask_close {
            ui.horizontal_wrapped(|ui| {
                ui.label("Fermer sans enregistrer ?");
                if ui.button(RichText::new("Abandonner").color(p.bad)).clicked() { done = Some(Done::Closed); }
                if ui.button("Continuer").clicked() { self.ask_close = false; }
            });
        }
        ui.horizontal(|ui| {
            if look::primary(ui, "Enregistrer").clicked() { done = self.save(snap); }
            if ui.button("Annuler").clicked() {
                if self.changed() && !self.ask_close { self.ask_close = true } else { done = Some(Done::Closed) }
            }
            if let (Some(o), None) = (&self.original, self.occurrence) {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if self.ask_delete {
                        if ui.button(RichText::new("Oui, supprimer").color(p.bad)).clicked() {
                            calendar::delete_event(&o.uid, self.on_phone);
                            done = Some(Done::Deleted);
                        }
                        ui.label(if o.rrule.is_empty() { "Supprimer ?" } else { "Toute la série ?" });
                    } else if ui.button(RichText::new("Supprimer").color(p.bad)).clicked() {
                        self.ask_delete = true;
                    }
                });
            }
        });
        done
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::calendar::datetime;

    fn snap() -> Snapshot {
        Snapshot {
            calendars: vec![Cal { id: 3, name: "Perso".into(), color: 0xFF1E88E5, kind: "LOCAL".into(), read_only: false, visible: true }],
            default_calendar: 3, default_duration: 45, default_reminders: vec![30], default_reminder_all_day: Some(-540), ..Default::default()
        }
    }

    /// La phrase jusqu'à l'évènement envoyé au téléphone.
    #[test]
    fn phrase_vers_evenement() {
        let snap = snap();
        let today = Local::now().date_naive();
        let far = today + Duration::days(9);
        let make = |s: &str, day| Editor::from_phrase(&snap, day, &phrase::parse(s, Local::now().naive_local())).build(&snap).unwrap();
        // Pas de jour écrit : le jour choisi dans le mois
        let e = make("Dentiste de Lyon à Paris de 8h à 10h en voiture", far);
        assert_eq!((e.title.as_str(), e.departure.as_str(), e.location.as_str(), e.travel_mode.as_str()), ("Dentiste", "Lyon", "Paris", "car"));
        assert_eq!((e.start, e.end, e.calendar), (far.and_hms_opt(8, 0, 0).unwrap(), far.and_hms_opt(10, 0, 0).unwrap(), 3));
        let e = make("Dentiste demain 9h", far);
        assert_eq!((e.start.date(), (e.end - e.start).num_minutes(), e.reminders), (today + Duration::days(1), 45, vec![30]));
        let e = make("Kiné un mardi sur deux à 18h", far);
        assert_eq!(e.rrule, "FREQ=WEEKLY;INTERVAL=2;BYDAY=TU");
        let e = make("Garde de 22h à 6h", far);
        assert_eq!((e.end - e.start).num_hours(), 8);
        let e = make("Anniversaire de Paul", far);
        assert_eq!((e.all_day, e.start.date(), (e.end - e.start).num_days(), e.reminders), (true, far, 1, vec![-540]));
        // Départ effacé : écrit vide, pour que le téléphone l'efface aussi
        assert_eq!(serde_json::to_value(make("Dentiste demain 9h", far)).unwrap()["departure"], "");
    }

    fn series(rrule: &str) -> Event {
        Event { rrule: rrule.into(), title: "Sport".into(), uid: "s".into(), color: Some(-1),
            ..Editor::new(&snap(), datetime("2026-12-22T18:00").unwrap()).build(&snap()).unwrap_or_else(|_| {
                let mut e = Editor::new(&snap(), datetime("2026-12-22T18:00").unwrap());
                e.title = "x".into();
                e.build(&snap()).unwrap()
            }) }
    }

    /// Ouvrir puis enregistrer sans rien toucher ne change pas la répétition.
    #[test]
    fn repetitions_gardees() {
        // Le 22 décembre 2026 est le 4e mardi (et le 29 le dernier)
        for r in ["", "FREQ=DAILY", "FREQ=WEEKLY;BYDAY=MO,TU,WE,TH,FR", "FREQ=WEEKLY;BYDAY=TU,FR", "FREQ=WEEKLY;INTERVAL=2;BYDAY=TU;UNTIL=20270301T235959Z", "FREQ=MONTHLY",
            "FREQ=MONTHLY;BYDAY=4TU", "FREQ=MONTHLY;BYDAY=-1FR", "FREQ=YEARLY", "FREQ=WEEKLY;INTERVAL=3;BYDAY=TU", "FREQ=DAILY;COUNT=5"] {
            let ed = Editor::edit(&series(r), true, None);
            assert_eq!(ed.build(&snap()).unwrap().rrule, r);
            assert!(!ed.changed());
        }
        let mut ed = Editor::edit(&series("FREQ=MONTHLY;BYDAY=4TU"), true, None);
        ed.move_to(NaiveDate::from_ymd_opt(2026, 12, 29).unwrap());
        assert_eq!(ed.rule(), "FREQ=MONTHLY;BYDAY=-1TU");
        let mut ed = Editor::edit(&series("FREQ=WEEKLY;BYDAY=TU"), true, None);
        ed.move_to(NaiveDate::from_ymd_opt(2026, 12, 24).unwrap());
        assert_eq!(ed.rule(), "FREQ=WEEKLY;BYDAY=TH");
    }

    #[test]
    fn une_seule_date_et_couleur() {
        let day = NaiveDate::from_ymd_opt(2027, 1, 5).unwrap();
        let mut ed = Editor::edit(&series("FREQ=WEEKLY;BYDAY=TU"), true, Some(day));
        let e = ed.build(&snap()).unwrap();
        assert_eq!((e.start, e.rrule.as_str()), (datetime("2027-01-05T18:00").unwrap(), ""));
        // Couleur retirée : celle du calendrier est écrite
        ed.color = None;
        assert_eq!(ed.build(&snap()).unwrap().color.map(|c| c as u32), Some(0xFF1E88E5));
        assert!(ed.changed());
    }

    #[test]
    fn heures_ecrites() {
        let t = |s| time(s).map(clock_text);
        assert_eq!((t("9h30"), t("9:5"), t("9"), t("930"), t("1430"), t("18h")), (Some("9:30".into()), Some("9:05".into()), Some("9:00".into()), Some("9:30".into()), Some("14:30".into()), Some("18:00".into())));
        assert!(t("25h").is_none() && t("abc").is_none() && t("").is_none() && t("é1").is_none());
    }
}

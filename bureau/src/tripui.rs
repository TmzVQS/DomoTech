//! Champs d'adresse avec suggestions, temps de trajet, choix d'une date : briques du calendrier (comme `ui/TripUi.kt`).

use crate::calfmt::{self, hm};
use crate::look::{self, pal, Weight};
use crate::phrase::{cities_starting, fold_text};
use crate::travel::{self, Mode, Place, Trip};
use chrono::{Datelike, Duration, Local, Months, NaiveDate, NaiveDateTime};
use eframe::egui::{self, Color32, RichText, Vec2};
use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Instant;

// ---------- Trajet ----------

type Asked = (String, String, Mode);

/// Trajets demandés : None = en cours, puis le résultat et son heure.
type Results = HashMap<Asked, Option<(Result<Trip, String>, Instant)>>;
static TRIPS: LazyLock<Mutex<Results>> = LazyLock::new(Default::default);

/// Le trajet s'il est connu ; sinon il est calculé à côté et la fenêtre se redessine quand il arrive.
fn ask(ctx: &egui::Context, k: &Asked) -> Option<Result<Trip, String>> {
    let mut g = TRIPS.lock().unwrap();
    match g.get(k) {
        Some(None) => return None,
        // Un échec est retenté au bout d'une minute si on le regarde encore
        Some(Some((r, t))) if r.is_ok() || t.elapsed().as_secs() < 60 => return Some(r.clone()),
        _ => {}
    }
    g.insert(k.clone(), None);
    let (ctx, k) = (ctx.clone(), k.clone());
    std::thread::spawn(move || {
        let r = travel::estimate(&k.0, &k.1, k.2);
        TRIPS.lock().unwrap().insert(k, Some((r, Instant::now())));
        ctx.request_repaint();
    });
    None
}

/// Le texte n'a pas changé depuis `wait` secondes (on n'interroge pas le réseau à chaque lettre).
fn settled(ui: &egui::Ui, id: egui::Id, text: &str, wait: f64) -> bool {
    let now = ui.input(|i| i.time);
    let since = ui.data_mut(|d| {
        let v = d.get_temp_mut_or_insert_with(id, || (text.to_string(), now));
        if v.0 != text {
            *v = (text.to_string(), now);
        }
        v.1
    });
    let left = since + wait - now;
    if left > 0.0 {
        ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(left + 0.02));
    }
    left <= 0.0
}

/// « 1 h 25 de route · 92 km », « Partir vers 8h05 ». `wait` : attente pendant la saisie (secondes).
pub fn trip_info(ui: &mut egui::Ui, id: &str, from: &str, to: &str, start: Option<NaiveDateTime>, mode: Mode, wait: f64) -> Option<Trip> {
    let p = pal(ui);
    let (from, to) = (from.trim(), to.trim());
    if to.is_empty() {
        return None;
    }
    if from.is_empty() {
        ui.label(RichText::new("Temps de trajet : indiquez un départ, ou votre départ habituel dans « Options ».").size(12.5).color(p.weak));
        return None;
    }
    let k = (from.to_string(), to.to_string(), mode);
    let known = TRIPS.lock().unwrap().contains_key(&k);
    let ready = settled(ui, egui::Id::unique(("trajet", id)), &format!("{from}\n{to}\n{}", mode.id()), wait);
    let result = if known || ready { ask(ui.ctx(), &k) } else { None };
    match result {
        None => {
            ui.horizontal(|ui| {
                ui.add(egui::Spinner::new().size(14.0));
                ui.label(RichText::new(format!("Calcul du trajet depuis {from}…")).color(p.weak));
            });
            None
        }
        Some(Err(e)) => {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(e).color(p.weak));
                if ui.small_button("Réessayer").clicked() {
                    TRIPS.lock().unwrap().remove(&k);
                }
            });
            None
        }
        Some(Ok(t)) => {
            let how = if mode == Mode::Car { "de route".to_string() } else { mode.label().to_lowercase() };
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(format!("{} {how} · {} km", calfmt::duration(t.minutes), t.km)).semibold());
                if let Some(s) = start.filter(|s| *s > Local::now().naive_local()) {
                    ui.label(RichText::new(format!("Partir vers {}", hm(travel::leave_at(s, t.minutes)))).color(p.accent).semibold());
                }
            });
            let detail = if !t.by_road { "Estimation à vol d'oiseau (itinéraire indisponible)" } else if mode == Mode::Car { "En voiture, hors circulation" } else { mode.label() };
            ui.label(RichText::new(format!("{detail}, depuis {from} · © OpenStreetMap")).size(11.5).color(p.weak));
            Some(t)
        }
    }
}

/// Choix : en voiture, à vélo, à pied.
pub fn mode_picker(ui: &mut egui::Ui, mode: Mode) -> Option<Mode> {
    let mut m = mode;
    look::segmented(ui, &mut m, &Mode::ALL.map(|m| (m, m.label())));
    (m != mode).then_some(m)
}

// ---------- Adresse ----------

type Found = Arc<Mutex<Option<(String, Vec<Place>)>>>;

#[derive(Clone, Default)]
struct Typing {
    /// On vient d'écrire : les suggestions sont ouvertes.
    open: bool,
    asked: String,
    found: Found,
}

/// Suggestions sans réseau : lieux déjà utilisés dans les rendez-vous, puis villes connues.
fn local_suggestions(text: &str, used: &[String]) -> Vec<String> {
    let t = fold_text(text.trim());
    if t.chars().count() < 2 {
        return vec![];
    }
    let mut out: Vec<String> = used.iter().filter(|u| { let f = fold_text(u); f != t && f.split([' ', ',', '-', '\'']).any(|w| w.starts_with(&t)) || f != t && f.starts_with(&t) }).take(3).cloned().collect();
    for c in cities_starting(&t, 4) {
        if !out.iter().any(|o| fold_text(o) == fold_text(c)) {
            out.push(c.to_string());
        }
    }
    out
}

/// Champ d'adresse : villes et lieux habituels tout de suite, puis adresses d'OpenStreetMap, les plus proches de `near` d'abord.
pub fn place_field(ui: &mut egui::Ui, id: &str, value: &mut String, hint: &str, near: &str, used: &[String]) -> bool {
    let p = pal(ui);
    let id = egui::Id::unique(("adresse", id));
    let mut st: Typing = ui.data_mut(|d| d.get_temp(id).unwrap_or_default());
    let before = value.clone();
    let r = ui.add(look::field(ui, value).hint_text(hint).desired_width(f32::INFINITY));
    if r.changed() {
        st.open = true;
    }
    if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Tab) || i.key_pressed(egui::Key::Enter)) {
        st.open = false;
    }
    let text = value.trim().to_string();
    if st.open && !text.is_empty() && !travel::is_here(&text) {
        if text.chars().count() >= 3 && st.asked != text && settled(ui, id.with("attente"), &text, 0.45) {
            st.asked = text.clone();
            let (slot, ctx, near, q) = (st.found.clone(), ui.ctx().clone(), near.to_string(), text.clone());
            std::thread::spawn(move || {
                let l = travel::suggest(&q, travel::locate(&near).as_ref());
                *slot.lock().unwrap() = Some((q, l));
                ctx.request_repaint();
            });
        }
        let found = st.found.lock().unwrap().clone();
        let searching = text.chars().count() >= 3 && found.as_ref().is_none_or(|f| f.0 != text);
        let mut list: Vec<(String, Option<Place>)> = local_suggestions(&text, used).into_iter().map(|s| (s, None)).collect();
        for pl in found.map(|f| f.1).unwrap_or_default() {
            if !list.iter().any(|l| l.0 == pl.label) {
                list.push((pl.label.clone(), Some(pl)));
            }
        }
        if !list.is_empty() || searching {
            let mut chosen = None;
            egui::Frame::new().fill(p.track).corner_radius(10).inner_margin(6).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 0.0;
                for (label, place) in list.iter().take(8) {
                    let b = egui::Button::new(RichText::new(label).color(p.text)).fill(Color32::TRANSPARENT).stroke(egui::Stroke::NONE).truncate();
                    // Aligné à gauche, sur toute la largeur
                    let r = ui.allocate_ui_with_layout(Vec2::new(ui.available_width(), 28.0), egui::Layout::top_down_justified(egui::Align::Min), |ui| ui.add(b)).inner;
                    if r.hovered() {
                        ui.painter().rect_filled(r.rect, 6, p.accent_soft);
                    }
                    if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        chosen = Some((label.clone(), place.clone()));
                    }
                }
                if searching {
                    ui.label(RichText::new("Recherche d'adresses…").size(12.0).color(p.weak));
                }
                if look::link(ui, &format!("Garder « {text} »")).clicked() {
                    st.open = false;
                }
            });
            if let Some((label, place)) = chosen {
                if let Some(pl) = place {
                    travel::remember(&pl);
                }
                *value = label;
                st.open = false;
            }
        }
    }
    ui.data_mut(|d| d.insert_temp(id, st));
    *value != before
}

// ---------- Date ----------

/// Bouton qui montre une date et ouvre un petit mois pour en choisir une autre. `min` : premier jour possible.
pub fn date_button(ui: &mut egui::Ui, id: &str, date: &mut NaiveDate, min: Option<NaiveDate>) -> bool {
    let p = pal(ui);
    let before = *date;
    let r = ui.button(calfmt::cap(&calfmt::day_plain(*date)));
    let key = egui::Id::unique(("date", id));
    if r.clicked() {
        ui.data_mut(|d| d.insert_temp(key, date.with_day(1).unwrap()));
    }
    egui::Popup::from_toggle_button_response(&r).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
        let mut month: NaiveDate = ui.data_mut(|d| d.get_temp(key)).unwrap_or(date.with_day(1).unwrap());
        ui.set_width(238.0);
        ui.horizontal(|ui| {
            if ui.button("‹").clicked() { month = month - Months::new(1); }
            ui.add_sized([170.0, 20.0], egui::Label::new(RichText::new(calfmt::month_year(month)).semibold()));
            if ui.button("›").clicked() { month = month + Months::new(1); }
        });
        let first = month - Duration::days(month.weekday().num_days_from_monday() as i64);
        let today = Local::now().date_naive();
        egui::Grid::new(key).spacing([2.0, 2.0]).min_col_width(32.0).show(ui, |ui| {
            for d in ["L", "M", "M", "J", "V", "S", "D"] {
                ui.vertical_centered(|ui| ui.label(RichText::new(d).size(11.0).color(p.weak)));
            }
            ui.end_row();
            for i in 0..42 {
                let d = first + Duration::days(i);
                let sel = d == *date;
                let c = if sel { Color32::WHITE } else if d == today { p.accent } else if d.month() == month.month() { p.text } else { p.weak };
                let b = egui::Button::new(RichText::new(d.day().to_string()).color(c)).fill(if sel { p.accent } else { Color32::TRANSPARENT }).min_size(Vec2::new(32.0, 26.0));
                if ui.add_enabled(min.is_none_or(|m| d >= m), b).clicked() {
                    *date = d;
                    ui.close();
                }
                if i % 7 == 6 {
                    ui.end_row();
                }
            }
        });
        ui.data_mut(|d| d.insert_temp(key, month));
    });
    *date != before
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suggestions_sans_reseau() {
        let used = vec!["Cabinet Morel, 83400 Hyères".to_string(), "Lycée Jean Aicard".to_string()];
        assert_eq!(local_suggestions("hy", &used)[0], "Cabinet Morel, 83400 Hyères");
        assert_eq!(local_suggestions("ly", &used)[..2], ["Lycée Jean Aicard".to_string(), "Lyon".to_string()]);
        assert!(local_suggestions("l", &used).is_empty());
        assert!(!local_suggestions("Lyon", &used).contains(&"Lyon".to_string()));
    }
}

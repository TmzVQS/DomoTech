//! Apparence : thème sobre (clair ou sombre selon le système) et éléments réutilisables
//! (cartes, chiffres clés, graphiques, lignes avec part).

use crate::stats::{Chart, Kpi, Row, Section};
use eframe::egui::{self, Color32, CornerRadius, FontId, Margin, Pos2, Rect, RichText, Sense, Stroke, Vec2};

#[derive(Clone, Copy)]
pub struct Palette {
    pub bg: Color32,
    pub sidebar: Color32,
    pub card: Color32,
    pub border: Color32,
    pub text: Color32,
    pub weak: Color32,
    pub accent: Color32,
    pub accent_soft: Color32,
    pub good: Color32,
    pub warn: Color32,
    pub bad: Color32,
    pub track: Color32,
}

pub fn palette(dark: bool) -> Palette {
    if dark {
        Palette {
            bg: Color32::from_rgb(0x15, 0x17, 0x1b),
            sidebar: Color32::from_rgb(0x1b, 0x1e, 0x23),
            card: Color32::from_rgb(0x1f, 0x22, 0x28),
            border: Color32::from_rgb(0x2d, 0x31, 0x39),
            text: Color32::from_rgb(0xe8, 0xea, 0xed),
            weak: Color32::from_rgb(0x9a, 0xa0, 0xa8),
            accent: Color32::from_rgb(0x6a, 0x9b, 0xf4),
            accent_soft: Color32::from_rgba_unmultiplied(0x6a, 0x9b, 0xf4, 40),
            good: Color32::from_rgb(0x4c, 0xc2, 0x7d),
            warn: Color32::from_rgb(0xe8, 0xb3, 0x3c),
            bad: Color32::from_rgb(0xef, 0x6b, 0x6b),
            track: Color32::from_rgb(0x2a, 0x2e, 0x35),
        }
    } else {
        Palette {
            bg: Color32::from_rgb(0xf6, 0xf7, 0xf9),
            sidebar: Color32::from_rgb(0xee, 0xf0, 0xf3),
            card: Color32::WHITE,
            border: Color32::from_rgb(0xe3, 0xe6, 0xeb),
            text: Color32::from_rgb(0x1d, 0x22, 0x28),
            weak: Color32::from_rgb(0x66, 0x6f, 0x7b),
            accent: Color32::from_rgb(0x2f, 0x6f, 0xd6),
            accent_soft: Color32::from_rgba_unmultiplied(0x2f, 0x6f, 0xd6, 28),
            good: Color32::from_rgb(0x23, 0x8f, 0x55),
            warn: Color32::from_rgb(0xb7, 0x80, 0x0f),
            bad: Color32::from_rgb(0xc9, 0x3c, 0x3c),
            track: Color32::from_rgb(0xea, 0xed, 0xf1),
        }
    }
}

pub fn pal(ui: &egui::Ui) -> Palette {
    palette(ui.visuals().dark_mode)
}

/// Thème : suit le mode clair/sombre du système, coins arrondis, espacements généreux.
pub fn install(ctx: &egui::Context) {
    ctx.options_mut(|o| o.theme_preference = egui::ThemePreference::System);
    for dark in [false, true] {
        let p = palette(dark);
        let theme = if dark { egui::Theme::Dark } else { egui::Theme::Light };
        ctx.style_mut_of(theme, |s| {
            let v = &mut s.visuals;
            v.panel_fill = p.bg;
            v.window_fill = p.card;
            v.extreme_bg_color = p.track;
            v.faint_bg_color = p.track;
            v.override_text_color = Some(p.text);
            v.hyperlink_color = p.accent;
            v.selection.bg_fill = p.accent_soft;
            v.selection.stroke = Stroke::new(1.0, p.accent);
            v.window_corner_radius = CornerRadius::same(12);
            v.window_stroke = Stroke::new(1.0, p.border);
            for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
                w.corner_radius = CornerRadius::same(8);
            }
            v.widgets.inactive.weak_bg_fill = p.track;
            v.widgets.inactive.bg_fill = p.track;
            v.widgets.inactive.bg_stroke = Stroke::NONE;
            v.widgets.hovered.weak_bg_fill = p.accent_soft;
            v.widgets.hovered.bg_fill = p.accent_soft;
            v.widgets.hovered.bg_stroke = Stroke::NONE;
            v.widgets.active.weak_bg_fill = p.accent_soft;
            v.widgets.active.bg_stroke = Stroke::NONE;
            v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.border);
            s.spacing.item_spacing = Vec2::new(10.0, 8.0);
            s.spacing.button_padding = Vec2::new(14.0, 7.0);
            s.spacing.interact_size.y = 30.0;
            use egui::TextStyle::*;
            s.text_styles = [
                (Heading, FontId::proportional(24.0)),
                (Body, FontId::proportional(14.5)),
                (Button, FontId::proportional(14.5)),
                (Small, FontId::proportional(12.0)),
                (Monospace, FontId::monospace(13.0)),
            ]
            .into();
        });
    }
}

/// Une carte : fond, bord fin, coins arrondis.
pub fn card<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let p = pal(ui);
    egui::Frame::new()
        .fill(p.card)
        .stroke(Stroke::new(1.0, p.border))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::same(18))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

pub fn title(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).size(26.0).strong());
}

pub fn subtitle(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).color(pal(ui).weak));
}

pub fn card_title(ui: &mut egui::Ui, text: &str, sub: Option<&str>) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(text).size(16.0).strong());
        if let Some(s) = sub {
            ui.label(RichText::new(s).size(12.5).color(pal(ui).weak));
        }
    });
    ui.add_space(4.0);
}

pub fn dot(ui: &mut egui::Ui, color: Color32, radius: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(radius * 2.0 + 4.0), Sense::hover());
    ui.painter().circle_filled(rect.center(), radius, color);
}

/// Bouton principal (plein, couleur d'accent).
pub fn primary(ui: &mut egui::Ui, text: &str) -> egui::Response {
    let p = pal(ui);
    ui.add(egui::Button::new(RichText::new(text).color(Color32::WHITE).strong()).fill(p.accent).corner_radius(8))
}

/// Choix exclusif en pastilles (Jour / Semaine / Mois / Année).
pub fn segmented<T: PartialEq + Copy>(ui: &mut egui::Ui, value: &mut T, options: &[(T, &str)]) {
    let p = pal(ui);
    egui::Frame::new().fill(p.track).corner_radius(9).inner_margin(Margin::same(3)).show(ui, |ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        ui.horizontal(|ui| {
            for (v, label) in options {
                let selected = *value == *v;
                let b = egui::Button::new(RichText::new(*label).color(if selected { p.text } else { p.weak }))
                    .fill(if selected { p.card } else { Color32::TRANSPARENT })
                    .stroke(if selected { Stroke::new(1.0, p.border) } else { Stroke::NONE })
                    .corner_radius(7);
                if ui.add(b).clicked() {
                    *value = *v;
                }
            }
        });
    });
}

/// Chiffres clés en grille (2 à 4 par ligne selon la largeur).
pub fn kpis(ui: &mut egui::Ui, list: &[Kpi], previous: &str) {
    if list.is_empty() {
        return;
    }
    let p = pal(ui);
    let cols = if ui.available_width() > 760.0 { list.len().min(4) } else { list.len().min(2) };
    let gap = 12.0;
    let w = (ui.available_width() - gap * (cols as f32 - 1.0)) / cols as f32;
    for chunk in list.chunks(cols) {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for k in chunk {
                ui.allocate_ui_with_layout(Vec2::new(w, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                    card(ui, |ui| {
                        ui.label(RichText::new(&k.label).size(12.5).color(p.weak));
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 5.0;
                            ui.label(RichText::new(&k.value).size(26.0).strong());
                            if !k.unit.is_empty() {
                                ui.label(RichText::new(&k.unit).color(p.weak));
                            }
                        });
                        match k.delta {
                            Some(d) => {
                                let pct = (d * 100.0).round() as i64;
                                let good = match k.better { 1 => d > 0.0, -1 => d < 0.0, _ => true };
                                let color = if pct == 0 || k.better == 0 { p.weak } else if good { p.good } else { p.bad };
                                let text = if pct == 0 { format!("stable vs {previous}") } else { format!("{}{} % vs {previous}", if pct > 0 { "+" } else { "−" }, pct.abs()) };
                                ui.label(RichText::new(text).size(12.0).color(color));
                            }
                            None => {
                                ui.label(RichText::new(" ").size(12.0));
                            }
                        }
                    });
                });
            }
        });
        ui.add_space(gap);
    }
}

/// Graphique en barres (ou en courbe), avec survol et clic sur une barre.
/// Renvoie l'indice de la barre cliquée.
pub fn chart(ui: &mut egui::Ui, c: &Chart, height: f32) -> Option<usize> {
    let p = pal(ui);
    let width = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
    let painter = ui.painter_at(rect.expand(2.0));
    let n = c.bars.len().max(1);
    let plot = Rect::from_min_max(rect.min + Vec2::new(0.0, 6.0), rect.max - Vec2::new(0.0, 22.0));
    let present: Vec<f64> = c.bars.iter().filter(|b| !b.empty).map(|b| b.value).collect();
    let (lo, hi) = if c.line && !present.is_empty() {
        let mn = present.iter().cloned().fold(f64::MAX, f64::min);
        let mx = present.iter().cloned().fold(f64::MIN, f64::max);
        let pad = ((mx - mn) * 0.15).max(0.5);
        (mn - pad, mx + pad)
    } else {
        (0.0, present.iter().cloned().fold(c.goal.unwrap_or(0.0) * 1.1, f64::max).max(1e-9))
    };
    let y = |v: f64| plot.bottom() - ((v - lo) / (hi - lo)) as f32 * plot.height();
    let slot = plot.width() / n as f32;
    let hover = resp.hover_pos().filter(|h| plot.expand2(Vec2::new(0.0, 20.0)).contains(*h)).map(|h| (((h.x - plot.left()) / slot) as usize).min(n - 1));

    // Lignes de repère discrètes
    for k in 1..=3 {
        let yy = plot.bottom() - plot.height() * k as f32 / 4.0;
        painter.line_segment([Pos2::new(plot.left(), yy), Pos2::new(plot.right(), yy)], Stroke::new(1.0, p.track));
    }
    if c.line {
        let pts: Vec<(usize, Pos2)> = c.bars.iter().enumerate().filter(|(_, b)| !b.empty).map(|(i, b)| (i, Pos2::new(plot.left() + slot * (i as f32 + 0.5), y(b.value)))).collect();
        for w in pts.windows(2) {
            painter.line_segment([w[0].1, w[1].1], Stroke::new(2.0, p.accent));
        }
        for (i, pt) in &pts {
            painter.circle_filled(*pt, if Some(*i) == hover { 5.0 } else { 3.5 }, p.accent);
            painter.circle_stroke(*pt, if Some(*i) == hover { 5.0 } else { 3.5 }, Stroke::new(1.5, p.card));
        }
        painter.text(Pos2::new(plot.left(), plot.top()), egui::Align2::LEFT_TOP, crate::stats::num(hi, 1), FontId::proportional(11.0), p.weak);
        painter.text(Pos2::new(plot.left(), plot.bottom()), egui::Align2::LEFT_BOTTOM, crate::stats::num(lo, 1), FontId::proportional(11.0), p.weak);
    } else {
        let bw = (slot * 0.62).min(34.0);
        for (i, b) in c.bars.iter().enumerate() {
            let x = plot.left() + slot * i as f32 + (slot - bw) / 2.0;
            if b.empty {
                painter.line_segment([Pos2::new(x, plot.bottom() - 1.0), Pos2::new(x + bw, plot.bottom() - 1.0)], Stroke::new(2.0, p.track));
                continue;
            }
            let top = y(b.value).min(plot.bottom() - 2.0);
            let color = if hover.is_none() || hover == Some(i) { p.accent } else { p.accent.gamma_multiply(0.45) };
            let r = (bw / 2.0).min(5.0) as u8;
            painter.rect_filled(Rect::from_min_max(Pos2::new(x, top), Pos2::new(x + bw, plot.bottom())), CornerRadius { nw: r, ne: r, sw: 0, se: 0 }, color);
        }
        if let Some(g) = c.goal {
            let gy = y(g);
            let mut x = plot.left();
            while x < plot.right() {
                painter.line_segment([Pos2::new(x, gy), Pos2::new((x + 6.0).min(plot.right()), gy)], Stroke::new(1.2, p.weak));
                x += 11.0;
            }
            painter.text(Pos2::new(plot.right(), gy - 3.0), egui::Align2::RIGHT_BOTTOM, format!("objectif {}", crate::stats::num(g, 0)), FontId::proportional(11.0), p.weak);
        }
    }
    // Étiquettes (toutes si peu nombreuses, sinon une sur cinq)
    for (i, b) in c.bars.iter().enumerate() {
        if b.label.is_empty() || !(n <= 14 || i == 0 || (i + 1) % 5 == 0) {
            continue;
        }
        painter.text(Pos2::new(plot.left() + slot * (i as f32 + 0.5), rect.bottom() - 2.0), egui::Align2::CENTER_BOTTOM, &b.label, FontId::proportional(11.0), p.weak);
    }
    if let Some(i) = hover {
        let b = &c.bars[i];
        resp.clone().on_hover_ui_at_pointer(|ui| {
            ui.label(&b.tooltip);
            if b.date.is_some() && !c.line {
                ui.label(RichText::new("Clic pour voir le détail").size(11.5).color(p.weak));
            }
        });
        if resp.clicked() {
            return Some(i);
        }
    }
    None
}

/// Une section (titre + lignes avec valeur, note et part).
pub fn section(ui: &mut egui::Ui, s: &Section) {
    let p = pal(ui);
    card(ui, |ui| {
        card_title(ui, &s.title, s.subtitle.as_deref());
        if s.rows.is_empty() {
            ui.label(RichText::new("Rien à afficher").color(p.weak));
        }
        for (i, r) in s.rows.iter().enumerate() {
            if i > 0 {
                ui.add_space(4.0);
            }
            row(ui, r);
        }
    });
}

fn row(ui: &mut egui::Ui, r: &Row) {
    let p = pal(ui);
    // Valeur à droite ; le libellé prend la place qui reste (coupé avec « … » si trop long)
    let font = egui::TextStyle::Body.resolve(ui.style());
    let value_w = ui.painter().layout_no_wrap(r.value.clone(), font.clone(), p.text).size().x;
    let label_w = (ui.available_width() - value_w - 16.0).max(40.0);
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(Vec2::new(label_w, font.size + 6.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.set_max_width(label_w);
            ui.add(egui::Label::new(&r.label).truncate()).on_hover_text(&r.label);
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(RichText::new(&r.value).strong());
        });
    });
    if let Some(n) = &r.note {
        ui.label(RichText::new(n).size(12.0).color(p.weak));
    }
    if let Some(share) = r.share {
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 5.0), Sense::hover());
        ui.painter().rect_filled(rect, 3.0, p.track);
        let mut filled = rect;
        filled.set_width(rect.width() * share.clamp(0.0, 1.0));
        if filled.width() > 0.5 {
            ui.painter().rect_filled(filled, 3.0, p.accent);
        }
    }
}

/// Deux colonnes de cartes si la fenêtre est assez large.
pub fn two_columns(ui: &mut egui::Ui, sections: &[Section]) {
    if ui.available_width() < 760.0 {
        for s in sections {
            section(ui, s);
            ui.add_space(12.0);
        }
        return;
    }
    let gap = 12.0;
    let w = (ui.available_width() - gap) / 2.0;
    for pair in sections.chunks(2) {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for s in pair {
                ui.allocate_ui_with_layout(Vec2::new(w, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                    ui.set_width(w);
                    section(ui, s);
                });
            }
        });
        ui.add_space(gap);
    }
}

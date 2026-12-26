//! Affichage des rappels du calendrier : notification du bureau (Linux) ou petite fenêtre à nous (Mac, Windows).

use crate::reminders::{watch, Card, Ring};
use crate::state::Shared;
use crate::travel::{self, Mode};
use chrono::{Local, NaiveDate};
use eframe::egui;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// Surveille les rappels et les montre.
pub fn start(shared: Arc<Shared>, ctx: egui::Context) {
    watch(move |r| present(r, shared.clone(), ctx.clone()));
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
fn present(ring: Ring, shared: Arc<Shared>, ctx: egui::Context) {
    let Ring { mut card, day, end, trip } = ring;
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
    present(Ring { card, day: Local::now().date_naive(), end: None, trip: (String::new(), Mode::Car) }, shared, ctx);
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


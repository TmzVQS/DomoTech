//! Page « Photos » déverrouillée : les photos et vidéos du téléphone, déchiffrées **en mémoire** pour être
//! regardées, choisies, enregistrées ailleurs ou effacées. Rien n'est écrit en clair sur le disque, sauf
//! une vidéo qu'on lance (dossier temporaire vidé au verrouillage et au démarrage).
//!
//! Le mot de passe n'est gardé que tant que la page est déverrouillée : « Verrouiller », ou fermer la
//! fenêtre, oublie le mot de passe et toutes les images.

use crate::look::Weight;
use crate::look::{self, pal};
use crate::photos::{self, Keys, Stored};
use eframe::egui::{self, Color32, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Vec2};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, RwLock};
use std::time::Instant;

/// Vignettes gardées au plus (au-delà, les moins récemment vues sont oubliées).
const MAX_THUMBS: usize = 500;
/// Demandes de vignettes en attente au plus (défilement rapide : les plus anciennes sont abandonnées).
const MAX_QUEUE: usize = 96;
const THUMB_SIDE: f32 = 150.0;

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Photos,
    Videos,
}

struct Item {
    stored: Stored,
    video: bool,
    /// « Décembre 2026 »
    month: String,
    /// « 2026/12 - Décembre » : pour trier
    sort: String,
}

enum State {
    Pending,
    Ready(egui::TextureHandle, [usize; 2]),
    Failed(String),
}

struct Thumb {
    state: State,
    /// Dernière image où elle était à l'écran
    seen: u64,
}

struct Job {
    epoch: u64,
    path: PathBuf,
    full: bool,
}

/// Résultat d'un fil de déchiffrement. Erreur vide : demande abandonnée (à redemander si besoin).
type Done = (u64, PathBuf, bool, Result<(egui::TextureHandle, [usize; 2]), String>);

/// Fils de déchiffrement des vignettes et des grandes images.
struct Pool {
    queue: Mutex<Vec<Job>>,
    cv: Condvar,
    done: Mutex<Vec<Done>>,
    keys: RwLock<Option<Arc<Keys>>>,
    /// Change à chaque verrouillage : les résultats d'avant sont jetés
    epoch: AtomicU64,
    ctx: egui::Context,
}

impl Pool {
    fn push(&self, path: PathBuf, full: bool) {
        let epoch = self.epoch.load(Ordering::SeqCst);
        let mut q = self.queue.lock().unwrap();
        // Trop de vignettes en attente : les plus anciennes ne sont sans doute plus à l'écran
        while !full && q.len() >= MAX_QUEUE {
            let Some(i) = q.iter().position(|j| !j.full) else { break };
            let old = q.remove(i);
            self.done.lock().unwrap().push((old.epoch, old.path, false, Err(String::new())));
        }
        q.push(Job { epoch, path, full });
        self.cv.notify_one();
    }

    fn work(self: Arc<Self>) {
        loop {
            let job = {
                let mut q = self.queue.lock().unwrap();
                while q.is_empty() {
                    q = self.cv.wait(q).unwrap();
                }
                // Grande image d'abord, puis la vignette demandée en dernier (celle à l'écran)
                match q.iter().rposition(|j| j.full) {
                    Some(i) => q.remove(i),
                    None => q.pop().unwrap(),
                }
            };
            if job.epoch != self.epoch.load(Ordering::SeqCst) {
                continue;
            }
            let Some(keys) = self.keys.read().unwrap().clone() else { continue };
            let r = photos::decrypt_file(&job.path, &keys)
                .map_err(|e| match e {
                    photos::Error::WrongPassword => "Autre mot de passe".to_string(),
                    photos::Error::Damaged(_) => "Fichier abîmé".to_string(),
                    e => e.to_string(),
                })
                .and_then(|b| decode(&b, job.full))
                .map(|img| {
                    let size = img.resolution();
                    (self.ctx.load_texture(job.path.to_string_lossy(), img, egui::TextureOptions::LINEAR), size)
                });
            if job.epoch != self.epoch.load(Ordering::SeqCst) {
                continue;
            }
            self.done.lock().unwrap().push((job.epoch, job.path, job.full, r));
            self.ctx.request_repaint();
        }
    }
}

/// Image décodée (orientation de l'appareil photo appliquée), réduite : vignette (300 px sur le petit côté)
/// ou grande image (3 200 px au plus).
fn decode(bytes: &[u8], full: bool) -> Result<egui::ColorImage, String> {
    use image::ImageDecoder;
    let reader = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().map_err(|e| e.to_string())?;
    let mut dec = reader.into_decoder().map_err(|_| "Aperçu impossible".to_string())?;
    let orientation = dec.orientation().unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut img = image::DynamicImage::from_decoder(dec).map_err(|_| "Aperçu impossible".to_string())?;
    img.apply_orientation(orientation);
    let (w, h) = (img.width().max(1), img.height().max(1));
    let img = if full {
        if w.max(h) > 3200 { img.resize(3200, 3200, image::imageops::FilterType::Triangle) } else { img }
    } else {
        let s = 300.0 / w.min(h) as f32;
        if s < 1.0 { img.thumbnail_exact(((w as f32 * s).round() as u32).max(1), ((h as f32 * s).round() as u32).max(1)) } else { img }
    };
    let rgba = img.to_rgba8();
    Ok(egui::ColorImage::from_rgba_unmultiplied([rgba.width() as usize, rgba.height() as usize], rgba.as_raw()))
}

/// Enregistrement ou ouverture en cours (fil à part).
#[derive(Default)]
struct Task {
    running: Option<String>,
    progress: (usize, usize),
    result: Option<(String, bool)>,
}

enum Unlock {
    Idle,
    Running,
    Failed(String),
    Done(Arc<Keys>),
}

pub struct Gallery {
    pool: Arc<Pool>,
    started: bool,
    unlocked: bool,
    password: String,
    unlocking: Arc<Mutex<Unlock>>,
    items: Vec<Item>,
    listed: Option<Instant>,
    thumbs: HashMap<PathBuf, Thumb>,
    full: Option<(PathBuf, State)>,
    selected: HashSet<PathBuf>,
    kind: Kind,
    viewer: Option<PathBuf>,
    confirm_delete: Option<Vec<PathBuf>>,
    task: Arc<Mutex<Task>>,
    frame: u64,
    /// Des photos ont été effacées (le résumé de la page est à relire)
    pub changed: bool,
}

/// Dossier où une vidéo est déchiffrée pour être lue par le lecteur de l'ordinateur.
fn play_dir() -> PathBuf {
    std::env::temp_dir().join("DomoTech-lecture")
}

/// Efface les vidéos déchiffrées pour être lues (au démarrage et au verrouillage).
pub fn clean_temp() {
    let _ = std::fs::remove_dir_all(play_dir());
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n > 1 { many } else { one })
}

impl Gallery {
    pub fn new(ctx: &egui::Context) -> Gallery {
        Gallery {
            pool: Arc::new(Pool { queue: Mutex::default(), cv: Condvar::new(), done: Mutex::default(), keys: RwLock::new(None), epoch: AtomicU64::new(1), ctx: ctx.clone() }),
            started: false,
            unlocked: false,
            password: String::new(),
            unlocking: Arc::new(Mutex::new(Unlock::Idle)),
            items: Vec::new(),
            listed: None,
            thumbs: HashMap::new(),
            full: None,
            selected: HashSet::new(),
            kind: Kind::Photos,
            viewer: None,
            confirm_delete: None,
            task: Arc::default(),
            frame: 0,
            changed: false,
        }
    }

    pub fn unlocked(&self) -> bool {
        self.unlocked
    }

    /// Oublie le mot de passe et toutes les images déchiffrées.
    pub fn lock(&mut self) {
        if !self.unlocked && self.thumbs.is_empty() {
            return;
        }
        self.unlocked = false;
        *self.pool.keys.write().unwrap() = None;
        self.pool.epoch.fetch_add(1, Ordering::SeqCst);
        self.pool.queue.lock().unwrap().clear();
        self.pool.done.lock().unwrap().clear();
        self.thumbs.clear();
        self.full = None;
        self.viewer = None;
        self.selected.clear();
        self.confirm_delete = None;
        *self.unlocking.lock().unwrap() = Unlock::Idle;
        clean_temp();
    }

    fn refresh(&mut self, dir: &Path) {
        if self.listed.is_some_and(|t| t.elapsed().as_secs() < 10) {
            return;
        }
        self.listed = Some(Instant::now());
        let mut items: Vec<Item> = photos::list(dir)
            .into_iter()
            .map(|s| {
                let parent = s.path.parent();
                let month_dir = parent.and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                let year = parent.and_then(|p| p.parent()).and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                let month_name = month_dir.split_once(" - ").map(|(_, m)| m.to_string()).unwrap_or(month_dir.clone());
                Item { video: photos::is_video(&s.nom), month: format!("{month_name} {year}").trim().to_string(), sort: format!("{year}/{month_dir}"), stored: s }
            })
            .collect();
        // Les plus récentes d'abord (mois, puis nom : PXL_20261204_…, IMG_20261204_…)
        items.sort_by(|a, b| b.sort.cmp(&a.sort).then_with(|| b.stored.nom.cmp(&a.stored.nom)));
        let present: HashSet<&PathBuf> = items.iter().map(|i| &i.stored.path).collect();
        self.selected.retain(|p| present.contains(p));
        self.items = items;
    }

    /// Formulaire du mot de passe (page verrouillée).
    pub fn unlock_form(&mut self, ui: &mut egui::Ui, dir: &Path) {
        let p = pal(ui);
        let state = std::mem::replace(&mut *self.unlocking.lock().unwrap(), Unlock::Idle);
        let (running, error) = match state {
            Unlock::Done(keys) => {
                *self.pool.keys.write().unwrap() = Some(keys);
                self.unlocked = true;
                self.start_workers();
                self.listed = None;
                return;
            }
            Unlock::Running => {
                *self.unlocking.lock().unwrap() = Unlock::Running;
                (true, None)
            }
            Unlock::Failed(e) => {
                *self.unlocking.lock().unwrap() = Unlock::Failed(e.clone());
                (false, Some(e))
            }
            Unlock::Idle => (false, None),
        };
        ui.label("Entre le mot de passe choisi sur le téléphone pour voir les photos et vidéos ici. Elles sont déchiffrées en mémoire, seulement pour les afficher : aucune copie lisible n'est laissée sur l'ordinateur.");
        ui.add_space(8.0);
        let field = ui.add_enabled(!running, egui::TextEdit::singleline(&mut self.password).password(true).hint_text("Mot de passe des photos").desired_width(300.0));
        if let Some(e) = error {
            ui.colored_label(p.bad, e);
        }
        ui.add_space(4.0);
        // Version de développement : déverrouillage automatique (captures d'écran)
        let auto = cfg!(debug_assertions) && !running && self.listed.is_none() && std::env::var("ENTREPOT_PHOTOS_MDP").is_ok_and(|pw| {
            self.password = pw;
            true
        });
        ui.horizontal(|ui| {
            let go = auto || look::primary(ui, if running { "Un instant…" } else { "Voir les photos" }).clicked() || (field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)));
            if running {
                ui.spinner();
            }
            if go && !running && !self.password.is_empty() {
                let pw = std::mem::take(&mut self.password);
                // Le mot de passe est vérifié sur la photo la plus récente (un ancien mot de passe ne vaut
                // que pour les photos envoyées avant son changement)
                self.listed = None;
                self.refresh(dir);
                let first = self.items.first().map(|i| i.stored.path.clone());
                let slot = self.unlocking.clone();
                *slot.lock().unwrap() = Unlock::Running;
                let ctx = ui.ctx().clone();
                std::thread::spawn(move || {
                    let keys = Arc::new(Keys::new(&pw));
                    let r = match first {
                        None => Ok(()),
                        Some(f) => photos::check(&f, &keys),
                    };
                    *slot.lock().unwrap() = match r {
                        Ok(()) => Unlock::Done(keys),
                        Err(photos::Error::WrongPassword) => Unlock::Failed("Mot de passe incorrect.".into()),
                        Err(e) => Unlock::Failed(format!("Impossible : {e}")),
                    };
                    ctx.request_repaint();
                });
            }
        });
    }

    fn start_workers(&mut self) {
        if self.started {
            return;
        }
        self.started = true;
        let n = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).clamp(2, 6) - 1;
        for _ in 0..n {
            let pool = self.pool.clone();
            std::thread::spawn(move || pool.work());
        }
    }

    fn collect(&mut self) {
        let epoch = self.pool.epoch.load(Ordering::SeqCst);
        let done: Vec<Done> = std::mem::take(&mut *self.pool.done.lock().unwrap());
        for (g, path, full, r) in done {
            if g != epoch {
                continue;
            }
            if full {
                if let Some((p, st)) = &mut self.full
                    && *p == path {
                        *st = match r {
                            Ok((t, s)) => State::Ready(t, s),
                            Err(e) => State::Failed(e),
                        };
                    }
                continue;
            }
            match r {
                Err(e) if e.is_empty() => {
                    self.thumbs.remove(&path);
                }
                r => {
                    if let Some(t) = self.thumbs.get_mut(&path) {
                        t.state = match r {
                            Ok((t, s)) => State::Ready(t, s),
                            Err(e) => State::Failed(e),
                        };
                    }
                }
            }
        }
        // Trop de vignettes en mémoire : on oublie celles qui n'ont pas été vues depuis longtemps
        if self.thumbs.len() > MAX_THUMBS {
            let mut old: Vec<(u64, PathBuf)> = self.thumbs.iter().filter(|(_, t)| !matches!(t.state, State::Pending)).map(|(p, t)| (t.seen, p.clone())).collect();
            old.sort();
            for (_, p) in old.into_iter().take(self.thumbs.len() - MAX_THUMBS * 4 / 5) {
                self.thumbs.remove(&p);
            }
        }
    }

    /// La galerie (page déverrouillée).
    pub fn browse(&mut self, ui: &mut egui::Ui, dir: &Path, shared: &Arc<crate::state::Shared>) {
        self.frame += 1;
        self.collect();
        self.refresh(dir);
        self.delete_dialog(ui.ctx(), shared);
        // Version de développement : photo ouverte ou photos choisies d'office (captures d'écran)
        if cfg!(debug_assertions) && self.frame == 2 {
            let photos: Vec<PathBuf> = self.items.iter().filter(|i| !i.video).map(|i| i.stored.path.clone()).collect();
            if std::env::var("ENTREPOT_PHOTO_VUE").is_ok() {
                self.viewer = photos.first().cloned();
            }
            if let Some(n) = std::env::var("ENTREPOT_PHOTO_CHOIX").ok().and_then(|v| v.parse::<usize>().ok()) {
                self.selected.extend(photos.into_iter().take(n));
            }
        }
        if let Some(path) = self.viewer.clone() {
            if self.items.iter().any(|i| i.stored.path == path) {
                self.viewer(ui, &path, shared);
                return;
            }
            self.viewer = None;
        }
        let p = pal(ui);
        let photos_n = self.items.iter().filter(|i| !i.video).count();
        let videos_n = self.items.len() - photos_n;
        let (l1, l2) = (format!("Photos · {photos_n}"), format!("Vidéos · {videos_n}"));
        ui.horizontal(|ui| {
            look::segmented(ui, &mut self.kind, &[(Kind::Photos, &l1), (Kind::Videos, &l2)]);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Verrouiller").on_hover_text("Oublie le mot de passe et ferme les photos").clicked() {
                    self.lock();
                }
            });
        });
        if !self.unlocked {
            return;
        }
        ui.add_space(10.0);
        let shown: Vec<usize> = (0..self.items.len()).filter(|&i| self.items[i].video == (self.kind == Kind::Videos)).collect();
        self.action_bar(ui, &shown, shared);
        self.task_line(ui);
        ui.add_space(6.0);
        if shown.is_empty() {
            ui.add_space(20.0);
            ui.label(RichText::new(if self.kind == Kind::Videos { "Aucune vidéo sur cet ordinateur." } else { "Aucune photo sur cet ordinateur." }).color(p.weak));
            return;
        }

        let width = ui.available_width();
        let gap = 6.0;
        let cols = (((width + gap) / (THUMB_SIDE + gap)).floor() as usize).max(2);
        let side = (width - gap * (cols - 1) as f32) / cols as f32;
        let any_selected = !self.selected.is_empty();
        let mut want: Vec<PathBuf> = Vec::new();
        let mut clicked: Option<(PathBuf, bool)> = None;
        let groups: Vec<Vec<usize>> = shown.chunk_by(|a, b| self.items[*a].month == self.items[*b].month).map(<[usize]>::to_vec).collect();
        for group in &groups {
            ui.add_space(10.0);
            ui.label(RichText::new(&self.items[group[0]].month).semibold().size(15.0));
            ui.add_space(4.0);
            for row in group.chunks(cols) {
                let (rect, _) = ui.allocate_exact_size(Vec2::new(width, side), Sense::hover());
                if ui.is_rect_visible(rect) {
                    for (i, &idx) in row.iter().enumerate() {
                        let r = Rect::from_min_size(rect.min + Vec2::new(i as f32 * (side + gap), 0.0), Vec2::splat(side));
                        if let Some(c) = self.tile(ui, r, idx, any_selected, &mut want) {
                            clicked = Some(c);
                        }
                    }
                }
                ui.add_space(gap);
            }
        }
        for path in want {
            self.thumbs.insert(path.clone(), Thumb { state: State::Pending, seen: self.frame });
            self.pool.push(path, false);
        }
        if let Some((path, toggle)) = clicked {
            if toggle {
                if !self.selected.remove(&path) {
                    self.selected.insert(path);
                }
            } else if let Some(it) = self.items.iter().find(|i| i.stored.path == path) {
                if it.video {
                    let (p, n) = (it.stored.path.clone(), it.stored.nom.clone());
                    self.open_outside(p, n);
                } else {
                    self.viewer = Some(path);
                }
            }
        }
    }

    /// Une vignette. Renvoie (chemin, sélection ?) si elle a été cliquée.
    fn tile(&mut self, ui: &mut egui::Ui, r: Rect, idx: usize, any_selected: bool, want: &mut Vec<PathBuf>) -> Option<(PathBuf, bool)> {
        let p = pal(ui);
        let it = &self.items[idx];
        let path = &it.stored.path;
        let resp = ui.interact(r, ui.scope_id().with(path), Sense::click());
        let painter = ui.painter_at(r);
        painter.rect_filled(r, 6, p.track);
        if it.video {
            // Pas de vignette pour les vidéos : un bouton « lecture » et le nom
            let c = r.center() - Vec2::new(0.0, 8.0);
            painter.circle_filled(c, 22.0, Color32::from_black_alpha(110));
            let t = 9.0;
            painter.add(egui::Shape::convex_polygon(vec![c + Vec2::new(-t * 0.6, -t), c + Vec2::new(-t * 0.6, t), c + Vec2::new(t, 0.0)], Color32::WHITE, Stroke::NONE));
            let name: String = if it.stored.nom.chars().count() > 22 { format!("{}…", it.stored.nom.chars().take(21).collect::<String>()) } else { it.stored.nom.clone() };
            painter.text(Pos2::new(r.center().x, r.bottom() - 26.0), egui::Align2::CENTER_CENTER, name, egui::FontId::proportional(11.5), p.weak);
            painter.text(Pos2::new(r.center().x, r.bottom() - 12.0), egui::Align2::CENTER_CENTER, crate::app::size_text(it.stored.taille), egui::FontId::proportional(11.0), p.weak);
        } else {
            match self.thumbs.get_mut(path) {
                None => want.push(path.clone()),
                Some(t) => {
                    t.seen = self.frame;
                    match &t.state {
                        State::Ready(tex, [w, h]) => {
                            let (w, h) = (*w as f32, *h as f32);
                            // Recadrée au carré, au centre
                            let uv = if w > h {
                                let m = (1.0 - h / w) / 2.0;
                                Rect::from_min_max(Pos2::new(m, 0.0), Pos2::new(1.0 - m, 1.0))
                            } else {
                                let m = (1.0 - w / h) / 2.0;
                                Rect::from_min_max(Pos2::new(0.0, m), Pos2::new(1.0, 1.0 - m))
                            };
                            egui::Image::new((tex.id(), r.size())).uv(uv).corner_radius(6).paint_at(ui, r);
                        }
                        State::Pending => {
                            egui::Spinner::new().size(18.0).color(p.weak).paint_at(ui, Rect::from_center_size(r.center(), Vec2::splat(18.0)));
                        }
                        State::Failed(e) => {
                            painter.text(r.center() - Vec2::new(0.0, 8.0), egui::Align2::CENTER_CENTER, e, egui::FontId::proportional(12.0), p.weak);
                            let name: String = it.stored.nom.chars().take(22).collect();
                            painter.text(r.center() + Vec2::new(0.0, 10.0), egui::Align2::CENTER_CENTER, name, egui::FontId::proportional(11.0), p.weak);
                        }
                    }
                }
            }
        }
        let selected = self.selected.contains(path);
        let dot = r.left_top() + Vec2::new(17.0, 17.0);
        if selected {
            painter.rect_stroke(r, 6, Stroke::new(3.0, p.accent), StrokeKind::Inside);
            painter.circle_filled(dot, 10.0, p.accent);
            painter.line_segment([dot + Vec2::new(-4.5, 0.0), dot + Vec2::new(-1.5, 3.5)], Stroke::new(2.0, Color32::WHITE));
            painter.line_segment([dot + Vec2::new(-1.5, 3.5), dot + Vec2::new(4.5, -3.5)], Stroke::new(2.0, Color32::WHITE));
        } else if resp.hovered() || any_selected {
            painter.circle_filled(dot, 10.0, Color32::from_black_alpha(80));
            painter.circle_stroke(dot, 10.0, Stroke::new(1.5, Color32::WHITE));
        }
        if resp.hovered() {
            painter.rect_stroke(r, 6, Stroke::new(1.0, p.border), StrokeKind::Inside);
        }
        let resp = resp.on_hover_text(format!("{} · {}", it.stored.nom, crate::app::size_text(it.stored.taille)));
        if resp.clicked() {
            let on_dot = resp.interact_pointer_pos().is_some_and(|pos| pos.distance(dot) <= 16.0);
            let mods = ui.input(|i| i.modifiers);
            return Some((path.clone(), on_dot || any_selected || mods.command || mods.shift));
        }
        None
    }

    fn action_bar(&mut self, ui: &mut egui::Ui, shown: &[usize], shared: &Arc<crate::state::Shared>) {
        let p = pal(ui);
        let busy = self.task.lock().unwrap().running.is_some();
        ui.horizontal_wrapped(|ui| {
            if self.selected.is_empty() {
                ui.label(RichText::new(if self.kind == Kind::Videos {
                    "Clique sur une vidéo pour la lire. Pour en choisir plusieurs : le rond en haut à gauche (ou Cmd/Ctrl + clic)."
                } else {
                    "Clique sur une photo pour l'agrandir. Pour en choisir plusieurs : le rond en haut à gauche (ou Cmd/Ctrl + clic)."
                }).color(p.weak));
                if !shown.is_empty() && ui.button("Tout sélectionner").clicked() {
                    self.selected.extend(shown.iter().map(|&i| self.items[i].stored.path.clone()));
                }
            } else {
                let n = self.selected.len();
                ui.label(RichText::new(plural(n, "sélectionnée", "sélectionnées")).semibold());
                if ui.add_enabled(!busy, egui::Button::new("Enregistrer vers…")).on_hover_text("Écrit une copie lisible dans le dossier choisi").clicked() {
                    let list = self.selected_items();
                    self.save(list, ui.ctx(), shared);
                }
                if ui.add_enabled(!busy, egui::Button::new(RichText::new("Supprimer…").color(p.bad))).clicked() {
                    self.confirm_delete = Some(self.selected.iter().cloned().collect());
                }
                if ui.button("Tout sélectionner").clicked() {
                    self.selected.extend(shown.iter().map(|&i| self.items[i].stored.path.clone()));
                }
                if ui.button("Désélectionner").clicked() {
                    self.selected.clear();
                }
            }
        });
    }

    fn selected_items(&self) -> Vec<(PathBuf, String)> {
        self.items.iter().filter(|i| self.selected.contains(&i.stored.path)).map(|i| (i.stored.path.clone(), i.stored.nom.clone())).collect()
    }

    fn task_line(&mut self, ui: &mut egui::Ui) {
        let p = pal(ui);
        let t = self.task.lock().unwrap();
        if let Some(label) = &t.running {
            let (d, n) = t.progress;
            ui.add_space(6.0);
            if n > 1 {
                ui.add(egui::ProgressBar::new(d as f32 / n as f32).text(format!("{label} {d} / {n}")).desired_width(360.0));
            } else {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(label);
                });
            }
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
        } else if let Some((m, bad)) = &t.result {
            ui.add_space(6.0);
            ui.colored_label(if *bad { p.bad } else { p.good }, m);
        }
    }

    /// Déchiffre [list] dans un dossier choisi (copie lisible).
    fn save(&mut self, list: Vec<(PathBuf, String)>, ctx: &egui::Context, shared: &Arc<crate::state::Shared>) {
        let Some(keys) = self.pool.keys.read().unwrap().clone() else { return };
        if list.is_empty() {
            return;
        }
        let start = std::env::home_dir().map(|h| if h.join("Pictures").is_dir() { h.join("Pictures") } else { h }).unwrap_or_default();
        let Some(to) = rfd::FileDialog::new().set_title("Où enregistrer les photos (copie lisible) ?").set_directory(&start).pick_folder() else { return };
        let task = self.task.clone();
        *task.lock().unwrap() = Task { running: Some("Enregistrement…".into()), progress: (0, list.len()), result: None };
        let (ctx, shared) = (ctx.clone(), shared.clone());
        std::thread::spawn(move || {
            let (mut ok, mut bad) = (0, 0);
            for (i, (path, name)) in list.iter().enumerate() {
                task.lock().unwrap().progress = (i, list.len());
                ctx.request_repaint();
                match photos::decrypt_to(path, &photos::free_name(&to, name), &keys) {
                    Ok(()) => ok += 1,
                    Err(_) => bad += 1,
                }
            }
            if ok > 0 {
                shared.log(format!("Photos : {} vers {}", plural(ok, "enregistrée", "enregistrées"), to.display()));
                crate::app::open_path(&to);
            }
            let msg = if bad == 0 {
                (format!("{} dans {}.", plural(ok, "enregistrée", "enregistrées"), to.display()), false)
            } else {
                (format!("{}, {} (autre mot de passe ou fichier abîmé).", plural(ok, "enregistrée", "enregistrées"), plural(bad, "illisible", "illisibles")), true)
            };
            let mut t = task.lock().unwrap();
            t.running = None;
            t.result = Some(msg);
            ctx.request_repaint();
        });
    }

    /// Vidéo (ou image que DomoTech ne sait pas afficher) : déchiffrée dans un dossier temporaire et ouverte
    /// avec l'appli de l'ordinateur. Effacée au verrouillage.
    fn open_outside(&mut self, path: PathBuf, name: String) {
        let Some(keys) = self.pool.keys.read().unwrap().clone() else { return };
        if self.task.lock().unwrap().running.is_some() {
            return;
        }
        let task = self.task.clone();
        *task.lock().unwrap() = Task { running: Some(format!("Ouverture de {name}…")), progress: (0, 1), result: None };
        let ctx = self.pool.ctx.clone();
        std::thread::spawn(move || {
            let dest = play_dir().join(&name);
            let r = if dest.exists() { Ok(()) } else { photos::decrypt_to(&path, &dest, &keys) };
            let mut t = task.lock().unwrap();
            t.running = None;
            match r {
                Ok(()) => {
                    open_file(&dest);
                    t.result = Some((format!("{name} ouverte avec l'appli de l'ordinateur. Sa copie lisible est effacée quand tu verrouilles."), false));
                }
                Err(e) => t.result = Some((format!("{name} : {e}"), true)),
            }
            ctx.request_repaint();
        });
    }

    fn delete_dialog(&mut self, ctx: &egui::Context, shared: &Arc<crate::state::Shared>) {
        let Some(list) = self.confirm_delete.clone() else { return };
        let n = list.len();
        let mut close = false;
        let mut confirm = false;
        let r = egui::Modal::new(egui::Id::unique("effacer-photos")).show(ctx, |ui| {
            let p = pal(ui);
            ui.set_max_width(420.0);
            ui.label(RichText::new(if n > 1 { format!("Supprimer ces {n} photos et vidéos de l'ordinateur ?") } else { "Supprimer de l'ordinateur ?".to_string() }).semibold().size(16.0));
            ui.add_space(6.0);
            ui.label("Elles restent sur le téléphone. DomoTech ne les renverra pas tout seul : pour en remettre une sur l'ordinateur, choisis-la sur le téléphone (onglet Photos) et « Envoyer ».");
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui.add(egui::Button::new(RichText::new("Supprimer").color(Color32::WHITE).semibold()).fill(p.bad).corner_radius(8)).clicked() {
                    confirm = true;
                }
                if ui.button("Annuler").clicked() {
                    close = true;
                }
            });
        });
        if r.should_close() {
            close = true;
        }
        if confirm {
            let mut ok = 0;
            let mut failed = Vec::new();
            for p in &list {
                match std::fs::remove_file(p) {
                    Ok(()) => ok += 1,
                    Err(e) => failed.push(e.to_string()),
                }
            }
            // Dans le visualiseur : on passe à la photo suivante
            if let Some(v) = &self.viewer
                && list.contains(v) {
                    let photos: Vec<&PathBuf> = self.items.iter().filter(|i| !i.video).map(|i| &i.stored.path).collect();
                    let pos = photos.iter().position(|p| *p == v).unwrap_or(0);
                    self.viewer = photos.iter().skip(pos + 1).chain(photos.iter().take(pos).rev()).find(|p| !list.contains(p)).map(|p| (*p).clone());
                }
            for p in &list {
                self.selected.remove(p);
                self.thumbs.remove(p);
            }
            self.items.retain(|i| !list.contains(&i.stored.path));
            self.listed = Some(Instant::now());
            self.changed = true;
            if ok > 0 {
                shared.log(format!("Photos : {} de l'ordinateur", plural(ok, "supprimée", "supprimées")));
            }
            *self.task.lock().unwrap() = Task {
                result: Some(if failed.is_empty() {
                    (format!("{} de l'ordinateur.", plural(ok, "supprimée", "supprimées")), false)
                } else {
                    (format!("{} ; impossible pour {} ({}).", plural(ok, "supprimée", "supprimées"), failed.len(), failed[0]), true)
                }),
                ..Default::default()
            };
            close = true;
        }
        if close {
            self.confirm_delete = None;
        }
    }

    /// Une photo en grand, avec photo précédente / suivante.
    fn viewer(&mut self, ui: &mut egui::Ui, path: &PathBuf, shared: &Arc<crate::state::Shared>) {
        let p = pal(ui);
        let list: Vec<usize> = (0..self.items.len()).filter(|&i| !self.items[i].video).collect();
        let pos = list.iter().position(|&i| self.items[i].stored.path == *path).unwrap_or(0);
        let item = &self.items[list[pos]];
        let (name, size, month) = (item.stored.nom.clone(), item.stored.taille, item.month.clone());
        let mut go: Option<usize> = None;
        let mut close = false;
        let busy = self.task.lock().unwrap().running.is_some();
        // Fenêtre étroite : les boutons passent sous le nom, qui est raccourci s'il est trop long
        let narrow = ui.available_width() < 800.0;
        let mut actions = |ui: &mut egui::Ui| {
            if ui.add_enabled(!busy, egui::Button::new(RichText::new("Supprimer…").color(p.bad))).clicked() {
                self.confirm_delete = Some(vec![path.clone()]);
            }
            if ui.add_enabled(!busy, egui::Button::new("Enregistrer vers…")).clicked() {
                self.save(vec![(path.clone(), name.clone())], ui.ctx(), shared);
            }
            if ui.add_enabled(pos + 1 < list.len(), egui::Button::new("  ›  ")).on_hover_text("Suivante (→)").clicked() {
                go = Some(pos + 1);
            }
            if ui.add_enabled(pos > 0, egui::Button::new("  ‹  ")).on_hover_text("Précédente (←)").clicked() {
                go = pos.checked_sub(1);
            }
        };
        ui.horizontal(|ui| {
            if ui.button("‹  Toutes les photos").clicked() {
                close = true;
            }
            ui.add_space(8.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if !narrow { actions(ui); }
                ui.label(RichText::new(format!("{} / {}", pos + 1, list.len())).color(p.weak));
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| ui.add(egui::Label::new(RichText::new(&name).semibold()).truncate()));
            });
        });
        if narrow {
            ui.horizontal(|ui| ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| actions(ui)));
        }
        if self.confirm_delete.is_none() {
            ui.input(|i| {
                if i.key_pressed(egui::Key::Escape) {
                    close = true;
                }
                if i.key_pressed(egui::Key::ArrowRight) && pos + 1 < list.len() {
                    go = Some(pos + 1);
                }
                if i.key_pressed(egui::Key::ArrowLeft) && pos > 0 {
                    go = Some(pos - 1);
                }
            });
        }
        self.task_line(ui);
        ui.add_space(8.0);

        if self.full.as_ref().is_none_or(|(fp, _)| fp != path) {
            self.full = Some((path.clone(), State::Pending));
            self.pool.push(path.clone(), true);
        }
        let h = (ui.ctx().content_rect().height() - if narrow { 262.0 } else { 190.0 }).max(280.0);
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), h), Sense::click());
        ui.painter().rect_filled(rect, 8, if ui.visuals().dark_mode { Color32::from_gray(12) } else { Color32::from_gray(30) });
        let fit = |w: usize, h: usize| {
            let (w, h) = (w as f32, h as f32);
            let s = (rect.width() / w).min(rect.height() / h);
            Rect::from_center_size(rect.center(), Vec2::new(w * s, h * s))
        };
        let mut failed = None;
        match &self.full {
            Some((_, State::Ready(tex, [w, h]))) => {
                egui::Image::new((tex.id(), rect.size())).paint_at(ui, fit(*w, *h));
            }
            Some((_, State::Failed(e))) => failed = Some(e.clone()),
            _ => {
                // En attendant la grande image : la vignette, puis la grande à sa place
                if let Some(Thumb { state: State::Ready(tex, [w, h]), .. }) = self.thumbs.get(path) {
                    egui::Image::new((tex.id(), rect.size())).tint(Color32::from_gray(170)).paint_at(ui, fit(*w, *h));
                }
                egui::Spinner::new().size(28.0).color(Color32::WHITE).paint_at(ui, Rect::from_center_size(rect.center(), Vec2::splat(28.0)));
            }
        }
        if let Some(e) = failed {
            ui.painter().text(rect.center() - Vec2::new(0.0, 14.0), egui::Align2::CENTER_CENTER, e, egui::FontId::proportional(15.0), Color32::WHITE);
            // Posé sur l'image sans déplacer la suite de la page (la légende reste dessous)
            let place = Rect::from_center_size(rect.center() + Vec2::new(0.0, 18.0), Vec2::new(280.0, 28.0));
            let b = ui.new_child(egui::UiBuilder::new().max_rect(place)).add_sized(place.size(), egui::Button::new("Ouvrir avec l'appli de l'ordinateur"));
            if b.clicked() {
                self.open_outside(path.clone(), name.clone());
            }
        }
        // Clic à gauche / à droite de l'image : précédente / suivante
        if resp.clicked()
            && let Some(pt) = resp.interact_pointer_pos() {
                if pt.x < rect.left() + rect.width() * 0.3 && pos > 0 {
                    go = Some(pos - 1);
                } else if pt.x > rect.right() - rect.width() * 0.3 && pos + 1 < list.len() {
                    go = Some(pos + 1);
                }
            }
        ui.add_space(6.0);
        ui.label(RichText::new(format!("{month} · {} · chiffrée sur l'ordinateur, affichée sans copie", crate::app::size_text(size))).color(p.weak));
        if close {
            self.viewer = None;
            self.full = None;
        } else if let Some(i) = go {
            self.viewer = Some(self.items[list[i]].stored.path.clone());
        }
    }
}

/// Ouvre un fichier avec l'appli choisie par l'ordinateur (lecteur vidéo…).
fn open_file(p: &Path) {
    #[cfg(target_os = "macos")]
    let cmd = "open";
    #[cfg(target_os = "windows")]
    let cmd = "explorer";
    #[cfg(all(unix, not(target_os = "macos")))]
    let cmd = "xdg-open";
    let _ = std::process::Command::new(cmd).arg(p).spawn();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_and_orients() {
        // Une image PNG 400 × 200 : vignette de 300 px sur le petit côté, proportions gardées
        let img = image::RgbaImage::from_pixel(400, 200, image::Rgba([10, 20, 30, 255]));
        let mut png = Vec::new();
        image::DynamicImage::ImageRgba8(img).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let t = decode(&png, false).unwrap();
        assert_eq!(t.resolution(), [400, 200]); // pas agrandie
        let big = image::RgbaImage::from_pixel(1200, 600, image::Rgba([0, 0, 0, 255]));
        let mut png = Vec::new();
        image::DynamicImage::ImageRgba8(big).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        assert_eq!(decode(&png, false).unwrap().resolution(), [600, 300]);
        assert_eq!(decode(&png, true).unwrap().resolution(), [1200, 600]);
        assert!(decode(b"pas une image", false).is_err());
    }
}

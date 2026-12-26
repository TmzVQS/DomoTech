//! La fenêtre : menu à gauche (accueil, statistiques des trois applis, jumelage, journal,
//! réglages) et l'icône de la barre de menus.

use crate::look::Weight;
use crate::look::{self, card, card_title, pal};
use crate::pairing::{pairing_uri, Identity};
use crate::services::{host_name, local_ip, mac_addr};
use crate::state::Shared;
use crate::stats::{self, ChartKind, Period, Report};
use crate::store::{Source, Store};
use crate::system;
use chrono::{Local, NaiveDate};
use eframe::egui::{self, RichText, Vec2};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::SystemTime;

#[derive(Clone, Copy, PartialEq)]
pub enum Page {
    Home,
    Calendar,
    Stats(Source),
    Photos,
    Pair,
    Journal,
    Settings,
}

/// Demandes venant du menu de la barre de menus (autre fil d'exécution).
pub static MENU_REQUEST: AtomicU8 = AtomicU8::new(0);
const REQ_OPEN: u8 = 1;
const REQ_PAIR: u8 = 2;
const REQ_QUIT: u8 = 3;

/// Résultat d'un déplacement du dossier, rempli par le fil qui le fait.
type MoveSlot = Arc<Mutex<Option<Result<PathBuf, String>>>>;


/// Tout ce qui doit rester vivant tant que l'appli tourne.
pub struct Keep {
    pub runtime: tokio::runtime::Runtime,
    pub running: crate::services::Running,
    pub watcher: Option<notify::RecommendedWatcher>,
}


#[derive(Clone)]
enum Load {
    Loading,
    Ready { data: Loaded, file: String, stamp: Option<SystemTime> },
    NeedPassword { error: Option<String> },
    Failed { error: String, file: String },
}

struct StatsView {
    period: Period,
    anchor: NaiveDate,
    /// Dessin choisi pour chaque graphique (par titre).
    kinds: HashMap<String, ChartKind>,
    /// Tous les graphiques, ou seulement les premiers.
    all_charts: bool,
    /// Rapport calculé et ce qui l'a produit (période, jour, fichier).
    cached: Option<((Period, NaiveDate, String), Report)>,
}

/// Installation d'une mise à jour : (octets reçus, total), ou le message d'échec.
type InstallState = Result<(u64, u64), String>;

pub struct EntrepotApp {
    /// Photos déchiffrées en mémoire (page Photos déverrouillée)
    gallery: crate::gallery::Gallery,
    /// Rendez-vous de Calendrimoi
    calendar: crate::calview::CalendarPage,
    /// Nombre et taille des photos reçues (relu toutes les 10 s)
    photo_summary: Option<(std::time::Instant, usize, u64)>,
    /// NutriFood : compter les journées incomplètes dans les moyennes (non par défaut)
    keep_partial: bool,
    page: Page,
    store: Store,
    shared: Arc<Shared>,
    identity: Identity,
    identity_file: PathBuf,
    token: Arc<RwLock<String>>,
    wake: Arc<RwLock<Option<String>>>,
    port: u16,
    qr: Option<(String, egui::TextureHandle)>,
    confirm_new_pairing: bool,
    quitting: bool,
    tray: Option<Tray>,
    loads: Arc<Mutex<HashMap<Source, Load>>>,
    views: HashMap<Source, StatsView>,
    password: String,
    remember: bool,
    autostart: bool,
    message: Option<(String, bool)>,
    update: Arc<Mutex<Option<system::Update>>>,
    /// Installation de la mise à jour en cours : (reçu, total), ou le message d'échec
    installing: Arc<Mutex<Option<InstallState>>>,
    /// Dernière recherche de mise à jour (bouton « Vérifier maintenant »)
    update_check: Arc<Mutex<UpdateCheck>>,
    /// Recherche automatique (au lancement puis une fois par jour)
    auto_update: Arc<std::sync::atomic::AtomicBool>,
    /// Déplacement du dossier en cours (résultat quand il est fini).
    moving: Option<MoveSlot>,
    _keep: Keep,
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
struct Tray {
    _icon: tray_icon::TrayIcon,
    status: tray_icon::menu::MenuItem,
    last_status: String,
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
impl Tray {
    fn set_status(&mut self, s: String) {
        if self.last_status != s {
            self.status.set_text(&s);
            self.last_status = s;
        }
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
struct Tray;

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
impl Tray {
    fn set_status(&mut self, _s: String) {}
}

use crate::datasets::{encrypted, keyring_entry, Loaded};

impl EntrepotApp {
    #[allow(clippy::too_many_arguments)]
    pub fn new(cc: &eframe::CreationContext, store: Store, shared: Arc<Shared>, mut identity: Identity, identity_file: PathBuf, token: Arc<RwLock<String>>,
               wake: Arc<RwLock<Option<String>>>, keep: Keep, hidden: bool) -> Self {
        let ctx = cc.egui_ctx.clone();
        shared.on_change(move || ctx.request_repaint());
        look::install(&cc.egui_ctx);
        if cfg!(debug_assertions) && std::env::var("ENTREPOT_THEME").as_deref() == Ok("clair") {
            cc.egui_ctx.set_theme(egui::Theme::Light);
        }
        crate::reminders::set_store(store.clone());
        crate::reminders::start(shared.clone(), cc.egui_ctx.clone());
        let tray = make_tray(&cc.egui_ctx);
        if hidden && tray.is_some() {
            cc.egui_ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
            want_dock(false);
        } else {
            want_dock(true);
        }
        // Premier lancement : l'Entrepôt démarre avec la session (c'est tout l'intérêt), réglable ensuite
        if !identity.demarrage_regle {
            let ok = system::set_autostart(true).is_ok();
            identity.demarrage_regle = true;
            let _ = identity.save(&identity_file);
            if ok {
                shared.log("DomoTech se lancera à chaque ouverture de session (réglable dans Réglages)");
            }
        }
        // Mise à jour disponible ? Au lancement puis une fois par jour (sauf si l'utilisateur l'a coupé)
        let update = Arc::new(Mutex::new(None));
        let update_check = Arc::new(Mutex::new(UpdateCheck::Idle));
        let auto_update = Arc::new(std::sync::atomic::AtomicBool::new(!identity.maj_manuelle));
        {
            let (u, st, auto, ctx) = (update.clone(), update_check.clone(), auto_update.clone(), cc.egui_ctx.clone());
            std::thread::spawn(move || loop {
                if auto.load(Ordering::SeqCst) {
                    run_update_check(&u, &st, &ctx);
                }
                std::thread::sleep(std::time::Duration::from_secs(24 * 3600));
            });
        }
        let port = keep.running.port;
        let never = Source::ALL.iter().all(|s| store.files(*s).is_empty());
        let today = Local::now().date_naive();
        // Version de développement : page de départ choisie (captures d'écran, essais)
        let start = if cfg!(debug_assertions) {
            match std::env::var("ENTREPOT_PAGE").as_deref() {
                Ok("nutrifood") => Some(Page::Stats(Source::NutriFood)),
                Ok("melodyx") => Some(Page::Stats(Source::MeloDyx)),
                Ok("monivie") => Some(Page::Stats(Source::MoniVie)),
                Ok("monisport") => Some(Page::Stats(Source::MoniSport)),
                Ok("jumeler") => Some(Page::Pair),
                Ok("photos") => Some(Page::Photos),
                Ok("calendrier") => Some(Page::Calendar),
                Ok("journal") => Some(Page::Journal),
                Ok("reglages") => Some(Page::Settings),
                _ => None,
            }
        } else {
            None
        };
        // Dessins choisis pour les graphiques, retenus d'un lancement à l'autre (« appli|titre » → dessin)
        let saved: HashMap<String, String> = cc.storage.and_then(|st| st.get_string(KINDS_KEY)).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        let mut views: HashMap<Source, StatsView> = Source::ALL
            .iter()
            .map(|s| {
                let kinds = saved.iter().filter_map(|(k, v)| Some((k.strip_prefix(&format!("{}|", s.id()))?.to_string(), ChartKind::from_id(v)?))).collect();
                (*s, StatsView { period: Period::Week, anchor: today, kinds, all_charts: false, cached: None })
            })
            .collect();
        if cfg!(debug_assertions)
            && let Ok(p) = std::env::var("ENTREPOT_PERIODE") {
                let period = match p.as_str() { "jour" => Period::Day, "mois" => Period::Month, "annee" => Period::Year, _ => Period::Week };
                views.values_mut().for_each(|v| v.period = period);
            }
        let keep_partial = cc.storage.and_then(|st| st.get_string(PARTIAL_KEY)).is_some_and(|v| v == "oui");
        let mut app = EntrepotApp {
            installing: Arc::new(Mutex::new(None)),
            update_check,
            auto_update,
            gallery: { crate::gallery::clean_temp(); crate::gallery::Gallery::new(&cc.egui_ctx) },
            calendar: Default::default(),
            photo_summary: None,
            keep_partial,
            page: start.unwrap_or(if never { Page::Pair } else { Page::Home }),
            store,
            shared,
            identity,
            identity_file,
            token,
            wake,
            port,
            qr: None,
            confirm_new_pairing: false,
            quitting: false,
            tray,
            loads: Arc::new(Mutex::new(HashMap::new())),
            views,
            password: String::new(),
            remember: true,
            autostart: system::autostart_enabled(),
            message: None,
            update,
            moving: None,
            _keep: keep,
        };
        if cfg!(debug_assertions)
            && let Ok(p) = std::env::var("ENTREPOT_DEPLACER") {
                app.move_store(PathBuf::from(p), &cc.egui_ctx);
            }
        app
    }

    fn uri(&self) -> String {
        let mut id = self.identity.clone();
        id.port = self.port;
        pairing_uri(&id, &format!("{}.local", host_name()), local_ip().as_deref(), mac_addr().as_deref())
    }

    fn qr_texture(&mut self, ctx: &egui::Context) -> egui::TextureHandle {
        let uri = self.uri();
        if let Some((u, t)) = &self.qr
            && *u == uri {
                return t.clone();
            }
        let code = qrcode::QrCode::new(uri.as_bytes()).expect("QR");
        let w = code.width();
        let border = 3;
        let size = w + 2 * border;
        let mut pixels = vec![egui::Color32::WHITE; size * size];
        for y in 0..w {
            for x in 0..w {
                if code[(x, y)] == qrcode::Color::Dark {
                    pixels[(y + border) * size + x + border] = egui::Color32::from_rgb(0x1d, 0x22, 0x28);
                }
            }
        }
        let tex = ctx.load_texture("qr", egui::ColorImage::new([size, size], pixels), egui::TextureOptions::NEAREST);
        self.qr = Some((uri, tex.clone()));
        tex
    }

    fn save_identity(&mut self) {
        if let Err(e) = self.identity.save(&self.identity_file) {
            self.shared.log(format!("Réglages non enregistrés : {e}"));
        }
    }

    fn new_pairing(&mut self) {
        self.identity.new_pairing();
        self.save_identity();
        *self.token.write().unwrap() = self.identity.jeton.clone();
        self.qr = None;
        self.shared.log("Nouveau QR code : le téléphone devra le scanner pour continuer à envoyer");
    }

    /// Pastille, titre, détail de l'état de réception.
    fn status(&self, dark: bool) -> (egui::Color32, String, Option<String>) {
        let p = look::palette(dark);
        let s = self.shared.state.lock().unwrap();
        if let Some(pb) = &s.problem {
            (p.bad, "Problème".into(), Some(pb.clone()))
        } else if let Some(r) = &s.receiving {
            (p.accent, "Réception en cours".into(), Some(r.clone()))
        } else {
            (p.good, "Prêt à recevoir".into(), None)
        }
    }

    // ------------------------------------------------------------------ chargement des sauvegardes

    /// Lit la dernière sauvegarde d'une appli si elle a changé (en arrière-plan).
    fn ensure_loaded(&mut self, src: Source, ctx: &egui::Context) {
        let Some(path) = self.store.latest(src) else { return };
        let stamp = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
        let file = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        {
            let loads = self.loads.lock().unwrap();
            match loads.get(&src) {
                Some(Load::Loading) | Some(Load::NeedPassword { .. }) => return,
                Some(Load::Ready { file: f, stamp: st, .. }) if *f == file && *st == stamp => return,
                Some(Load::Failed { file: f, .. }) if *f == file => return,
                _ => {}
            }
        }
        let password = if encrypted(src) {
            match crate::datasets::password(src) {
                Some(p) => Some(p),
                None => {
                    self.loads.lock().unwrap().insert(src, Load::NeedPassword { error: None });
                    return;
                }
            }
        } else {
            None
        };
        self.start_load(src, path, file, stamp, password, false, ctx);
    }

    #[allow(clippy::too_many_arguments)]
    fn start_load(&self, src: Source, path: PathBuf, file: String, stamp: Option<SystemTime>, password: Option<String>, remember: bool, ctx: &egui::Context) {
        self.loads.lock().unwrap().insert(src, Load::Loading);
        let (loads, ctx) = (self.loads.clone(), ctx.clone());
        std::thread::spawn(move || {
            let failed = |e: String| Load::Failed { error: e, file: file.clone() };
            let result = (|| -> Result<Loaded, Load> {
                let bytes = std::fs::read(&path).map_err(|e| failed(format!("Lecture impossible : {e}")))?;
                let data = crate::datasets::read(src, &bytes, password.as_deref()).map_err(|e| match e {
                    crate::datasets::ReadError::WrongPassword(e) => Load::NeedPassword { error: Some(e) },
                    crate::datasets::ReadError::Failed(e) => failed(e),
                })?;
                if encrypted(src)
                    && remember
                    && let (Some(e), Some(pw)) = (keyring_entry(src), password.as_deref())
                {
                    let _ = e.set_password(pw);
                }
                Ok(data)
            })();
            let state = match result {
                Ok(data) => Load::Ready { data, file: file.clone(), stamp },
                Err(l) => l,
            };
            loads.lock().unwrap().insert(src, state);
            ctx.request_repaint();
        });
    }

    // ------------------------------------------------------------------ menu

    fn sidebar(&mut self, ui: &mut egui::Ui) {
        let p = pal(ui);
        // Mac : la barre de titre est fondue dans le menu (feux tricolores au-dessus)
        ui.add_space(if cfg!(target_os = "macos") { 38.0 } else { 18.0 });
        ui.horizontal(|ui| {
            ui.add_space(6.0);
            ui.label(RichText::new("DomoTech").size(19.0).semibold());
        });
        let (color, text, _) = self.status(ui.visuals().dark_mode);
        ui.horizontal(|ui| {
            ui.add_space(4.0);
            look::dot(ui, color, 3.5);
            ui.label(RichText::new(text).size(12.0).color(p.weak));
        });
        ui.add_space(14.0);
        let mut item = |ui: &mut egui::Ui, page: Page, icon: look::Icon, label: &str| {
            if look::nav_item(ui, icon, label, self.page == page).clicked() {
                self.page = page;
            }
        };
        let heading = |ui: &mut egui::Ui, t: &str| {
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.add_space(8.0);
                ui.label(RichText::new(t).size(11.0).color(p.weak).semibold());
            });
            ui.add_space(1.0);
        };
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            item(ui, Page::Home, look::Icon::Home, "Accueil");
            heading(ui, "Statistiques");
            for s in [Source::NutriFood, Source::MeloDyx, Source::MoniVie, Source::MoniSport] {
                item(ui, Page::Stats(s), look::source_icon(s), s.label());
            }
            heading(ui, "Téléphone");
            item(ui, Page::Calendar, look::Icon::Calendar, "Calendrier");
            item(ui, Page::Photos, look::Icon::Photo, "Photos");
            heading(ui, "Ordinateur");
            item(ui, Page::Pair, look::Icon::Phone, if ui.available_width() < 190.0 { "Jumeler" } else { "Jumeler un téléphone" });
            item(ui, Page::Journal, look::Icon::List, "Journal");
            item(ui, Page::Settings, look::Icon::Gear, "Réglages");
        });
    }

    fn update_banner(&mut self, ui: &mut egui::Ui) {
        let u = self.update.lock().unwrap().clone();
        if let Some(u) = u {
            let p = pal(ui);
            egui::Frame::new().fill(p.accent_soft).corner_radius(10).inner_margin(12).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("Version {} disponible", u.version)).semibold());
                    let state = self.installing.lock().unwrap().clone();
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| match &state {
                        Some(Ok((done, total))) => {
                            let f = if *total > 0 { *done as f32 / *total as f32 } else { 0.0 };
                            ui.add(egui::ProgressBar::new(f).desired_width(220.0).text(format!("Téléchargement {} %", (f * 100.0) as u32)));
                            ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
                        }
                        _ => {
                            if look::primary(ui, "Installer la mise à jour").clicked() {
                                let job = self.installing.clone();
                                let up = u.clone();
                                let ctx = ui.ctx().clone();
                                *job.lock().unwrap() = Some(Ok((0, 0)));
                                std::thread::spawn(move || {
                                    let j2 = job.clone();
                                    // Ne revient pas si tout va bien : l'appli redémarre dans sa nouvelle version
                                    let r = system::install_update(&up, |d, t| { *j2.lock().unwrap() = Some(Ok((d, t))); ctx.request_repaint(); });
                                    *job.lock().unwrap() = Some(Err(r.err().map(|e| e.to_string()).unwrap_or_default()));
                                    ctx.request_repaint();
                                });
                            }
                        }
                    });
                });
                if let Some(Err(e)) = self.installing.lock().unwrap().clone() {
                    ui.horizontal_wrapped(|ui| {
                        ui.colored_label(p.bad, format!("Installation impossible : {e}."));
                        if ui.link("Télécharger depuis la page de la version").clicked() { system::open_url(&u.url); }
                    });
                }
            });
            ui.add_space(12.0);
        }
    }

    // ------------------------------------------------------------------ pages

    fn home(&mut self, ui: &mut egui::Ui) {
        let p = pal(ui);
        look::title(ui, "Accueil");
        look::subtitle(ui, "Les sauvegardes du téléphone arrivent ici toutes seules, par le Wi-Fi de la maison.");
        ui.add_space(18.0);
        self.update_banner(ui);
        let (color, text, detail) = self.status(ui.visuals().dark_mode);
        let (phone_seen, address, last) = {
            let s = self.shared.state.lock().unwrap();
            (s.phone_seen, s.address.clone(), s.last.clone())
        };
        card(ui, |ui| {
            ui.horizontal(|ui| {
                look::dot(ui, color, 6.0);
                ui.label(RichText::new(text).size(18.0).semibold());
            });
            if let Some(d) = detail {
                ui.label(d);
            }
            ui.label(RichText::new(match phone_seen {
                Some(t) => format!("Téléphone vu {}", when(t)),
                None => "Aucun téléphone ne s'est encore connecté : va dans « Jumeler un téléphone ».".into(),
            }).color(p.weak));
            if let Some(a) = address {
                ui.label(RichText::new(format!("{} · {a}", self.identity.nom)).size(12.0).color(p.weak));
            }
        });
        ui.add_space(14.0);
        let gap = 12.0;
        let cols = if ui.available_width() >= 880.0 { 3 } else if ui.available_width() >= 480.0 { 2 } else { 1 };
        let w = (ui.available_width() - gap * (cols as f32 - 1.0)) / cols as f32;
        const ORDER: [Source; 6] = [Source::NutriFood, Source::MeloDyx, Source::MoniVie, Source::MoniSport, Source::Medifiche, Source::Calendrimoi];
        for chunk in ORDER.chunks(cols) {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for s in chunk {
                    ui.allocate_ui_with_layout(Vec2::new(w, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                        ui.set_width(w);
                        card(ui, |ui| {
                            let n = self.store.files(*s).len();
                            let latest = self.store.latest(*s);
                            let received = match (last.get(s), &latest) {
                                (Some((t, _)), _) => Some(when(*t)),
                                (None, Some(path)) => std::fs::metadata(path).and_then(|m| m.modified()).ok().map(|t| when(chrono::DateTime::<Local>::from(t))),
                                _ => None,
                            };
                            ui.horizontal(|ui| {
                                look::icon_tile(ui, look::source_icon(*s), 34.0);
                                ui.add_space(2.0);
                                ui.vertical(|ui| {
                                    ui.spacing_mut().item_spacing.y = 1.0;
                                    ui.label(RichText::new(s.label()).size(16.0).semibold());
                                    let kept = format!("{n} gardée{}", if n > 1 { "s" } else { "" });
                                    let line = match &received {
                                        Some(t) => format!("Reçue {t} · {kept}"),
                                        None => "Rien reçu pour l'instant".to_string(),
                                    };
                                    ui.label(RichText::new(line).size(12.5).color(p.weak));
                                });
                            });
                            ui.add_space(10.0);
                            if s.has_stats() {
                                if latest.is_some() {
                                    if look::link(ui, "Statistiques ›").clicked() {
                                        self.page = Page::Stats(*s);
                                    }
                                } else {
                                    ui.label(RichText::new("Statistiques dès la première sauvegarde").size(12.5).color(p.weak));
                                }
                            } else {
                                ui.label(RichText::new("Chiffrée, gardée telle quelle").size(12.5).color(p.weak));
                            }
                        });
                    });
                }
            });
            ui.add_space(gap);
        }
        ui.add_space(2.0);
        ui.horizontal_wrapped(|ui| {
            if ui.button("Ouvrir le dossier de DomoTech").clicked() {
                open_path(&self.store.root());
            }
            if ui.button("Ouvrir « À ranger »").on_hover_text("Une sauvegarde déposée ici (clé USB, cloud…) est reconnue et rangée toute seule.").clicked() {
                open_path(&self.store.inbox());
            }
        });
        ui.add_space(4.0);
        ui.label(RichText::new("Astuce : une sauvegarde glissée dans « À ranger » est reconnue et rangée toute seule, même sans téléphone.").size(12.5).color(p.weak));
    }

    fn stats_page(&mut self, ui: &mut egui::Ui, src: Source) {
        let p = pal(ui);
        let ctx = ui.ctx().clone();
        self.ensure_loaded(src, &ctx);
        look::title(ui, src.label());
        let load = self.loads.lock().unwrap().get(&src).cloned();
        let Some(load) = load else {
            look::subtitle(ui, "Aucune sauvegarde reçue pour l'instant.");
            ui.add_space(16.0);
            card(ui, |ui| {
                ui.label(format!("Dès que le téléphone aura envoyé une sauvegarde {}, ses statistiques s'afficheront ici.", src.label()));
                ui.label(RichText::new("Tu peux aussi glisser une sauvegarde dans le dossier « À ranger ».").color(p.weak));
            });
            return;
        };
        match load {
            Load::Loading => {
                look::subtitle(ui, "Lecture de la dernière sauvegarde…");
                ui.add_space(24.0);
                ui.spinner();
            }
            Load::Failed { error, .. } => {
                look::subtitle(ui, "La dernière sauvegarde n'a pas pu être lue.");
                ui.add_space(16.0);
                card(ui, |ui| {
                    ui.colored_label(p.bad, error);
                });
            }
            Load::NeedPassword { error } => self.password_form(ui, src, error),
            Load::Ready { data, file, .. } => {
                look::subtitle(ui, &format!("D'après la dernière sauvegarde reçue : {file}"));
                ui.add_space(16.0);
                self.period_bar(ui, src);
                if src == Source::NutriFood {
                    ui.add_space(8.0);
                    look::toggle(ui, &mut self.keep_partial, "Compter les journées incomplètes dans les moyennes")
                        .on_hover_text("Une journée sous la moitié de l'objectif de calories est sans doute notée à moitié (repas oublié). Par défaut, elle n'est pas comptée dans les moyennes, pour qu'elles restent justes.");
                }
                ui.add_space(16.0);
                let today = Local::now().date_naive();
                let keep_partial = self.keep_partial;
                let view = self.views.get_mut(&src).unwrap();
                let key = (view.period, view.anchor, format!("{file}|{keep_partial}"));
                if view.cached.as_ref().map(|c| &c.0) != Some(&key) {
                    let report = crate::datasets::report(&data, view.period, view.anchor, today, keep_partial);
                    view.cached = Some((key, report));
                }
                let report = view.cached.as_ref().unwrap().1.clone();
                self.report(ui, src, &report);
            }
        }
    }

    fn password_form(&mut self, ui: &mut egui::Ui, src: Source, error: Option<String>) {
        let p = pal(ui);
        look::subtitle(ui, &format!("Les sauvegardes {} sont chiffrées.", src.label()));
        ui.add_space(16.0);
        card(ui, |ui| {
            card_title(ui, "Mot de passe de sauvegarde", None);
            ui.label(format!("C'est celui choisi dans {} › Réglages › Sauvegarde. Il sert seulement à lire les sauvegardes sur cet ordinateur.", src.label()));
            ui.add_space(8.0);
            let field = ui.add(egui::TextEdit::singleline(&mut self.password).password(true).hint_text("Mot de passe").desired_width(300.0));
            look::toggle(ui, &mut self.remember, "Le retenir dans le trousseau de l'ordinateur");
            if let Some(e) = error {
                ui.colored_label(p.bad, e);
            }
            ui.add_space(4.0);
            let go = look::primary(ui, "Ouvrir").clicked() || (field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)));
            if go && !self.password.is_empty()
                && let Some(path) = self.store.latest(src) {
                    let stamp = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
                    let file = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    let pw = std::mem::take(&mut self.password);
                    self.start_load(src, path, file, stamp, Some(pw), self.remember, &ui.ctx().clone());
                }
        });
    }

    fn period_bar(&mut self, ui: &mut egui::Ui, src: Source) {
        let p = pal(ui);
        let today = Local::now().date_naive();
        let view = self.views.get_mut(&src).unwrap();
        // Fenêtre étroite : la navigation va sous les périodes (au lieu d'élargir tout le contenu)
        let layout = if ui.available_width() < 620.0 { egui::Layout::top_down(egui::Align::Min) } else { egui::Layout::left_to_right(egui::Align::Center) };
        ui.with_layout(layout, |ui| {
            let mut period = view.period;
            look::segmented(ui, &mut period, &Period::ALL.map(|x| (x, x.label())));
            if period != view.period {
                view.period = period;
            }
            ui.add_space(12.0);
            // « ‹ Décembre 2026 › Aujourd'hui » : un seul bloc, qui passe à la ligne d'un seul tenant
            ui.horizontal(|ui| {
                let (from, to) = view.period.range(view.anchor);
                if ui.add(egui::Button::new("‹").min_size(Vec2::new(32.0, 30.0))).on_hover_text("Période précédente").clicked() {
                    view.anchor = view.period.shift(view.anchor, -1);
                }
                ui.label(RichText::new(view.period.title(from, to)).size(15.5).semibold());
                if ui.add_enabled(to < today, egui::Button::new("›").min_size(Vec2::new(32.0, 30.0))).on_hover_text("Période suivante").clicked() {
                    view.anchor = view.period.shift(view.anchor, 1).min(today);
                }
                if to < today && ui.add(egui::Button::new(RichText::new("Aujourd'hui").color(p.accent)).frame(false)).clicked() {
                    view.anchor = today;
                }
            });
        });
    }

    fn report(&mut self, ui: &mut egui::Ui, src: Source, r: &Report) {
        let p = pal(ui);
        let period = self.views[&src].period;
        if !r.recap.is_empty() {
            card(ui, |ui| {
                card_title(ui, "Récapitulatif", None);
                for line in &r.recap {
                    // La suite d'une longue phrase s'aligne sous le texte, pas sous la puce
                    ui.horizontal_top(|ui| {
                        ui.label(RichText::new("•").color(p.accent));
                        ui.add(egui::Label::new(line).wrap());
                    });
                }
            });
            ui.add_space(12.0);
        }
        look::kpis(ui, &r.kpis, period.previous_label());
        if !r.charts.is_empty() {
            let cols = if ui.available_width() >= 1150.0 { 3 } else if ui.available_width() >= 700.0 { 2 } else { 1 };
            // Deux rangées de graphiques d'abord (les autres sur demande)
            let first = (cols * 2).max(4);
            let view = self.views.get_mut(&src).unwrap();
            let shown = if view.all_charts { r.charts.len() } else { r.charts.len().min(first) };
            let mut clicked: Option<chrono::NaiveDate> = None;
            let gap = 12.0;
            let w = (ui.available_width() - gap * (cols as f32 - 1.0)) / cols as f32;
            let list: Vec<&stats::Chart> = r.charts.iter().take(shown).collect();
            for line in list.chunks(cols) {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    for c in line {
                        ui.allocate_ui_with_layout(Vec2::new(w, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                            ui.set_width(w);
                            card(ui, |ui| {
                                // Titre sur une ligne : toutes les cartes d'une rangée ont la même hauteur
                                ui.add(egui::Label::new(RichText::new(&c.title).size(15.0).semibold()).truncate()).on_hover_text(&c.title);
                                let mut kind = view.kinds.get(&c.title).copied().filter(|k| c.kinds.contains(k)).unwrap_or(c.kind);
                                if c.kinds.len() > 1 {
                                    ui.add_space(4.0);
                                    look::kind_picker(ui, &mut kind, &c.kinds);
                                    if kind != c.kind || view.kinds.contains_key(&c.title) {
                                        view.kinds.insert(c.title.clone(), kind);
                                    }
                                }
                                ui.add_space(10.0);
                                if let Some(i) = look::chart(ui, c, kind, if cols >= 2 { 200.0 } else { 220.0 }) {
                                    clicked = c.bars[i].date;
                                }
                            });
                        });
                    }
                });
                ui.add_space(gap);
            }
            if r.charts.len() > first {
                let more = r.charts.len() - first;
                let text = if view.all_charts { "Afficher moins de graphiques".to_string() } else { format!("Afficher les {more} autres graphiques") };
                if ui.add(egui::Button::new(RichText::new(text).color(p.accent)).frame(false)).clicked() {
                    view.all_charts = !view.all_charts;
                }
                ui.add_space(gap);
            }
            if let Some(d) = clicked {
                view.period = if view.period == Period::Year { Period::Month } else { Period::Day };
                view.anchor = d;
            }
        }
        look::two_columns(ui, &r.sections);
    }

    fn pair(&mut self, ui: &mut egui::Ui) {
        let p = pal(ui);
        look::title(ui, "Jumeler un téléphone");
        look::subtitle(ui, "Une seule fois : ensuite, tout se fait tout seul.");
        ui.add_space(18.0);
        let tex = self.qr_texture(ui.ctx());
        let wide = ui.available_width() > 680.0;
        let mut copied = false;
        let uri = self.uri();
        let steps = |ui: &mut egui::Ui, copied: &mut bool| {
            for (n, t) in [
                (1, "Installe « DomoTech » sur ton téléphone Android (depuis GitHub) et ouvre-le."),
                (2, "Touche « Scanner le QR code de l'ordinateur » et vise ce code."),
                (3, "Choisis les dossiers où Moni-vie, MeloDyx et NutriFood rangent leurs sauvegardes."),
            ] {
                ui.horizontal_top(|ui| {
                    egui::Frame::new().fill(p.accent_soft).corner_radius(12).inner_margin(egui::Margin::symmetric(8, 2)).show(ui, |ui| {
                        ui.label(RichText::new(n.to_string()).semibold().color(p.accent));
                    });
                    ui.add(egui::Label::new(t).wrap());
                });
                ui.add_space(8.0);
            }
            ui.label(RichText::new("Le téléphone et l'ordinateur doivent être sur le même Wi-Fi. Les envois sont chiffrés et ne quittent jamais la maison.").size(12.5).color(p.weak));
            ui.add_space(8.0);
            if ui.button("Copier le lien (téléphone sans caméra)").clicked() {
                ui.ctx().copy_text(uri.clone());
                *copied = true;
            }
        };
        card(ui, |ui| {
            if wide {
                ui.horizontal_top(|ui| {
                    egui::Frame::new().fill(egui::Color32::WHITE).stroke(egui::Stroke::new(1.0, p.border)).corner_radius(12).inner_margin(12).show(ui, |ui| {
                        ui.image((tex.id(), Vec2::splat(250.0)));
                    });
                    ui.add_space(20.0);
                    ui.vertical(|ui| steps(ui, &mut copied));
                });
            } else {
                ui.vertical_centered(|ui| {
                    egui::Frame::new().fill(egui::Color32::WHITE).corner_radius(12).inner_margin(12).show(ui, |ui| {
                        ui.image((tex.id(), Vec2::splat(230.0)));
                    });
                });
                ui.add_space(14.0);
                steps(ui, &mut copied);
            }
        });
        if copied {
            self.message = Some(("Lien copié : colle-le dans DomoTech sur le téléphone.".into(), false));
        }
        if let Some((m, _)) = &self.message
            && m.starts_with("Lien copié") {
                ui.add_space(6.0);
                ui.colored_label(p.good, m);
            }
        ui.add_space(12.0);
        card(ui, |ui| {
            card_title(ui, "Téléphone perdu ou changé ?", None);
            ui.label("Crée un nouveau code : l'ancien téléphone ne pourra plus rien envoyer.");
            ui.label(RichText::new(format!("Empreinte de sécurité de cet ordinateur : {}…", &self.identity.empreinte[..16])).size(12.5).color(p.weak));
            ui.add_space(4.0);
            if self.confirm_new_pairing {
                ui.horizontal(|ui| {
                    if ui.button(RichText::new("Oui, créer un nouveau code").color(p.bad)).clicked() {
                        self.new_pairing();
                        self.confirm_new_pairing = false;
                    }
                    if ui.button("Annuler").clicked() {
                        self.confirm_new_pairing = false;
                    }
                });
            } else if ui.button("Créer un nouveau code").clicked() {
                self.confirm_new_pairing = true;
            }
        });
    }

    /// Choisir un nouvel emplacement : tout l'Entrepôt y est déplacé (en arrière-plan), sans redémarrer.
    fn choose_folder(&mut self, ctx: &egui::Context) {
        let current = self.store.root();
        let start = current.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| current.clone());
        let Some(chosen) = rfd::FileDialog::new().set_title("Où ranger le dossier de DomoTech ?").set_directory(&start).pick_folder() else { return };
        self.move_store(crate::store::target_in(&chosen), ctx);
    }

    fn move_store(&mut self, target: PathBuf, ctx: &egui::Context) {
        let current = self.store.root();
        if target == current {
            return;
        }
        let slot = Arc::new(Mutex::new(None));
        self.moving = Some(slot.clone());
        let (store, ctx) = (self.store.clone(), ctx.clone());
        self.shared.log(format!("Déplacement du dossier de DomoTech vers {}…", target.display()));
        std::thread::spawn(move || {
            let r = store.move_to(&target).map(|_| target).map_err(|e| e.to_string());
            *slot.lock().unwrap() = Some(r);
            ctx.request_repaint();
        });
    }

    /// Fin d'un déplacement : on enregistre le nouvel emplacement et tout le reste le suit.
    fn finish_move(&mut self) {
        let Some(slot) = &self.moving else { return };
        let Some(result) = slot.lock().unwrap().take() else { return };
        self.moving = None;
        match result {
            Ok(new) => {
                self.shared.set_log_file(Some(new.join("journal.log")));
                if let Some(w) = self._keep.watcher.as_mut() {
                    use notify::Watcher;
                    let _ = w.watch(&self.store.inbox(), notify::RecursiveMode::NonRecursive);
                }
                crate::reminders::set_store(self.store.clone());
                self.identity.dossier = Some(new.clone());
                self.save_identity();
                self.loads.lock().unwrap().clear();
                self.shared.log(format!("Le dossier de DomoTech est maintenant dans {}", new.display()));
                self.message = Some((format!("Dossier de DomoTech déplacé dans {}", new.display()), false));
            }
            Err(e) => {
                self.shared.log(format!("Déplacement impossible : {e}"));
                self.message = Some((format!("Déplacement impossible : {e}"), true));
            }
        }
    }

    fn photos(&mut self, ui: &mut egui::Ui) {
        let p = pal(ui);
        look::title(ui, "Photos");
        look::subtitle(ui, "Les photos et vidéos du téléphone, chiffrées sur le téléphone avant l'envoi.");
        ui.add_space(18.0);
        let dir = self.store.photos_dir();
        if self.gallery.changed {
            self.gallery.changed = false;
            self.photo_summary = None;
        }
        if self.photo_summary.is_none_or(|(t, _, _)| t.elapsed().as_secs() >= 10) {
            let list = crate::photos::list(&dir);
            self.photo_summary = Some((std::time::Instant::now(), list.len(), list.iter().map(|s| s.taille).sum()));
        }
        let (_, count, bytes) = self.photo_summary.unwrap();
        if self.gallery.unlocked() {
            self.gallery.browse(ui, &dir, &self.shared);
            return;
        }
        let last = self.shared.state.lock().unwrap().last_photo;
        card(ui, |ui| {
            card_title(ui, "Sur cet ordinateur", None);
            if count == 0 {
                ui.label("Aucune photo pour l'instant.");
                ui.add_space(6.0);
                ui.label(RichText::new("Sur le téléphone : DomoTech › Réglages › Photos et vidéos. Choisis un mot de passe, puis active l'envoi : les photos arrivent ici par le Wi-Fi, chiffrées.").color(p.weak));
            } else {
                ui.label(RichText::new(format!("{count} photo{} et vidéo{} · {}", if count > 1 { "s" } else { "" }, if count > 1 { "s" } else { "" }, size_text(bytes))).size(18.0).semibold());
                if let Some(t) = last {
                    ui.label(RichText::new(format!("Dernière reçue {}", when(t))).color(p.weak));
                }
                ui.add_space(6.0);
                ui.label(RichText::new("Rangées par année et par mois. Chaque fichier est chiffré (AES-256) : sans le mot de passe choisi sur le téléphone, personne ne peut les voir, même avec cet ordinateur entre les mains.").color(p.weak));
            }
        });
        if count == 0 {
            return;
        }
        ui.add_space(14.0);
        card(ui, |ui| {
            card_title(ui, "Voir les photos", Some("Regarder, choisir, enregistrer ailleurs ou supprimer"));
            self.gallery.unlock_form(ui, &dir);
        });
    }

    fn journal(&mut self, ui: &mut egui::Ui) {
        let p = pal(ui);
        look::title(ui, "Journal");
        look::subtitle(ui, "Ce qui s'est passé récemment.");
        ui.add_space(18.0);
        let entries = self.shared.state.lock().unwrap().journal.clone();
        card(ui, |ui| {
            if entries.is_empty() {
                ui.label(RichText::new("Rien pour l'instant.").color(p.weak));
            }
            for (i, (t, msg)) in entries.iter().enumerate() {
                if i > 0 {
                    ui.add_space(2.0);
                    ui.separator();
                }
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(t.format("%d/%m %H:%M").to_string()).size(12.5).color(p.weak));
                    ui.label(msg);
                });
            }
        });
    }

    fn settings(&mut self, ui: &mut egui::Ui) {
        let p = pal(ui);
        look::title(ui, "Réglages");
        ui.add_space(18.0);
        self.update_banner(ui);
        if let Some((m, err)) = self.message.clone()
            && !m.starts_with("Lien copié") {
                ui.colored_label(if err { p.bad } else { p.good }, m);
                ui.add_space(8.0);
            }
        card(ui, |ui| {
            card_title(ui, "Mises à jour", None);
            ui.horizontal(|ui| {
                ui.label(format!("Version installée : {}", env!("CARGO_PKG_VERSION")));
                let state = self.update_check.lock().unwrap().clone();
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if state == UpdateCheck::Running {
                        ui.spinner();
                        ui.label("Recherche…");
                    } else if look::primary(ui, "Vérifier maintenant").clicked() {
                        let (u, st, ctx) = (self.update.clone(), self.update_check.clone(), ui.ctx().clone());
                        std::thread::spawn(move || run_update_check(&u, &st, &ctx));
                    }
                });
            });
            match self.update_check.lock().unwrap().clone() {
                UpdateCheck::UpToDate(t) => { ui.colored_label(p.good, format!("DomoTech est à jour (vérifié {}).", when(t))); }
                UpdateCheck::Found => { ui.colored_label(p.good, "Une nouvelle version est disponible : bouton « Installer la mise à jour » ci-dessus."); }
                _ => {}
            }
            let mut on = !self.identity.maj_manuelle;
            if look::toggle(ui, &mut on, "Chercher les mises à jour tout seul (au lancement, puis une fois par jour)").changed() {
                self.identity.maj_manuelle = !on;
                self.auto_update.store(on, Ordering::SeqCst);
                self.save_identity();
            }
            ui.label(RichText::new("Rien n'est installé sans ton accord : un bandeau propose la nouvelle version.").size(12.5).color(p.weak));
        });
        ui.add_space(12.0);
        card(ui, |ui| {
            card_title(ui, "Démarrage", None);
            let mut on = self.autostart;
            if look::toggle(ui, &mut on, "Lancer DomoTech à l'ouverture de session").changed() {
                match system::set_autostart(on) {
                    Ok(()) => self.autostart = on,
                    Err(e) => self.message = Some((format!("Démarrage non modifié : {e}"), true)),
                }
            }
            ui.label(RichText::new("Il démarre alors discrètement dans la barre de menus, prêt à recevoir.").size(12.5).color(p.weak));
        });
        ui.add_space(12.0);
        card(ui, |ui| {
            card_title(ui, "Quand l'ordinateur dort", None);
            ui.label("En veille, l'ordinateur ne reçoit rien, et le téléphone ne peut pas le réveiller par le Wi-Fi. Les sauvegardes partent dès qu'il est rallumé.");
            if system::wake_supported() {
                ui.add_space(4.0);
                let mut on = self.identity.reveil;
                if look::toggle(ui, &mut on, format!("Réveiller ce Mac chaque nuit à {} h pour recevoir les sauvegardes", system::WAKE_TIME[..2].trim_start_matches('0'))).changed() {
                    match system::set_wake(on) {
                        Ok(()) => {
                            self.identity.reveil = on;
                            self.save_identity();
                            *self.wake.write().unwrap() = on.then(|| system::WAKE_TIME.to_string());
                            self.message = Some((if on { "Réveil programmé chaque nuit à 3 h.".into() } else { "Réveil de la nuit annulé.".into() }, false));
                        }
                        Err(e) => self.message = Some((format!("Réveil non modifié : {e}"), true)),
                    }
                }
                ui.label(RichText::new(format!("Le Mac reste alors éveillé {} minutes et le téléphone en profite pour envoyer. Le mot de passe administrateur du Mac est demandé une fois.", system::WAKE_MINUTES)).size(12.5).color(p.weak));
                if self.identity.reveil && !system::wake_scheduled() {
                    ui.colored_label(p.warn, "Le réveil ne figure plus dans les réglages du Mac : décoche puis recoche pour le reprogrammer.");
                }
            } else {
                ui.label(RichText::new("Le réveil programmé n'est pas encore disponible sur ce système.").size(12.5).color(p.weak));
            }
        });
        ui.add_space(12.0);
        card(ui, |ui| {
            card_title(ui, "Dossier de DomoTech", None);
            ui.label(self.store.root().display().to_string());
            ui.horizontal(|ui| {
                if ui.button("Ouvrir").clicked() {
                    open_path(&self.store.root());
                }
                if self.moving.is_some() {
                    ui.spinner();
                    ui.label("Déplacement en cours…");
                } else if ui.button("Changer d'emplacement…").on_hover_text("Par exemple vers un autre disque. Tout ce qui est déjà gardé est déplacé.").clicked() {
                    self.choose_folder(ui.ctx());
                }
            });
            ui.label(RichText::new("Tout l'historique est gardé. Les sauvegardes Moni-vie et Moni-sport restent chiffrées ; celles de MeloDyx et NutriFood sont en clair : garde le chiffrement du disque activé (FileVault, BitLocker ou LUKS).").size(12.5).color(p.weak));
        });
        ui.add_space(12.0);
        for src in [Source::MoniVie, Source::MoniSport] {
            card(ui, |ui| {
                card_title(ui, src.label(), None);
                let has = keyring_entry(src).is_some_and(|e| e.get_password().is_ok());
                ui.label(if has { "Mot de passe de sauvegarde retenu dans le trousseau." } else { "Aucun mot de passe retenu." });
                if has && ui.push_id(src.id(), |ui| ui.button("Oublier le mot de passe")).inner.clicked() {
                    if let Some(e) = keyring_entry(src) {
                        let _ = e.inner.delete_credential();
                    }
                    self.loads.lock().unwrap().remove(&src);
                    self.message = Some((format!("Mot de passe {} oublié.", src.label()), false));
                }
            });
            ui.add_space(12.0);
        }
        card(ui, |ui| {
            card_title(ui, "À propos", None);
            ui.label(format!("DomoTech {} · {} · port {}", env!("CARGO_PKG_VERSION"), self.identity.nom, self.port));
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if ui.button("Page du projet").clicked() {
                    system::open_url(&format!("https://github.com/{}", system::REPO));
                }
                if ui.button(RichText::new("Quitter DomoTech").color(p.bad)).on_hover_text("Le téléphone ne pourra plus envoyer tant que DomoTech n'est pas relancé.").clicked() {
                    self.quitting = true;
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                }
            });
        });
    }
}

const KINDS_KEY: &str = "dessins-graphiques";
const PARTIAL_KEY: &str = "journees-incompletes";

impl eframe::App for EntrepotApp {
    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        let all: HashMap<String, &str> = self.views.iter().flat_map(|(s, v)| v.kinds.iter().map(move |(t, k)| (format!("{}|{t}", s.id()), k.id()))).collect();
        if let Ok(t) = serde_json::to_string(&all) {
            storage.set_string(KINDS_KEY, t);
        }
        storage.set_string(PARTIAL_KEY, if self.keep_partial { "oui" } else { "non" }.into());
    }

    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        apply_dock();
        self.finish_move();
        // Rappel cliqué : le calendrier, ce jour-là
        if let Some(day) = crate::reminders::take_open() {
            self.page = Page::Calendar;
            self.calendar.go_to(day);
        }
        match MENU_REQUEST.swap(0, Ordering::SeqCst) {
            REQ_OPEN => show_window(ctx),
            REQ_PAIR => {
                self.page = Page::Pair;
                show_window(ctx);
            }
            REQ_QUIT => {
                self.quitting = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            _ => {}
        }
        // ⌘W / Ctrl+W ferme la fenêtre comme la croix rouge (sans quitter) ; sans barre de menus (Linux), elle est réduite
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::W)) {
            ctx.send_viewport_cmd(if self.tray.is_some() { egui::ViewportCommand::Close } else { egui::ViewportCommand::Minimized(true) });
        }
        // Fermer la fenêtre la cache seulement : l'Entrepôt continue de recevoir (barre de menus)
        if self.tray.is_some() && !self.quitting && ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
            want_dock(false);
            // Fenêtre fermée : les photos se reverrouillent (mot de passe et images oubliés)
            self.gallery.lock();
        }
        let (_, status, detail) = self.status(false);
        let status = detail.map(|d| format!("{status} · {d}")).unwrap_or(status);
        if let Some(t) = self.tray.as_mut() {
            t.set_status(status);
        }
        // Les dates relatives (« il y a 5 min ») restent à jour
        ctx.request_repaint_after(std::time::Duration::from_secs(30));
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        look::dev_capture(ui.ctx());
        let p = pal(ui);
        // Fenêtre étroite : menu plus étroit, pour laisser la place au contenu
        let menu = if ui.available_width() < 900.0 { 170.0 } else { 220.0 };
        egui::Panel::left("menu")
            .exact_size(menu)
            .resizable(false)
            .frame(egui::Frame::new().fill(p.sidebar).inner_margin(egui::Margin { left: 10, right: 10, top: 0, bottom: 4 }))
            .show(ui, |ui| {
                // Fin trait entre le menu et le contenu
                let r = ui.max_rect();
                ui.painter().vline(r.right() + 10.0, ui.clip_rect().y_range(), egui::Stroke::new(1.0, p.border));
                // Fenêtre basse : le menu défile, « Réglages » reste accessible
                egui::ScrollArea::vertical().id_salt("menu-defile").auto_shrink(false).show(ui, |ui| self.sidebar(ui));
            });
        // Mac : bande du haut (sous les feux tricolores) pour déplacer la fenêtre, double-clic pour l'agrandir
        #[cfg(target_os = "macos")]
        {
            let screen = ui.ctx().content_rect();
            let strip = egui::Rect::from_min_size(screen.min, Vec2::new(screen.width(), 28.0));
            let r = ui.interact(strip, egui::Id::unique("barre-titre"), egui::Sense::click_and_drag());
            if r.drag_started() {
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
            }
            if r.double_clicked() {
                let max = ui.ctx().input(|i| i.viewport().maximized.unwrap_or(false));
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Maximized(!max));
            }
        }
        egui::CentralPanel::no_frame().frame(egui::Frame::new().fill(p.bg)).show(ui, |ui| {
            let mut area = egui::ScrollArea::vertical().auto_shrink(false);
            // Version de développement : défilement imposé (captures d'écran)
            if cfg!(debug_assertions)
                && let Some(y) = std::env::var("ENTREPOT_DEFILER").ok().and_then(|v| v.parse::<f32>().ok()) {
                    area = area.vertical_scroll_offset(y);
                }
            area.show(ui, |ui| {
                // Contenu centré, au plus 1 240 px de large (marges d'au moins 28 px de chaque côté).
                // Les marges d'egui sont limitées à 127 px : on centre avec un espace plutôt qu'une marge.
                let avail = ui.available_width();
                let width = (avail - 56.0).clamp(200.0, 1240.0);
                let left = ((avail - width) / 2.0).max(0.0);
                ui.add_space(28.0);
                ui.horizontal_top(|ui| {
                    ui.add_space(left);
                    ui.allocate_ui_with_layout(Vec2::new(width, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                        ui.set_width(width);
                        match self.page {
                            Page::Home => self.home(ui),
                            Page::Stats(s) => self.stats_page(ui, s),
                            Page::Photos => self.photos(ui),
                            Page::Calendar => self.calendar.show(ui, &self.store, &self.shared),
                            Page::Pair => self.pair(ui),
                            Page::Journal => self.journal(ui),
                            Page::Settings => self.settings(ui),
                        }
                    });
                });
                ui.add_space(32.0);
            });
        });
    }
}

/// Mac : fenêtre ouverte = appli normale (Dock et menus en haut de l'écran) ; fenêtre fermée = seulement
/// l'icône de la barre des menus. Sans cela, viser la barre des menus faisait passer l'appli de derrière devant.
/// Demandé de n'importe où, appliqué dans `update` (fil principal) : 1 = ouvrir, 2 = cacher.
static DOCK_REQUEST: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

fn want_dock(visible: bool) {
    DOCK_REQUEST.store(if visible { 1 } else { 2 }, Ordering::SeqCst);
}

#[cfg(target_os = "macos")]
fn apply_dock() {
    use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy};
    let req = DOCK_REQUEST.swap(0, Ordering::SeqCst);
    if req == 0 { return; }
    let Some(mtm) = objc2::MainThreadMarker::new() else { DOCK_REQUEST.store(req, Ordering::SeqCst); return };
    let app = NSApplication::sharedApplication(mtm);
    if req == 1 {
        app.setActivationPolicy(NSApplicationActivationPolicy::Regular);
        // Captures d'essai : la fenêtre ne passe pas devant les autres
        if cfg!(debug_assertions) && std::env::var_os("ENTREPOT_CAPTURE").is_some() { return; }
        #[allow(deprecated)]
        app.activateIgnoringOtherApps(true);
    } else {
        app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    }
}

#[cfg(not(target_os = "macos"))]
fn apply_dock() {
    DOCK_REQUEST.store(0, Ordering::SeqCst);
}

#[derive(Clone, PartialEq)]
enum UpdateCheck {
    Idle,
    Running,
    /// Rien de plus récent, à cette heure-là
    UpToDate(chrono::DateTime<Local>),
    Found,
}

fn run_update_check(u: &Arc<Mutex<Option<system::Update>>>, st: &Arc<Mutex<UpdateCheck>>, ctx: &egui::Context) {
    *st.lock().unwrap() = UpdateCheck::Running;
    ctx.request_repaint();
    let found = system::check_update();
    *st.lock().unwrap() = if found.is_some() { UpdateCheck::Found } else { UpdateCheck::UpToDate(Local::now()) };
    if found.is_some() {
        *u.lock().unwrap() = found;
    }
    ctx.request_repaint();
}

/// Demandée par une seconde instance : même chemin que « Ouvrir DomoTech » dans la barre de menus.
pub fn request_open(ctx: &egui::Context) {
    MENU_REQUEST.store(REQ_OPEN, Ordering::SeqCst);
    want_dock(true);
    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
    ctx.request_repaint();
}

fn show_window(ctx: &egui::Context) {
    want_dock(true);
    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
    ctx.request_repaint();
}

/// « à l'instant », « il y a 5 min », « aujourd'hui à 08:30 », « hier à 23:10 », « le 01/12 à 09:00 ».
pub fn when(t: chrono::DateTime<Local>) -> String {
    let now = Local::now();
    let secs = (now - t).num_seconds();
    if secs < 60 {
        "à l'instant".into()
    } else if secs < 3600 {
        format!("il y a {} min", secs / 60)
    } else if t.date_naive() == now.date_naive() {
        format!("aujourd'hui à {}", t.format("%H:%M"))
    } else if t.date_naive() == now.date_naive() - chrono::Days::new(1) {
        format!("hier à {}", t.format("%H:%M"))
    } else {
        format!("le {} à {}", t.format("%d/%m"), t.format("%H:%M"))
    }
}

/// « 820 Mo », « 12,4 Go ».
pub fn size_text(b: u64) -> String {
    let (v, u) = if b >= 1 << 30 { (b as f64 / (1u64 << 30) as f64, "Go") } else if b >= 1 << 20 { (b as f64 / (1u64 << 20) as f64, "Mo") } else { (b as f64 / 1024.0, "ko") };
    if v >= 100.0 || u == "ko" { format!("{} {u}", v.round()) } else { format!("{} {u}", format!("{v:.1}").replace('.', ",")) }
}

pub fn open_path(p: &std::path::Path) {
    let _ = std::fs::create_dir_all(p);
    #[cfg(target_os = "macos")]
    let cmd = "open";
    #[cfg(target_os = "windows")]
    let cmd = "explorer";
    #[cfg(all(unix, not(target_os = "macos")))]
    let cmd = "xdg-open";
    let _ = std::process::Command::new(cmd).arg(p).spawn();
}

/// Icône de la barre de menus : un entrepôt (en noir, « modèle » sur Mac).
#[cfg(any(target_os = "macos", target_os = "windows"))]
fn tray_image() -> tray_icon::Icon {
    let n = 36usize;
    let mut px = vec![0u8; n * n * 4];
    let s = n as f32 / 32.0;
    let mut line = |x0: f32, y0: f32, x1: f32, y1: f32| {
        let steps = ((x1 - x0).abs().max((y1 - y0).abs()) * 4.0) as i32 + 1;
        for k in 0..=steps {
            let t = k as f32 / steps as f32;
            let (x, y) = ((x0 + (x1 - x0) * t) * s, (y0 + (y1 - y0) * t) * s);
            for dx in [-1.0f32, 0.0, 1.0] {
                for dy in [-1.0f32, 0.0, 1.0] {
                    let (px_, py_) = ((x + dx * 0.9).round() as i64, (y + dy * 0.9).round() as i64);
                    if px_ >= 0 && py_ >= 0 && (px_ as usize) < n && (py_ as usize) < n {
                        let i = (py_ as usize * n + px_ as usize) * 4;
                        px[i..i + 4].copy_from_slice(&[0, 0, 0, 255]);
                    }
                }
            }
        }
    };
    line(3.0, 13.0, 16.0, 6.0); // toit
    line(16.0, 6.0, 29.0, 13.0);
    line(6.0, 12.0, 6.0, 27.0); // murs
    line(6.0, 27.0, 26.0, 27.0);
    line(26.0, 27.0, 26.0, 12.0);
    line(11.0, 27.0, 11.0, 18.0); // porte à rideau
    line(11.0, 18.0, 21.0, 18.0);
    line(21.0, 18.0, 21.0, 27.0);
    line(11.0, 22.5, 21.0, 22.5);
    tray_icon::Icon::from_rgba(px, n as u32, n as u32).expect("icône")
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
fn make_tray(ctx: &egui::Context) -> Option<Tray> {
    use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
    let status = MenuItem::new("Prêt à recevoir", false, None);
    let open = MenuItem::new("Ouvrir DomoTech", true, None);
    let pair = MenuItem::new("Jumeler un téléphone…", true, None);
    let quit = MenuItem::new("Quitter", true, None);
    let menu = Menu::new();
    let _ = menu.append_items(&[&status, &PredefinedMenuItem::separator(), &open, &pair, &PredefinedMenuItem::separator(), &quit]);
    let (open_id, pair_id, quit_id) = (open.id().clone(), pair.id().clone(), quit.id().clone());
    let ctx = ctx.clone();
    MenuEvent::set_event_handler(Some(Arc::new(move |e: MenuEvent| {
        let req = if e.id() == &open_id {
            REQ_OPEN
        } else if e.id() == &pair_id {
            REQ_PAIR
        } else if e.id() == &quit_id {
            REQ_QUIT
        } else {
            0
        };
        MENU_REQUEST.store(req, Ordering::SeqCst);
        if req == REQ_OPEN || req == REQ_PAIR {
            want_dock(true);
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        }
        ctx.request_repaint();
    })));
    #[cfg(target_os = "macos")]
    let builder = tray_icon::TrayIconBuilder::new().with_icon_templated(tray_image());
    #[cfg(not(target_os = "macos"))]
    let builder = tray_icon::TrayIconBuilder::new().with_icon(tray_image());
    let icon = builder.with_menu(Box::new(menu)).with_tooltip("DomoTech").build().ok()?;
    Some(Tray { _icon: icon, status, last_status: String::new() })
}

/// Sous Linux, l'icône de zone de notification demande GTK : pas d'icône (la fenêtre reste ouverte).
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn make_tray(_ctx: &egui::Context) -> Option<Tray> {
    None
}

/// Le chemin par défaut du dossier de l'Entrepôt.
pub fn default_root() -> PathBuf {
    directories::UserDirs::new().map(|d| d.home_dir().to_path_buf()).unwrap_or_else(|| PathBuf::from(".")).join("Entrepôt MacDroid")
}

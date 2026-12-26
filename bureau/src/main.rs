//! Entrepôt MacDroid : reçoit par le Wi-Fi les sauvegardes du téléphone et les garde.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use entrepot::app::{default_root, EntrepotApp, Keep};
use entrepot::pairing::Identity;
use entrepot::services;
use entrepot::state::Shared;
use entrepot::store::Store;
use std::sync::Arc;

fn main() -> eframe::Result {
    // Second exemplaire : seulement la petite fenêtre d'un rappel (ouverte par l'appli elle-même)
    if std::env::args().nth(1).as_deref() == Some(entrepot::reminders::WINDOW_ARG) {
        return entrepot::reminders::window();
    }
    // Après une mise à jour : ancienne version effacée (Windows), lancement automatique pointé vers la nouvelle
    entrepot::system::clean_after_update();
    if entrepot::system::autostart_enabled() {
        let _ = entrepot::system::set_autostart(true);
    }
    let dirs = directories::ProjectDirs::from("app", "entrepot", "Entrepot MacDroid");
    let config = dirs.as_ref().map(|d| d.config_dir().join("entrepot.json")).unwrap_or_else(|| default_root().join(".entrepot.json"));
    let config_dir = config.parent().unwrap_or(std::path::Path::new(".")).to_path_buf();
    // Lancé à l'ouverture de session : directement dans la barre de menus, sans fenêtre
    let hidden = std::env::args().any(|a| a == "--cache");
    let Some(mut instance) = entrepot::instance::acquire(&config_dir, std::time::Duration::from_secs(3)) else {
        if !hidden {
            entrepot::instance::show_other(&config_dir);
        }
        return Ok(());
    };
    std::thread::spawn(entrepot::system::clean_update_leftovers);
    // Rendez-vous changés sur l'ordinateur, en attente du téléphone : à côté de la configuration
    entrepot::calendar::init(config.parent().unwrap_or(std::path::Path::new(".")));
    entrepot::calsettings::init(config.parent().unwrap_or(std::path::Path::new(".")));
    let mut identity = Identity::load_or_create(&config, &services::friendly_name(), &format!("{}.local", services::host_name())).expect("identité");
    // Le nom suit celui de l'ordinateur (s'il a été renommé)
    let nom = services::friendly_name();
    if identity.nom != nom {
        identity.nom = nom;
        let _ = identity.save(&config);
    }
    let root = identity.dossier.clone().unwrap_or_else(default_root);
    let store = Store::new(&root);
    let _ = store.ensure();
    let shared = Arc::new(Shared::new(Some(root.join("journal.log"))));
    // Rangement par appli / année / mois / semaine, dès le démarrage
    // Puis toutes les 10 minutes : un fichier déposé au mauvais endroit est remis à sa place
    {
        let (store, shared) = (store.clone(), shared.clone());
        std::thread::spawn(move || loop {
            let moved = store.reorganize();
            if moved > 0 {
                shared.log(if moved > 1 { format!("{moved} sauvegardes remises à leur place (appli / année / mois / semaine)") } else { "1 sauvegarde remise à sa place (appli / année / mois / semaine)".to_string() });
            }
            std::thread::sleep(std::time::Duration::from_secs(600));
        });
    }

    let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().worker_threads(2).build().expect("tokio");
    let ctx = services::context(&identity, store.clone(), shared.clone());
    let token = ctx.token.clone();
    let wake = ctx.wake.clone();
    let running = services::start(&runtime, &identity, ctx, shared.clone());
    if running.port != identity.port {
        shared.log(format!("Port {} déjà pris : DomoTech écoute sur le port {}", identity.port, running.port));
        identity.port = running.port;
        let _ = identity.save(&config);
    }
    let watcher = services::watch_inbox(store.clone(), shared.clone());
    services::keep_awake_after_wake(wake.clone(), shared.clone());
    shared.log("DomoTech démarré, prêt à recevoir");

    let options = eframe::NativeOptions {
        viewport: {
            let v = eframe::egui::ViewportBuilder::default().with_title("DomoTech").with_inner_size([1080.0, 760.0]).with_min_inner_size([640.0, 480.0])
                .with_icon(eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon-256.png")).unwrap_or_default());
            // Mac : barre de titre transparente, le menu monte sous les feux tricolores (comme les applis d'Apple)
            #[cfg(target_os = "macos")]
            let v = v.with_fullsize_content_view(true).with_titlebar_shown(false).with_title_shown(false);
            v
        },
        ..Default::default()
    };
    let keep = Keep { runtime, running, watcher };
    eframe::run_native(
        "DomoTech",
        options,
        Box::new(move |cc| {
            let ctx = cc.egui_ctx.clone();
            instance.on_show(move || entrepot::app::request_open(&ctx));
            // Le verrou reste pris jusqu'à la fin du programme
            std::mem::forget(instance);
            Ok(Box::new(EntrepotApp::new(cc, store, shared, identity, config, token, wake, keep, hidden)))
        }),
    )
}

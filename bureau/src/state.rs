//! État partagé entre le serveur, le dossier surveillé et la fenêtre.

use crate::store::Source;
use chrono::{DateTime, Local};
use std::collections::{BTreeMap, VecDeque};
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;

#[derive(Default)]
pub struct State {
    /// Fichier en cours de réception (« Moni-vie : Moni-vie-2026-12-03_08h30.monivie »).
    pub receiving: Option<String>,
    /// Dernière réception par appli : quand, et quel fichier.
    pub last: BTreeMap<Source, (DateTime<Local>, String)>,
    /// Derniers événements, du plus récent au plus ancien.
    pub journal: VecDeque<(DateTime<Local>, String)>,
    /// Dernière fois que le téléphone a contacté l'ordinateur.
    pub phone_seen: Option<DateTime<Local>>,
    /// Problème empêchant de recevoir (port pris, Bonjour en panne…).
    pub problem: Option<String>,
    /// Adresse locale annoncée.
    pub address: Option<String>,
}

pub struct Shared {
    pub state: Mutex<State>,
    log_file: Mutex<Option<PathBuf>>,
    repaint: Mutex<Option<Box<dyn Fn() + Send>>>,
}

impl Shared {
    pub fn new(log_file: Option<PathBuf>) -> Shared {
        Shared { state: Mutex::new(State::default()), log_file: Mutex::new(log_file), repaint: Mutex::new(None) }
    }

    /// Le journal suit le dossier de l'Entrepôt quand il est déplacé.
    pub fn set_log_file(&self, p: Option<PathBuf>) {
        *self.log_file.lock().unwrap() = p;
    }

    /// Fonction appelée à chaque changement (rafraîchir la fenêtre).
    pub fn on_change(&self, f: impl Fn() + Send + 'static) {
        *self.repaint.lock().unwrap() = Some(Box::new(f));
    }

    pub fn changed(&self) {
        if let Some(f) = self.repaint.lock().unwrap().as_ref() {
            f();
        }
    }

    pub fn update(&self, f: impl FnOnce(&mut State)) {
        f(&mut self.state.lock().unwrap());
        self.changed();
    }

    /// Ajoute un événement au journal (fenêtre et `journal.log`).
    pub fn log(&self, msg: impl Into<String>) {
        let msg = msg.into();
        let now = Local::now();
        let file = self.log_file.lock().unwrap().clone();
        if let Some(p) = &file
            && let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(p) {
                let _ = writeln!(f, "{} {}", now.format("%Y-%m-%d %H:%M:%S"), msg);
            }
        self.update(|s| {
            s.journal.push_front((now, msg));
            s.journal.truncate(200);
        });
    }

    pub fn received(&self, src: Source, name: &str) {
        self.update(|s| {
            s.last.insert(src, (Local::now(), name.to_string()));
        });
    }
}

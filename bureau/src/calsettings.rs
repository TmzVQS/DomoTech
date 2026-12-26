//! Réglages du calendrier propres à cet ordinateur (`calendrier-reglages.json`, dossier de configuration).
//! Ce qui n'est pas réglé ici suit Calendrimoi (départ habituel, façon de se déplacer, alertes de départ).

use crate::calendar::Snapshot;
use crate::travel::Mode;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Départ habituel de cet ordinateur (None : celui de Calendrimoi).
    pub home: Option<String>,
    pub mode: Option<String>,
    /// Rappels des rendez-vous sur cet ordinateur.
    pub reminders: bool,
    /// « Il est l'heure de partir » (None : comme sur le téléphone).
    pub leave: Option<bool>,
    /// Et 15 min avant.
    pub early: Option<bool>,
    /// Calendriers montrés ou cachés ici (id → montré).
    pub shown: BTreeMap<i64, bool>,
    /// Vue ouverte la dernière fois.
    pub view: String,
    /// Jusqu'où les rappels ont été envoyés (ms).
    pub reminded: i64,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { home: None, mode: None, reminders: true, leave: None, early: None, shown: BTreeMap::new(), view: String::new(), reminded: 0 }
    }
}

impl Settings {
    pub fn home<'a>(&'a self, snap: &'a Snapshot) -> &'a str {
        self.home.as_deref().unwrap_or(&snap.home).trim()
    }
    /// Façon de se déplacer pour un rendez-vous (`event` : la sienne, vide = celle d'habitude).
    pub fn mode(&self, snap: &Snapshot, event: &str) -> Mode {
        Mode::of(if !event.is_empty() { event } else { self.mode.as_deref().unwrap_or(&snap.travel_mode) })
    }
    pub fn leave(&self, snap: &Snapshot) -> bool {
        self.leave.unwrap_or(snap.leave_alert)
    }
    pub fn early(&self, snap: &Snapshot) -> bool {
        self.early.unwrap_or(snap.leave_early)
    }
    /// Applique les calendriers montrés ou cachés ici.
    pub fn apply(&self, snap: &mut Snapshot) {
        for c in &mut snap.calendars {
            c.visible = self.shown.get(&c.id).copied().unwrap_or(c.visible);
        }
    }
}

static FILE: OnceLock<PathBuf> = OnceLock::new();
static SETTINGS: Mutex<Option<Settings>> = Mutex::new(None);

pub fn init(config_dir: &Path) {
    let _ = FILE.set(config_dir.join("calendrier-reglages.json"));
}

fn load() -> Settings {
    FILE.get().and_then(|f| std::fs::read(f).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

pub fn get() -> Settings {
    SETTINGS.lock().unwrap().get_or_insert_with(load).clone()
}

/// Change les réglages (enregistrés aussitôt).
pub fn update(f: impl FnOnce(&mut Settings)) {
    let mut g = SETTINGS.lock().unwrap();
    let s = g.get_or_insert_with(load);
    let before = s.clone();
    f(s);
    if *s != before
        && let Some(file) = FILE.get() {
            let tmp = file.with_extension("json.part");
            if std::fs::write(&tmp, serde_json::to_vec_pretty(s).unwrap()).is_ok() {
                let _ = std::fs::rename(&tmp, file);
            }
        }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suit_le_telephone_sauf_choix_ici() {
        let snap = Snapshot { home: "Hyères".into(), travel_mode: "bike".into(), leave_alert: true, ..Default::default() };
        let mut s = Settings::default();
        assert_eq!((s.home(&snap), s.mode(&snap, ""), s.mode(&snap, "foot"), s.leave(&snap)), ("Hyères", Mode::Bike, Mode::Foot, true));
        s.home = Some("Toulon".into());
        s.leave = Some(false);
        assert_eq!((s.home(&snap), s.leave(&snap)), ("Toulon", false));
        // Un fichier d'une version future ou incomplet reste lisible
        assert_eq!(serde_json::from_str::<Settings>("{\"reminders\":false,\"inconnu\":1}").unwrap(), Settings { reminders: false, ..Default::default() });
    }
}

//! Une seule instance à la fois. Lancée deux fois (session rouverte par macOS + lancement automatique, double-clic
//! sous Windows alors qu'elle tourne cachée), l'appli ouvrait deux serveurs sur deux ports pour le même dossier :
//! la seconde montre maintenant la fenêtre de la première, puis s'arrête.

use std::fs::{File, TryLockError};
use std::net::{Ipv4Addr, UdpSocket};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const SHOW: &[u8] = b"montrer";

/// Gardée tant que l'appli tourne : le verrou tombe tout seul si elle s'arrête, même brutalement.
pub struct Instance {
    _lock: Option<File>,
    socket: Option<UdpSocket>,
}

fn port_file(dir: &Path) -> PathBuf {
    dir.join("instance.port")
}

/// `None` : une autre instance tourne déjà. Attend un peu, car après une mise à jour l'ancienne finit de se fermer.
pub fn acquire(dir: &Path, patience: Duration) -> Option<Instance> {
    let _ = std::fs::create_dir_all(dir);
    let Ok(file) = File::options().create(true).truncate(false).write(true).open(dir.join("instance.verrou")) else {
        return Some(Instance { _lock: None, socket: None });
    };
    let start = Instant::now();
    loop {
        match file.try_lock() {
            Ok(()) => break,
            Err(TryLockError::WouldBlock) if start.elapsed() < patience => std::thread::sleep(Duration::from_millis(200)),
            Err(TryLockError::WouldBlock) => return None,
            // Verrou impossible sur ce disque : mieux vaut démarrer que rester fermée
            Err(TryLockError::Error(_)) => return Some(Instance { _lock: None, socket: None }),
        }
    }
    let socket = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).ok();
    if let Some(port) = socket.as_ref().and_then(|s| s.local_addr().ok()) {
        let _ = std::fs::write(port_file(dir), port.port().to_string());
    }
    Some(Instance { _lock: Some(file), socket })
}

/// Demande à l'instance déjà ouverte de montrer sa fenêtre.
pub fn show_other(dir: &Path) {
    let Some(port) = std::fs::read_to_string(port_file(dir)).ok().and_then(|t| t.trim().parse::<u16>().ok()) else { return };
    if let Ok(s) = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)) {
        let _ = s.send_to(SHOW, (Ipv4Addr::LOCALHOST, port));
    }
}

impl Instance {
    /// Appelle `show` à chaque demande. Le fil dort entre deux : aucun coût.
    pub fn on_show(&mut self, show: impl Fn() + Send + 'static) {
        let Some(socket) = self.socket.take() else { return };
        std::thread::spawn(move || {
            let mut buf = [0u8; 16];
            loop {
                match socket.recv_from(&mut buf) {
                    Ok((n, _)) if &buf[..n] == SHOW => show(),
                    Ok(_) => {}
                    Err(_) => std::thread::sleep(Duration::from_secs(1)),
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn une_seule_instance_et_la_seconde_montre_la_premiere() {
        let dir = tempfile::tempdir().unwrap();
        let mut first = acquire(dir.path(), Duration::ZERO).expect("première instance");
        assert!(acquire(dir.path(), Duration::ZERO).is_none());
        let (tx, rx) = std::sync::mpsc::channel();
        first.on_show(move || { let _ = tx.send(()); });
        show_other(dir.path());
        rx.recv_timeout(Duration::from_secs(5)).expect("fenêtre demandée");
        drop(first);
        assert!(acquire(dir.path(), Duration::ZERO).is_some(), "verrou rendu à la fermeture");
    }

    #[test]
    fn attend_l_ancienne_version_qui_se_ferme() {
        let dir = tempfile::tempdir().unwrap();
        let old = acquire(dir.path(), Duration::ZERO).unwrap();
        std::thread::spawn(move || { std::thread::sleep(Duration::from_millis(500)); drop(old); });
        assert!(acquire(dir.path(), Duration::from_secs(5)).is_some());
    }
}

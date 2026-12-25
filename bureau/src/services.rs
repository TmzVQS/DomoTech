//! Ce qui tourne en arrière-plan : serveur HTTPS, annonce Bonjour, dossier « À ranger ».

use crate::pairing::{Identity, DEFAULT_PORT};
use crate::server::{router, Ctx};
use crate::state::Shared;
use crate::store::Store;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc;
use std::sync::{Arc, RwLock};
use std::time::{Duration, SystemTime};

/// Nom de machine utilisable sur le réseau local (« MacBook-de-Camille »).
pub fn host_name() -> String {
    let h = gethostname::gethostname().to_string_lossy().into_owned();
    let h = h.trim_end_matches(".local").trim_end_matches(".lan").to_string();
    let clean: String = h.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '-' }).collect();
    if clean.is_empty() { "entrepot".into() } else { clean }
}

/// Nom affiché sur le téléphone : le nom que l'utilisateur a donné à son ordinateur.
pub fn friendly_name() -> String {
    #[cfg(target_os = "macos")]
    if let Ok(out) = std::process::Command::new("scutil").args(["--get", "ComputerName"]).output() {
        let n = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if !n.is_empty() {
            return n;
        }
    }
    #[cfg(target_os = "windows")]
    if let Ok(n) = std::env::var("COMPUTERNAME")
        && !n.is_empty() {
            return n;
        }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        // Linux : le « joli nom » choisi pour la machine (/etc/machine-info), s'il y en a un
        if let Ok(t) = std::fs::read_to_string("/etc/machine-info")
            && let Some(n) = t.lines().find_map(|l| l.strip_prefix("PRETTY_HOSTNAME=")).map(|n| n.trim().trim_matches('"').to_string())
            && !n.is_empty()
        {
            return n;
        }
        // Nom réseau donné par la box (« 2a01cb0012345678… ») : « PC Bazzite » se lit mieux
        let h = gethostname::gethostname().to_string_lossy().into_owned();
        let first = h.split('.').next().unwrap_or("").to_string();
        if looks_generated(&first) {
            let os = std::fs::read_to_string("/etc/os-release").ok().and_then(|t| {
                t.lines().find_map(|l| l.strip_prefix("NAME=")).map(|n| n.trim().trim_matches('"').to_string())
            });
            return format!("PC {}", os.filter(|o| !o.is_empty()).unwrap_or_else(|| "Linux".into()));
        }
    }
    host_name().replace('-', " ")
}

/// Nom de machine fabriqué par une box ou un fournisseur (adresse, suite de chiffres) plutôt que choisi.
pub fn looks_generated(name: &str) -> bool {
    let digits = name.chars().filter(|c| c.is_ascii_digit()).count();
    let hex = name.chars().all(|c| c.is_ascii_hexdigit() || c == '-');
    name.is_empty() || name.len() > 24 || (hex && name.len() >= 8) || digits * 2 > name.len()
}

pub fn local_ip() -> Option<String> {
    local_ip_address::local_ip().ok().map(|ip| ip.to_string())
}

pub fn mac_addr() -> Option<String> {
    mac_address::get_mac_address().ok().flatten().map(|m| m.to_string().to_lowercase())
}

/// Ouvre le port d'écoute : celui enregistré, sinon le suivant libre.
pub fn bind(port: u16) -> std::io::Result<std::net::TcpListener> {
    let mut last = None;
    // Ancienne copie de DomoTech en train de se fermer (mise à jour) : attendre un peu plutôt que changer de port
    for _ in 0..10 {
        match std::net::TcpListener::bind(("0.0.0.0", port)) {
            Ok(l) => return Ok(l),
            Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => std::thread::sleep(std::time::Duration::from_millis(250)),
            Err(_) => break,
        }
    }
    for p in std::iter::once(port).chain(DEFAULT_PORT..DEFAULT_PORT + 20) {
        match std::net::TcpListener::bind(("0.0.0.0", p)) {
            Ok(l) => return Ok(l),
            Err(e) => last = Some(e),
        }
    }
    Err(last.unwrap())
}

pub struct Running {
    pub mdns: Option<mdns_sd::ServiceDaemon>,
    pub port: u16,
}

/// Lance le serveur et l'annonce Bonjour dans le runtime tokio donné.
pub fn start(rt: &tokio::runtime::Runtime, id: &Identity, ctx: Ctx, shared: Arc<Shared>) -> Running {
    let listener = match bind(id.port) {
        Ok(l) => l,
        Err(e) => {
            shared.update(|s| s.problem = Some(format!("Impossible d'ouvrir le port réseau : {e}")));
            return Running { mdns: None, port: id.port };
        }
    };
    let port = listener.local_addr().map(|a| a.port()).unwrap_or(id.port);
    let (cert, key) = (id.cert_pem.clone().into_bytes(), id.key_pem.clone().into_bytes());
    let app = router(ctx);
    let sh = shared.clone();
    rt.spawn(async move {
        let config = match axum_server::tls_rustls::RustlsConfig::from_pem(cert, key).await {
            Ok(c) => c,
            Err(e) => {
                sh.update(|s| s.problem = Some(format!("Certificat illisible : {e}")));
                return;
            }
        };
        match axum_server::tls_rustls::from_tcp_rustls(listener, config) {
            Ok(server) => {
                if let Err(e) = server.serve(app.into_make_service()).await {
                    sh.update(|s| s.problem = Some(format!("Le serveur s'est arrêté : {e}")));
                }
            }
            Err(e) => sh.update(|s| s.problem = Some(format!("Serveur impossible à démarrer : {e}"))),
        }
    });
    let ip = local_ip();
    shared.update(|s| s.address = Some(format!("{}:{port}", ip.clone().unwrap_or_else(|| host_name() + ".local"))));
    let mdns = announce(id, port, ip.as_deref()).map_err(|e| shared.log(format!("Annonce Bonjour impossible ({e}) : le téléphone utilisera l'adresse IP"))).ok();
    Running { mdns, port }
}

/// Annonce `_entrepot._tcp` sur le réseau local, pour que le téléphone retrouve l'ordinateur même si son IP change.
fn announce(id: &Identity, port: u16, ip: Option<&str>) -> anyhow::Result<mdns_sd::ServiceDaemon> {
    let daemon = mdns_sd::ServiceDaemon::new()?;
    // Le serveur n'écoute qu'en IPv4 : ne pas annoncer d'IPv6 (« fe80::1 » faisait planter le téléphone) ni la boucle locale
    daemon.disable_interface(vec![mdns_sd::IfKind::IPv6, mdns_sd::IfKind::LoopbackV4])?;
    let host = format!("{}.local.", host_name());
    let mut txt = HashMap::new();
    txt.insert("v".to_string(), env!("CARGO_PKG_VERSION").to_string());
    txt.insert("fp".to_string(), id.empreinte.clone());
    txt.insert("n".to_string(), id.nom.clone());
    let info = mdns_sd::ServiceInfo::new("_entrepot._tcp.local.", &id.nom, &host, ip.unwrap_or(""), port, txt)?.enable_addr_auto();
    daemon.register(info)?;
    Ok(daemon)
}

/// Surveille « À ranger » : chaque sauvegarde déposée à la main est reconnue et rangée.
pub fn watch_inbox(store: Store, shared: Arc<Shared>) -> Option<notify::RecommendedWatcher> {
    use notify::Watcher;
    let (tx, rx) = mpsc::channel::<()>();
    let tx2 = tx.clone();
    let mut watcher = notify::recommended_watcher(move |_res: notify::Result<notify::Event>| {
        let _ = tx2.send(());
    })
    .ok();
    if let Some(w) = watcher.as_mut()
        && let Err(e) = w.watch(&store.inbox(), notify::RecursiveMode::NonRecursive) {
            shared.log(format!("Surveillance de « À ranger » impossible : {e}"));
        }
    std::thread::spawn(move || {
        let mut told_unknown: HashSet<PathBuf> = HashSet::new();
        let _ = tx.send(()); // premier passage au lancement
        loop {
            // Réveil à chaque changement, et toutes les 30 s par sécurité
            let _ = rx.recv_timeout(Duration::from_secs(30));
            std::thread::sleep(Duration::from_millis(500));
            while rx.try_recv().is_ok() {}
            let mut again = false;
            let Ok(rd) = std::fs::read_dir(store.inbox()) else { continue };
            for e in rd.flatten() {
                let p = e.path();
                if !p.is_file() || told_unknown.contains(&p) {
                    continue;
                }
                let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                if name.starts_with('.') || name.ends_with(".part") || name.ends_with(".crdownload") || name.ends_with(".download") {
                    continue;
                }
                // Fichier encore en train d'arriver (copie, synchro) : on attend qu'il ne bouge plus
                let recent = e.metadata().and_then(|m| m.modified()).ok().and_then(|t| SystemTime::now().duration_since(t).ok()).map(|d| d < Duration::from_secs(3)).unwrap_or(false);
                if recent {
                    again = true;
                    continue;
                }
                match store.sort_inbox_file(&p) {
                    Ok(Some((src, out))) => {
                        let stored = out.path().file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                        shared.received(src, &stored);
                        shared.log(format!("{} : {name} rangé depuis « À ranger »", src.label()));
                    }
                    Ok(None) => {
                        shared.log(format!("« {name} » : fichier inconnu, laissé dans « À ranger »"));
                        told_unknown.insert(p);
                    }
                    Err(err) => shared.log(format!("« {name} » : impossible de le ranger ({err})")),
                }
            }
            if again {
                std::thread::sleep(Duration::from_secs(3));
                let _ = tx.send(());
            }
        }
    });
    watcher
}

/// Contexte du serveur à partir de l'identité.
pub fn context(id: &Identity, store: Store, shared: Arc<Shared>) -> Ctx {
    Ctx {
        store,
        token: Arc::new(RwLock::new(id.jeton.clone())),
        nom: Arc::new(RwLock::new(id.nom.clone())),
        shared,
        wake: Arc::new(RwLock::new(id.reveil.then(|| crate::system::WAKE_TIME.to_string()))),
    }
}

/// Après le réveil programmé de la nuit, l'ordinateur reste éveillé quelques minutes pour que le
/// téléphone ait le temps d'envoyer. (Vérifié toutes les 30 s ; le fil est figé pendant la veille.)
pub fn keep_awake_after_wake(wake: Arc<RwLock<Option<String>>>, shared: Arc<Shared>) {
    std::thread::spawn(move || {
        let mut guard: Option<keepawake::KeepAwake> = None;
        loop {
            let on = wake.read().unwrap().is_some() && crate::system::in_wake_window(chrono::Local::now().time());
            match (on, guard.is_some()) {
                (true, false) => {
                    guard = keepawake::Builder::default().idle(true).reason("Réveil programmé : réception des sauvegardes").app_name("DomoTech").create().ok();
                    shared.log("Réveil de la nuit : l'ordinateur reste éveillé quelques minutes pour recevoir");
                }
                (false, true) => guard = None,
                _ => {}
            }
            std::thread::sleep(Duration::from_secs(30));
        }
    });
}

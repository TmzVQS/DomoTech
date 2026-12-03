//! Intégration au système : lancement à l'ouverture de session, réveil programmé (Mac),
//! vérification des mises à jour.

use std::path::PathBuf;

pub const REPO: &str = "TmzVQS/EntrepotMacDroid";

/// Chemin de l'exécutable à relancer (l'AppImage elle-même sous Linux).
fn launcher() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("APPIMAGE") {
        return Some(PathBuf::from(p));
    }
    std::env::current_exe().ok()
}

// ------------------------------------------------------------------ lancement automatique

#[cfg(target_os = "macos")]
fn agent_file() -> Option<PathBuf> {
    directories::UserDirs::new().map(|d| d.home_dir().join("Library/LaunchAgents/app.entrepot.plist"))
}

#[cfg(all(unix, not(target_os = "macos")))]
fn agent_file() -> Option<PathBuf> {
    directories::BaseDirs::new().map(|d| d.config_dir().join("autostart/entrepot-macdroid.desktop"))
}

#[cfg(target_os = "windows")]
const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";

pub fn autostart_enabled() -> bool {
    #[cfg(not(target_os = "windows"))]
    {
        agent_file().is_some_and(|f| f.exists())
    }
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("reg").args(["query", RUN_KEY, "/v", "Entrepot MacDroid"]).output().map(|o| o.status.success()).unwrap_or(false)
    }
}

/// Lance l'Entrepôt (caché, dans la barre de menus) à chaque ouverture de session.
pub fn set_autostart(on: bool) -> anyhow::Result<()> {
    let exe = launcher().ok_or_else(|| anyhow::anyhow!("chemin de l'appli inconnu"))?;
    #[cfg(target_os = "macos")]
    {
        let f = agent_file().ok_or_else(|| anyhow::anyhow!("dossier personnel introuvable"))?;
        if on {
            std::fs::create_dir_all(f.parent().unwrap())?;
            let plist = format!(
                r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>Label</key><string>app.entrepot</string>
    <key>ProgramArguments</key><array><string>{}</string><string>--cache</string></array>
    <key>RunAtLoad</key><true/>
    <key>ProcessType</key><string>Interactive</string>
</dict>
</plist>
"#,
                xml_escape(&exe.to_string_lossy())
            );
            std::fs::write(&f, plist)?;
        } else if f.exists() {
            std::fs::remove_file(&f)?;
        }
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let f = agent_file().ok_or_else(|| anyhow::anyhow!("dossier de configuration introuvable"))?;
        if on {
            std::fs::create_dir_all(f.parent().unwrap())?;
            std::fs::write(&f, format!("[Desktop Entry]\nType=Application\nName=Entrepôt MacDroid\nExec=\"{}\" --cache\nX-GNOME-Autostart-enabled=true\n", exe.display()))?;
        } else if f.exists() {
            std::fs::remove_file(&f)?;
        }
    }
    #[cfg(target_os = "windows")]
    {
        let ok = if on {
            std::process::Command::new("reg").args(["add", RUN_KEY, "/v", "Entrepot MacDroid", "/t", "REG_SZ", "/d", &format!("\"{}\" --cache", exe.display()), "/f"]).status()?.success()
        } else {
            std::process::Command::new("reg").args(["delete", RUN_KEY, "/v", "Entrepot MacDroid", "/f"]).status()?.success()
        };
        anyhow::ensure!(ok, "registre inaccessible");
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

// ------------------------------------------------------------------ réveil programmé (Mac)

/// Heure du réveil quotidien : le Mac se réveille seul et reste éveillé un moment pour recevoir.
pub const WAKE_TIME: &str = "03:00";
/// Durée pendant laquelle le Mac reste éveillé après le réveil programmé.
pub const WAKE_MINUTES: u32 = 20;

pub fn wake_supported() -> bool {
    cfg!(target_os = "macos")
}

/// Programme (ou annule) le réveil quotidien. Demande le mot de passe administrateur du Mac une fois.
pub fn set_wake(on: bool) -> anyhow::Result<()> {
    #[cfg(target_os = "macos")]
    {
        let cmd = if on { format!("pmset repeat wakeorpoweron MTWRFSU {WAKE_TIME}:00") } else { "pmset repeat cancel".to_string() };
        let prompt = if on { "L'Entrepôt veut réveiller ce Mac chaque nuit à 3 h pour recevoir les sauvegardes du téléphone." } else { "L'Entrepôt veut annuler le réveil de chaque nuit." };
        let script = format!("do shell script \"{cmd}\" with prompt \"{prompt}\" with administrator privileges");
        let out = std::process::Command::new("osascript").args(["-e", &script]).output()?;
        anyhow::ensure!(out.status.success(), "{}", if String::from_utf8_lossy(&out.stderr).contains("-128") { "annulé".to_string() } else { String::from_utf8_lossy(&out.stderr).trim().to_string() });
        Ok(())
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = on;
        anyhow::bail!("pas encore disponible sur ce système")
    }
}

/// Le réveil est-il bien programmé dans le système ? (`pmset -g sched`)
pub fn wake_scheduled() -> bool {
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("pmset").args(["-g", "sched"]).output().map(|o| String::from_utf8_lossy(&o.stdout).contains("wake")).unwrap_or(false)
    }
    #[cfg(not(target_os = "macos"))]
    {
        false
    }
}

/// Juste après le réveil programmé, l'ordinateur doit rester éveillé quelques minutes.
pub fn in_wake_window(now: chrono::NaiveTime) -> bool {
    let start = chrono::NaiveTime::parse_from_str(WAKE_TIME, "%H:%M").unwrap();
    now >= start && now < start + chrono::Duration::minutes(WAKE_MINUTES as i64)
}

// ------------------------------------------------------------------ mises à jour

#[derive(Clone, Debug)]
pub struct Update {
    pub version: String,
    pub url: String,
    pub notes: String,
}

/// « 1.0.10 » > « 1.0.9 »
pub fn newer(remote: &str, local: &str) -> bool {
    let parse = |s: &str| s.trim_start_matches('v').split('.').map(|x| x.parse::<u32>().unwrap_or(0)).collect::<Vec<_>>();
    parse(remote) > parse(local)
}

/// Dernière version publiée sur GitHub, si elle est plus récente que celle-ci.
pub fn check_update() -> Option<Update> {
    let mut res = ureq::get(format!("https://api.github.com/repos/{REPO}/releases/latest"))
        .header("User-Agent", concat!("Entrepot-MacDroid/", env!("CARGO_PKG_VERSION")))
        .header("Accept", "application/vnd.github+json")
        .call()
        .ok()?;
    let text = res.body_mut().read_to_string().ok()?;
    let v: serde_json::Value = serde_json::from_str(&text).ok()?;
    let tag = v["tag_name"].as_str()?.trim_start_matches('v').to_string();
    if !newer(&tag, env!("CARGO_PKG_VERSION")) {
        return None;
    }
    Some(Update { version: tag, url: v["html_url"].as_str().unwrap_or("").to_string(), notes: v["body"].as_str().unwrap_or("").to_string() })
}

pub fn open_url(url: &str) {
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(url).spawn();
    #[cfg(target_os = "windows")]
    let _ = std::process::Command::new("cmd").args(["/C", "start", "", url]).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let _ = std::process::Command::new("xdg-open").arg(url).spawn();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_and_wake_window() {
        assert!(newer("1.0.10", "1.0.9"));
        assert!(newer("v1.1.0", "1.0.9"));
        assert!(!newer("1.0.0", "1.0.0"));
        let t = |s: &str| chrono::NaiveTime::parse_from_str(s, "%H:%M").unwrap();
        assert!(in_wake_window(t("03:05")));
        assert!(!in_wake_window(t("02:59")));
        assert!(!in_wake_window(t("03:20")));
    }
}

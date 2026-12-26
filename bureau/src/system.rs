//! Intégration au système : lancement à l'ouverture de session, réveil programmé (Mac),
//! vérification des mises à jour.

use std::path::PathBuf;

pub const REPO: &str = "TmzVQS/DomoTech";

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
            std::fs::write(&f, format!("[Desktop Entry]\nType=Application\nName=DomoTech\nExec=\"{}\" --cache\nX-GNOME-Autostart-enabled=true\n", exe.display()))?;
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
        let prompt = if on { "DomoTech veut réveiller ce Mac chaque nuit à 3 h pour recevoir les sauvegardes du téléphone." } else { "DomoTech veut annuler le réveil de chaque nuit." };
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
    /// Page de la version (repli si l'installation automatique est impossible)
    pub url: String,
    pub notes: String,
    /// Fichier à télécharger pour ce système (zip Mac, .exe Windows, AppImage Linux)
    pub asset: Option<String>,
}

/// « 1.0.10 » > « 1.0.9 »
pub fn newer(remote: &str, local: &str) -> bool {
    let parse = |s: &str| s.trim_start_matches('v').split('.').map(|x| x.parse::<u32>().unwrap_or(0)).collect::<Vec<_>>();
    parse(remote) > parse(local)
}

/// Fin du nom du fichier publié pour ce système.
fn asset_suffix() -> &'static str {
    if cfg!(target_os = "macos") { "-Mac.zip" } else if cfg!(target_os = "windows") { ".exe" } else { "x86_64.AppImage" }
}

const USER_AGENT: &str = concat!("DomoTech/", env!("CARGO_PKG_VERSION"));

/// Dernière version publiée sur GitHub, si elle est plus récente que celle-ci.
pub fn check_update() -> Option<Update> {
    let mut res = ureq::get(format!("https://api.github.com/repos/{REPO}/releases/latest"))
        .header("User-Agent", USER_AGENT)
        .header("Accept", "application/vnd.github+json")
        .call()
        .ok()?;
    let text = res.body_mut().read_to_string().ok()?;
    let v: serde_json::Value = serde_json::from_str(&text).ok()?;
    let tag = v["tag_name"].as_str()?.trim_start_matches('v').to_string();
    if !newer(&tag, env!("CARGO_PKG_VERSION")) {
        return None;
    }
    let liens: Vec<&str> = v["assets"].as_array().map(|a| a.iter().filter_map(|x| x["browser_download_url"].as_str()).collect()).unwrap_or_default();
    let asset = asset_in(&liens);
    // Le paquet de ce système, ou sa signature, n'est pas (encore) joint à la version : rien à installer pour l'instant
    asset.as_ref()?;
    Some(Update { version: tag, url: v["html_url"].as_str().unwrap_or("").to_string(), notes: v["body"].as_str().unwrap_or("").to_string(), asset })
}

/// Le paquet de ce système, seulement si sa signature est jointe aussi.
fn asset_in(liens: &[&str]) -> Option<String> {
    liens.iter().find(|u| u.starts_with("https://github.com/") && u.ends_with(asset_suffix()) && liens.contains(&format!("{u}.sig").as_str())).map(|u| u.to_string())
}

/// Le fichier téléchargé est-il bien signé par l'auteur, pour cette version ? Sinon il est effacé et rien n'est installé.
fn check_signature(u: &Update, url: &str, file: &std::path::Path) -> anyhow::Result<()> {
    let r = (|| {
        let sig = ureq::get(format!("{url}.sig")).header("User-Agent", USER_AGENT).call()?.body_mut().with_config().limit(1000).read_to_string()?;
        crate::signature::verifie(url.rsplit('/').next().unwrap_or(""), &u.version, &std::fs::read(file)?, &sig, crate::signature::CLE)
    })();
    if r.is_err() { let _ = std::fs::remove_file(file); }
    r
}

/// Télécharge [url] dans [dest], en signalant l'avancement (octets reçus, total).
pub fn download(url: &str, dest: &std::path::Path, mut progress: impl FnMut(u64, u64)) -> anyhow::Result<()> {
    use std::io::{Read, Write};
    let mut res = ureq::get(url).header("User-Agent", USER_AGENT).call()?;
    let total = res.headers().get("content-length").and_then(|v| v.to_str().ok()).and_then(|v| v.parse().ok()).unwrap_or(0);
    let mut reader = res.body_mut().with_config().limit(2 << 30).reader();
    let mut f = std::fs::File::create(dest)?;
    let mut buf = vec![0u8; 1 << 16];
    let mut done = 0u64;
    loop {
        let n = reader.read(&mut buf)?;
        if n == 0 { break; }
        f.write_all(&buf[..n])?;
        done += n as u64;
        progress(done, total);
    }
    f.sync_all()?;
    if total > 0 && done != total { anyhow::bail!("téléchargement incomplet"); }
    Ok(())
}

/// Les fichiers d'une ancienne version laissés par la mise à jour (Windows) : effacés au démarrage.
pub fn clean_after_update() {
    #[cfg(target_os = "windows")]
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::fs::remove_file(exe.with_extension("ancien.exe"));
    }
}

/// Installe la mise à jour, puis relance l'appli (cette fonction ne revient pas si tout s'est bien passé).
pub fn install_update(u: &Update, progress: impl FnMut(u64, u64)) -> anyhow::Result<()> {
    let url = u.asset.as_deref().ok_or_else(|| anyhow::anyhow!("pas de fichier pour ce système dans cette version"))?;
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        use std::os::unix::fs::PermissionsExt;
        // Linux : on remplace l'AppImage elle-même (Linux permet de remplacer un fichier en cours d'utilisation)
        let target = PathBuf::from(std::env::var("APPIMAGE").map_err(|_| anyhow::anyhow!("pas lancée depuis une AppImage"))?);
        let tmp = target.with_extension("nouvelle");
        download(url, &tmp, progress)?;
        check_signature(u, url, &tmp)?;
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o755))?;
        std::fs::rename(&tmp, &target)?;
        std::process::Command::new(&target).spawn()?;
        std::process::exit(0);
    }
    #[cfg(target_os = "windows")]
    {
        // Windows : un .exe en cours d'utilisation peut être renommé (pas effacé) ; le nouveau prend sa place
        let exe = std::env::current_exe()?;
        let tmp = exe.with_extension("nouveau.exe");
        download(url, &tmp, progress)?;
        check_signature(u, url, &tmp)?;
        let old = exe.with_extension("ancien.exe");
        let _ = std::fs::remove_file(&old);
        std::fs::rename(&exe, &old)?;
        std::fs::rename(&tmp, &exe)?;
        std::process::Command::new(&exe).spawn()?;
        std::process::exit(0);
    }
    #[cfg(target_os = "macos")]
    {
        // Mac : le zip contient « DomoTech.app » ; il remplace l'appli actuelle dans le même dossier
        let (bundle, work) = mac_update_dirs()?;
        let zip_path = work.join("maj.zip");
        download(url, &zip_path, progress)?;
        check_signature(u, url, &zip_path)?;
        replace_app(&zip_path, &work, &bundle)?;
    }
    #[allow(unreachable_code)]
    Ok(())
}

/// L'appli .app en cours d'utilisation, et un dossier de travail neuf à côté d'elle (même disque).
#[cfg(target_os = "macos")]
pub fn mac_update_dirs() -> anyhow::Result<(PathBuf, PathBuf)> {
    let exe = std::env::current_exe()?;
    let bundle = exe.ancestors().find(|p| p.extension().is_some_and(|e| e == "app")).ok_or_else(|| anyhow::anyhow!("pas lancée depuis une appli .app"))?.to_path_buf();
    let work = bundle.parent().ok_or_else(|| anyhow::anyhow!("dossier de l'appli introuvable"))?.join(".domotech-maj");
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work)?;
    Ok((bundle, work))
}

/// Remplace l'appli par celle du zip, puis la relance (ne revient pas si tout s'est bien passé).
#[cfg(target_os = "macos")]
pub fn replace_app(zip_path: &std::path::Path, work: &std::path::Path, bundle: &std::path::Path) -> anyhow::Result<()> {
    let new_app = unzip_app(zip_path, work)?;
    let target = bundle.with_file_name(new_app.file_name().unwrap());
    let parked = work.join("ancienne.app");
    std::fs::rename(bundle, &parked)?;
    if let Err(e) = std::fs::rename(&new_app, &target) {
        let _ = std::fs::rename(&parked, bundle);
        return Err(e.into());
    }
    // Relance une fois cette appli fermée, puis rangement. Dans un groupe à part : lancée par macOS à l'ouverture
    // de session, l'appli voit tout son groupe arrêté dès qu'elle se ferme (la relance était tuée avec elle)
    use std::os::unix::process::CommandExt;
    std::process::Command::new("/bin/sh").arg("-c").arg(RELAUNCH).arg("domotech-relance")
        .arg(std::process::id().to_string()).arg(&target).arg(work)
        .stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null())
        .process_group(0).spawn()?;
    std::process::exit(0);
}

/// Attend la fin de l'ancienne appli ($1, 20 s au plus), ouvre la nouvelle ($2, trois essais), efface le dossier de travail ($3).
#[cfg(target_os = "macos")]
const RELAUNCH: &str = r#"n=0; while kill -0 "$1" 2>/dev/null && [ $n -lt 100 ]; do sleep 0.2; n=$((n+1)); done
for i in 1 2 3; do open -n "$2" && break; sleep 2; done
rm -rf "$3""#;

/// Efface ce qu'une mise à jour précédente a laissé à côté de l'appli (jusqu'à la 1.1.2, le rangement était interrompu).
pub fn clean_update_leftovers() {
    #[cfg(target_os = "macos")]
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.ancestors().find(|p| p.extension().is_some_and(|e| e == "app")).and_then(|b| b.parent())
        && dir.join(".domotech-maj").exists() {
            let _ = std::fs::remove_dir_all(dir.join(".domotech-maj"));
        }
}

/// Sort l'appli .app d'un zip (droits d'exécution compris) ; renvoie son chemin.
#[cfg(target_os = "macos")]
fn unzip_app(zip_path: &std::path::Path, into: &std::path::Path) -> anyhow::Result<PathBuf> {
    use std::os::unix::fs::PermissionsExt;
    let mut z = zip::ZipArchive::new(std::fs::File::open(zip_path)?)?;
    let mut app = None;
    for i in 0..z.len() {
        let mut e = z.by_index(i)?;
        let Some(rel) = e.enclosed_name() else { continue };
        if rel.starts_with("__MACOSX") { continue; }
        let out = into.join("extrait").join(&rel);
        if e.is_dir() { std::fs::create_dir_all(&out)?; continue; }
        if let Some(p) = out.parent() { std::fs::create_dir_all(p)?; }
        let mut f = std::fs::File::create(&out)?;
        std::io::copy(&mut e, &mut f)?;
        if let Some(mode) = e.unix_mode() { std::fs::set_permissions(&out, std::fs::Permissions::from_mode(mode & 0o777))?; }
        if app.is_none() && let Some(first) = rel.components().next() {
            let first = PathBuf::from(first.as_os_str());
            if first.extension().is_some_and(|x| x == "app") { app = Some(into.join("extrait").join(first)); }
        }
    }
    app.ok_or_else(|| anyhow::anyhow!("pas d'appli dans le fichier téléchargé"))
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
    fn update_needs_its_signature() {
        let a = format!("https://github.com/x/DomoTech{}", asset_suffix());
        let s = format!("{a}.sig");
        assert_eq!(asset_in(&[&a, &s]), Some(a.clone()));
        assert_eq!(asset_in(&[&a]), None, "sans signature, la version est ignorée");
        let d = format!("https://ailleurs.example/DomoTech{}", asset_suffix());
        assert_eq!(asset_in(&[&d, &format!("{d}.sig")]), None);
    }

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

#[cfg(all(test, target_os = "macos"))]
mod tests_maj {
    /// Le zip publié (fait par packaging/macos.sh) redonne une appli lançable : exécutable avec ses droits.
    #[test]
    fn unzips_the_published_app() {
        let zip = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("dist/DomoTech-Mac.zip");
        if !zip.exists() { return; }
        let tmp = tempfile::tempdir().unwrap();
        let app = super::unzip_app(&zip, tmp.path()).unwrap();
        assert_eq!(app.file_name().unwrap(), "DomoTech.app");
        use std::os::unix::fs::PermissionsExt;
        let exe = app.join("Contents/MacOS/entrepot");
        assert!(std::fs::metadata(&exe).unwrap().permissions().mode() & 0o111 != 0, "exécutable sans droit d'exécution");
        let out = std::process::Command::new("codesign").args(["--verify", "--deep"]).arg(&app).output().unwrap();
        assert!(out.status.success(), "signature abîmée : {}", String::from_utf8_lossy(&out.stderr));
    }
}

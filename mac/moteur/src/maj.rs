//! Mises à jour de l'appli Mac en Swift : versions « macos-vX.Y.Z » du dépôt. Le fichier téléchargé n'est installé que
//! s'il est signé (Ed25519) par la clé gardée sur le Mac de publication : un fichier changé sur GitHub ou en route est refusé.

use anyhow::{bail, Context, Result};
use base64::Engine;
use entrepot::system;
use serde_json::{json, Value};

const PREFIXE: &str = "macos-v";
const FICHIER: &str = "DomoTech-Swift.zip";
const CLE_PUBLIQUE: &str = include_str!("../cle-publique.txt");
const B64: base64::engine::GeneralPurpose = base64::engine::general_purpose::STANDARD;

/// Ce qui est signé : la version aussi, pour qu'une ancienne version ne passe pas pour une nouvelle.
pub fn a_signer(version: &str, zip: &[u8]) -> Vec<u8> {
    [format!("DomoTech macOS {version}\n").as_bytes(), ring::digest::digest(&ring::digest::SHA256, zip).as_ref()].concat()
}

pub fn verifie(version: &str, zip: &[u8], signature: &str, cle: &str) -> Result<()> {
    let (s, c) = (B64.decode(signature.trim())?, B64.decode(cle.trim())?);
    ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, c).verify(&a_signer(version, zip), &s).map_err(|_| anyhow::anyhow!("signature fausse : mise à jour refusée"))
}

fn lit(url: &str) -> Result<String> {
    Ok(ureq::get(url).header("User-Agent", "DomoTech").header("Accept", "application/vnd.github+json").call()?.body_mut().read_to_string()?)
}

/// La version la plus récente, si elle est plus neuve que celle-ci.
pub fn cherche() -> Result<Option<Value>> {
    let v: Value = serde_json::from_str(&lit(&format!("https://api.github.com/repos/{}/releases?per_page=40", system::REPO))?)?;
    Ok(choisit(&v, env!("CARGO_PKG_VERSION")))
}

fn choisit(v: &Value, ici: &str) -> Option<Value> {
    v.as_array()?.iter().filter(|r| r["draft"] != true).filter_map(|r| {
        let ver = r["tag_name"].as_str()?.strip_prefix(PREFIXE)?;
        let lien = |n: &str| r["assets"].as_array()?.iter().find(|a| a["name"] == n)?["browser_download_url"].as_str().map(str::to_string);
        let (zip, sig) = (lien(FICHIER)?, lien(&format!("{FICHIER}.sig"))?);
        system::newer(ver, ici).then(|| json!({ "version": ver, "notes": r["body"], "page": r["html_url"], "zip": zip, "sig": sig }))
    }).reduce(|a, b| if system::newer(b["version"].as_str().unwrap(), a["version"].as_str().unwrap()) { b } else { a })
}

/// Télécharge, vérifie, remplace l'appli et la relance (ne revient pas si tout s'est bien passé).
pub fn installe(avance: impl FnMut(u64, u64)) -> Result<()> {
    let m = cherche()?.context("pas de nouvelle version")?;
    let t = |k: &str| m[k].as_str().unwrap_or("").to_string();
    if !t("zip").starts_with("https://github.com/") || !t("sig").starts_with("https://github.com/") { bail!("adresse inattendue"); }
    let (appli, travail) = system::mac_update_dirs()?;
    let r = (|| {
        let zip = travail.join("maj.zip");
        system::download(&t("zip"), &zip, avance)?;
        verifie(&t("version"), &std::fs::read(&zip)?, &lit(&t("sig"))?, CLE_PUBLIQUE)?;
        system::replace_app(&zip, &travail, &appli)
    })();
    let _ = std::fs::remove_dir_all(&travail);
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    use ring::signature::{Ed25519KeyPair, KeyPair};

    #[test]
    fn signature_exigee() {
        let p = Ed25519KeyPair::from_seed_unchecked(&[4; 32]).unwrap();
        let cle = B64.encode(p.public_key().as_ref());
        let sig = B64.encode(p.sign(&a_signer("2.0.1", b"zip")));
        assert!(verifie("2.0.1", b"zip", &sig, &cle).is_ok());
        assert!(verifie("2.0.1", b"zlp", &sig, &cle).is_err());
        assert!(verifie("9.9.9", b"zip", &sig, &cle).is_err());
        assert!(verifie("2.0.1", b"zip", "", &cle).is_err());
        assert_eq!(B64.decode(CLE_PUBLIQUE.trim()).unwrap().len(), 32);
    }

    #[test]
    fn choisit_la_bonne_version() {
        let a = |n: &str| json!({ "name": n, "browser_download_url": format!("https://github.com/{n}") });
        let r = |t: &str, l: Vec<Value>| json!({ "tag_name": t, "assets": l, "body": "", "html_url": "" });
        let v = json!([r("v9.0.0", vec![a("DomoTech-Mac.zip")]), r("macos-v2.1.0", vec![a(FICHIER), a("DomoTech-Swift.zip.sig")]), r("macos-v2.0.9", vec![a(FICHIER), a("DomoTech-Swift.zip.sig")]), r("macos-v3.0.0", vec![a(FICHIER)])]);
        assert_eq!(choisit(&v, "2.0.0").unwrap()["version"], "2.1.0", "sans signature jointe, une version est ignorée");
        assert!(choisit(&v, "2.1.0").is_none());
    }
}

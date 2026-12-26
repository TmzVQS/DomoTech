//! Mises à jour de DomoTech-Swift. Le fichier « version.json », joint à chaque version, dit quelle est la dernière : il se
//! télécharge comme n'importe quel fichier, sans la limite de 60 demandes par heure que GitHub impose à son API.
//! L'appli téléchargée n'est installée que si elle est signée (Ed25519) par la clé gardée sur le Mac de publication : un
//! fichier changé sur GitHub ou en route est refusé.

use anyhow::{anyhow, bail, Context, Result};
use entrepot::{signature, system};
use serde_json::{json, Value};

const VERSIONS: &str = "https://github.com/TmzVQS/DomoTech-Swift/releases";
const FICHIER: &str = "DomoTech-Swift.zip";

fn lit(url: &str) -> Result<String> {
    let mut r = ureq::get(url).header("User-Agent", "DomoTech").call().map_err(|e| match e {
        ureq::Error::StatusCode(403 | 429) => anyhow!("GitHub limite les demandes pour le moment : réessayez dans une heure."),
        ureq::Error::StatusCode(c) => anyhow!("GitHub ne répond pas correctement (erreur {c}) : réessayez plus tard."),
        _ => anyhow!("GitHub est injoignable : vérifiez la connexion à Internet."),
    })?;
    Ok(r.body_mut().read_to_string()?)
}

/// La dernière version, si elle est plus neuve que celle-ci.
pub fn cherche() -> Result<Option<Value>> {
    choisit(&lit(&format!("{VERSIONS}/latest/download/version.json"))?, env!("CARGO_PKG_VERSION"))
}

fn choisit(t: &str, ici: &str) -> Result<Option<Value>> {
    let v: Value = serde_json::from_str(t).context("réponse de GitHub illisible")?;
    let ver = v["version"].as_str().unwrap_or("");
    // La version entre dans l'adresse du téléchargement : des chiffres et des points, rien d'autre
    if ver.split('.').count() != 3 || !ver.split('.').all(|x| !x.is_empty() && x.len() < 6 && x.bytes().all(|c| c.is_ascii_digit())) { bail!("numéro de version inattendu"); }
    let zip = format!("{VERSIONS}/download/v{ver}/{FICHIER}");
    Ok(system::newer(ver, ici).then(|| json!({ "version": ver, "notes": v["notes"], "page": format!("{VERSIONS}/tag/v{ver}"), "sig": format!("{zip}.sig"), "zip": zip })))
}

/// Télécharge, vérifie, remplace l'appli et la relance (ne revient pas si tout s'est bien passé).
pub fn installe(avance: impl FnMut(u64, u64)) -> Result<()> {
    let m = cherche()?.context("pas de nouvelle version")?;
    let t = |k: &str| m[k].as_str().unwrap_or("").to_string();
    let (appli, travail) = system::mac_update_dirs()?;
    let r = (|| {
        let zip = travail.join("maj.zip");
        system::download(&t("zip"), &zip, avance)?;
        signature::verifie("macOS", &t("version"), &std::fs::read(&zip)?, &lit(&t("sig"))?, signature::CLE)?;
        system::replace_app(&zip, &travail, &appli)
    })();
    let _ = std::fs::remove_dir_all(&travail);
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choisit_la_bonne_version() {
        let m = choisit(r#"{"version":"2.10.0","notes":"x"}"#, "2.9.0").unwrap().unwrap();
        assert_eq!(m["zip"], "https://github.com/TmzVQS/DomoTech-Swift/releases/download/v2.10.0/DomoTech-Swift.zip");
        assert!(choisit(r#"{"version":"2.10.0"}"#, "2.10.0").unwrap().is_none());
        for v in ["", "2.1", "2.1.0/../x", "2..1", "a.b.c"] { assert!(choisit(&json!({ "version": v }).to_string(), "1.0.0").is_err(), "{v}"); }
        assert!(choisit("<html>", "1.0.0").is_err());
    }
}

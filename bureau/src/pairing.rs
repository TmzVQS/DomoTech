//! Identité de l'ordinateur et jumelage : certificat TLS auto-signé, jeton secret,
//! contenu du QR code à scanner avec le téléphone.

use base64::Engine;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

pub const DEFAULT_PORT: u16 = 47470;

/// Ce qui est gardé entre deux lancements (fichier `entrepot.json`, lisible par soi seul).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Identity {
    /// Nom affiché sur le téléphone (« Mac de Camille »).
    pub nom: String,
    pub port: u16,
    /// Jeton secret (32 octets, base64url) envoyé par le téléphone à chaque requête.
    pub jeton: String,
    pub cert_pem: String,
    pub key_pem: String,
    /// Empreinte SHA-256 du certificat (hex), épinglée par le téléphone.
    pub empreinte: String,
    /// Dossier de l'Entrepôt (réglable).
    #[serde(default)]
    pub dossier: Option<PathBuf>,
    /// Réveil quotidien programmé (Mac) : l'heure est annoncée au téléphone.
    #[serde(default)]
    pub reveil: bool,
    /// Le lancement à l'ouverture de session a déjà été proposé (activé au premier lancement).
    #[serde(default)]
    pub demarrage_regle: bool,
    /// Ne plus chercher les mises à jour tout seul (sinon : au lancement puis une fois par jour).
    #[serde(default)]
    pub maj_manuelle: bool,
}

pub fn new_token() -> String {
    let mut b = [0u8; 32];
    rand::fill(&mut b);
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(b)
}

impl Identity {
    /// Nouvelle identité : certificat neuf (valable pour le nom de l'ordinateur), jeton neuf.
    pub fn generate(nom: &str, host: &str) -> anyhow::Result<Identity> {
        let names = vec![host.to_string(), "localhost".to_string(), "entrepot.local".to_string()];
        let ck = rcgen::generate_simple_self_signed(names)?;
        let empreinte = hex::encode(Sha256::digest(ck.cert.der()));
        Ok(Identity {
            nom: nom.to_string(),
            port: DEFAULT_PORT,
            jeton: new_token(),
            cert_pem: ck.cert.pem(),
            key_pem: ck.signing_key.serialize_pem(),
            empreinte,
            dossier: None,
            reveil: false,
            demarrage_regle: false,
            maj_manuelle: false,
        })
    }

    /// Lit l'identité enregistrée, ou en crée une.
    pub fn load_or_create(file: &Path, nom: &str, host: &str) -> anyhow::Result<Identity> {
        if let Ok(text) = std::fs::read_to_string(file)
            && let Ok(id) = serde_json::from_str::<Identity>(&text) {
                return Ok(id);
            }
        let id = Identity::generate(nom, host)?;
        id.save(file)?;
        Ok(id)
    }

    pub fn save(&self, file: &Path) -> anyhow::Result<()> {
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = file.with_extension("tmp");
        write_private(&tmp, serde_json::to_string_pretty(self)?.as_bytes())?;
        std::fs::rename(&tmp, file)?;
        Ok(())
    }

    /// Rejumeler : nouveau jeton, l'ancien téléphone ne peut plus envoyer.
    pub fn new_pairing(&mut self) {
        self.jeton = new_token();
    }
}

/// Écrit un fichier lisible par soi seul, dès sa création (jamais lisible par un autre compte, même un instant).
pub fn write_private(file: &Path, data: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let _ = std::fs::remove_file(file);
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(0o600);
    }
    let mut f = o.open(file)?;
    f.write_all(data)?;
    f.sync_all()
}

/// Le texte du QR code (section 4 de la conception).
pub fn pairing_uri(id: &Identity, host: &str, ip: Option<&str>, mac: Option<&str>) -> String {
    let mut q = vec![
        ("n", id.nom.clone()),
        ("h", host.to_string()),
        ("p", id.port.to_string()),
        ("t", id.jeton.clone()),
        ("fp", id.empreinte.clone()),
    ];
    if let Some(ip) = ip {
        q.insert(2, ("ip", ip.to_string()));
    }
    if let Some(mac) = mac {
        q.push(("mac", mac.to_string()));
    }
    let query: Vec<String> = q.into_iter().map(|(k, v)| format!("{k}={}", encode(&v))).collect();
    format!("entrepot://jumeler?{}", query.join("&"))
}

/// Encodage d'URL (RFC 3986, caractères non réservés gardés tels quels).
fn encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Compare deux jetons sans révéler par le temps de réponse où ils diffèrent.
pub fn same_token(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_host_names() {
        use crate::services::looks_generated;
        assert!(looks_generated("2a01cb0012345678abcdef"));
        assert!(looks_generated("2a01-cb00-1234-5678"));
        assert!(looks_generated("192-168-1-52"));
        assert!(!looks_generated("bazzite"));
        assert!(!looks_generated("MacBook-Air-de-Camille"));
        assert!(!looks_generated("pc-salon"));
    }

    #[test]
    fn identity_and_uri() {
        let tmp = tempfile::tempdir().unwrap();
        let f = tmp.path().join("conf/entrepot.json");
        let id = Identity::load_or_create(&f, "Mac de test", "mac-test.local").unwrap();
        assert_eq!(id.jeton.len(), 43);
        assert_eq!(id.empreinte.len(), 64);
        assert!(id.cert_pem.contains("BEGIN CERTIFICATE"));
        // Relu tel quel au lancement suivant
        assert_eq!(Identity::load_or_create(&f, "autre", "autre").unwrap(), id);
        let uri = pairing_uri(&id, "mac-test.local", Some("192.168.1.20"), Some("aa:bb:cc:dd:ee:ff"));
        assert!(uri.starts_with("entrepot://jumeler?n=Mac%20de%20test&h=mac-test.local&ip=192.168.1.20&p=47470&t="));
        assert!(uri.contains(&format!("fp={}", id.empreinte)));
        assert!(uri.ends_with("&mac=aa%3Abb%3Acc%3Add%3Aee%3Aff"));
        let mut id2 = id.clone();
        id2.new_pairing();
        assert_ne!(id2.jeton, id.jeton);
        assert!(same_token(&id.jeton, &id.jeton.clone()));
        assert!(!same_token(&id.jeton, &id2.jeton));
        assert!(!same_token("a", "ab"));
    }

    /// Le fichier d'identité (jeton, clé du certificat) n'est lisible que par soi.
    #[cfg(unix)]
    #[test]
    fn identity_file_is_private() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let f = tmp.path().join("entrepot.json");
        Identity::generate("Mac", "mac.local").unwrap().save(&f).unwrap();
        assert_eq!(std::fs::metadata(&f).unwrap().permissions().mode() & 0o777, 0o600);
    }
}

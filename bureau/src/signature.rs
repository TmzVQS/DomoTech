//! Signature des mises à jour (Ed25519). La clé privée reste sur le Mac de publication : un fichier déposé sur GitHub par
//! quelqu'un d'autre, ou modifié après coup, est refusé par l'appli.

use base64::Engine;

/// Clé publique, la même pour toutes les versions pour ordinateur.
pub const CLE: &str = include_str!("../assets/cle-maj.txt");
const B64: base64::engine::GeneralPurpose = base64::engine::general_purpose::STANDARD;

/// Ce qui est signé. Le nom du fichier et la version en font partie : une ancienne version, ou le fichier d'un autre
/// système, ne passe pas pour la nouvelle.
pub fn message(nom: &str, version: &str, contenu: &[u8]) -> Vec<u8> {
    [format!("DomoTech {nom} {version}\n").as_bytes(), ring::digest::digest(&ring::digest::SHA256, contenu).as_ref()].concat()
}

pub fn verifie(nom: &str, version: &str, contenu: &[u8], signature: &str, cle: &str) -> anyhow::Result<()> {
    let (s, c) = (B64.decode(signature.trim())?, B64.decode(cle.trim())?);
    ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, c).verify(&message(nom, version, contenu), &s)
        .map_err(|_| anyhow::anyhow!("signature fausse, ce fichier ne vient pas de l'auteur de DomoTech : mise à jour refusée"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ring::signature::{Ed25519KeyPair, KeyPair};

    #[test]
    fn signature_exigee() {
        let p = Ed25519KeyPair::from_seed_unchecked(&[4; 32]).unwrap();
        let cle = B64.encode(p.public_key().as_ref());
        let sig = B64.encode(p.sign(&message("DomoTech.exe", "2.0.1", b"zip")));
        assert!(verifie("DomoTech.exe", "2.0.1", b"zip", &sig, &cle).is_ok());
        assert!(verifie("DomoTech.exe", "2.0.1", b"zlp", &sig, &cle).is_err());
        assert!(verifie("DomoTech.exe", "9.9.9", b"zip", &sig, &cle).is_err());
        assert!(verifie("DomoTech-Mac.zip", "2.0.1", b"zip", &sig, &cle).is_err());
        assert!(verifie("DomoTech.exe", "2.0.1", b"zip", "", &cle).is_err());
        assert!(verifie("DomoTech.exe", "2.0.1", b"zip", &sig, CLE).is_err());
        assert_eq!(B64.decode(CLE.trim()).unwrap().len(), 32);
    }
}

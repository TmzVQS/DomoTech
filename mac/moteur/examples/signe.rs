//! Signature des mises à jour. `cargo run --example signe -- cle <fichier>` crée la clé (une seule fois) ;
//! `… -- <fichier clé> <version> <zip>` écrit `<zip>.sig`.
use base64::Engine;
use ring::signature::{Ed25519KeyPair, KeyPair};

fn main() -> anyhow::Result<()> {
    let b64 = base64::engine::general_purpose::STANDARD;
    let a: Vec<String> = std::env::args().skip(1).collect();
    if a.len() == 2 && a[0] == "cle" {
        anyhow::ensure!(!std::path::Path::new(&a[1]).exists(), "la clé existe déjà");
        let mut g = [0u8; 32];
        rand::fill(&mut g);
        entrepot::pairing::write_private(a[1].as_ref(), b64.encode(g).as_bytes())?;
        println!("{}", b64.encode(Ed25519KeyPair::from_seed_unchecked(&g).unwrap().public_key().as_ref()));
        return Ok(());
    }
    anyhow::ensure!(a.len() == 3, "usage : signe <clé> <version> <zip>");
    let p = Ed25519KeyPair::from_seed_unchecked(&b64.decode(std::fs::read_to_string(&a[0])?.trim())?).map_err(|_| anyhow::anyhow!("clé illisible"))?;
    let zip = std::fs::read(&a[2])?;
    let sig = b64.encode(p.sign(&domotech_moteur::maj::a_signer(&a[1], &zip)));
    domotech_moteur::maj::verifie(&a[1], &zip, &sig, include_str!("../cle-publique.txt"))?;
    std::fs::write(format!("{}.sig", a[2]), sig)?;
    Ok(())
}

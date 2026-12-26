//! Signature des mises à jour. `cargo run --example signe -- cle <fichier>` crée la clé (une seule fois) ;
//! `… -- <fichier clé> <version> <fichier>…` écrit `<fichier>.sig` à côté de chacun.
use base64::Engine;
use entrepot::signature;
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
    anyhow::ensure!(a.len() >= 3, "usage : signe <clé> <version> <fichier>…");
    let p = Ed25519KeyPair::from_seed_unchecked(&b64.decode(std::fs::read_to_string(&a[0])?.trim())?).map_err(|_| anyhow::anyhow!("clé illisible"))?;
    for f in &a[2..] {
        let nom = std::path::Path::new(f).file_name().and_then(|n| n.to_str()).unwrap_or_default();
        // L'appli Mac en Swift signe sous ce nom depuis sa 2.0.0
        let nom = if nom == "DomoTech-Swift.zip" { "macOS" } else { nom };
        let contenu = std::fs::read(f)?;
        let sig = b64.encode(p.sign(&signature::message(nom, &a[1], &contenu)));
        signature::verifie(nom, &a[1], &contenu, &sig, signature::CLE)?;
        std::fs::write(format!("{f}.sig"), sig)?;
        println!("signé : {f}");
    }
    Ok(())
}

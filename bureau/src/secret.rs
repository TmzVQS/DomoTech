//! Mots de passe et clés dans le trousseau de l'ordinateur.
//!
//! Sur Mac, une entrée du trousseau n'est lisible sans question que par l'appli qui l'a écrite, reconnue à sa signature.
//! Une appli signée avec un certificat stable garde donc ses propres entrées, sous son nom : écrites par elle, elles sont
//! relues sans rien demander, mise à jour après mise à jour. L'ancienne entrée est reprise une fois, et laissée en place.

use std::sync::OnceLock;

const COMMUN: &str = "Entrepot MacDroid";
static A_PART: OnceLock<&'static str> = OnceLock::new();

/// À appeler au démarrage par une appli signée avec un certificat stable.
pub fn a_part(service: &'static str) { let _ = A_PART.set(service); }

pub fn lit(nom: &str) -> keyring::Result<String> {
    let ancien = || keyring::Entry::new(COMMUN, nom)?.get_password();
    let Some(s) = A_PART.get() else { return ancien() };
    let e = keyring::Entry::new(s, nom)?;
    match e.get_password() {
        Err(keyring::Error::NoEntry) => {
            let v = ancien()?;
            let _ = e.set_password(&v);
            Ok(v)
        }
        r => r,
    }
}

pub fn retient(nom: &str, valeur: &str) -> keyring::Result<()> {
    keyring::Entry::new(A_PART.get().unwrap_or(&COMMUN), nom)?.set_password(valeur)
}

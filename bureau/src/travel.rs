//! Temps de trajet et adresses, comme dans Calendrimoi (`net/Travel.kt`, à garder identiques) :
//!
//! - adresses proposées pendant la saisie : villes connues et lieux déjà utilisés (sans réseau), puis Photon (OpenStreetMap) ;
//! - lieu trouvé par Nominatim, sinon Photon ; trajet par OSRM (serveurs FOSSGIS : voiture, vélo, à pied, hors circulation) ;
//! - sans itinéraire : estimation à vol d'oiseau, signalée comme telle.
//!
//! Rien n'est envoyé sans un départ et un lieu ; aucun identifiant. « Ma position » n'existe que sur le téléphone.

use crate::phrase::fold_text;
use chrono::{Duration, NaiveDateTime, Timelike};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration as StdDuration, Instant};

/// Départ spécial de Calendrimoi : la position du téléphone.
pub const HERE: &str = "Ma position";

#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub lat: f64,
    pub lon: f64,
    pub label: String,
}

/// Façon de se déplacer ([id] : enregistré dans l'évènement).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Mode {
    Car,
    Bike,
    Foot,
}

impl Mode {
    pub const ALL: [Mode; 3] = [Mode::Car, Mode::Bike, Mode::Foot];

    pub fn id(self) -> &'static str {
        match self { Mode::Car => "car", Mode::Bike => "bike", Mode::Foot => "foot" }
    }
    pub fn label(self) -> &'static str {
        match self { Mode::Car => "En voiture", Mode::Bike => "À vélo", Mode::Foot => "À pied" }
    }
    pub fn of(id: &str) -> Mode {
        Mode::ALL.into_iter().find(|m| m.id() == id).unwrap_or(Mode::Car)
    }
    /// Vitesse moyenne (km/h) et détours, pour l'estimation à vol d'oiseau.
    fn crow(self) -> (f64, f64) {
        match self { Mode::Car => (70.0, 1.3), Mode::Bike => (15.0, 1.25), Mode::Foot => (4.5, 1.2) }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Trip {
    pub minutes: i64,
    pub km: i64,
    pub to: Place,
    /// false : estimation à vol d'oiseau.
    pub by_road: bool,
}

pub fn is_here(s: &str) -> bool {
    fold_text(s.trim()) == fold_text(HERE)
}

/// Heure à laquelle partir : début moins le trajet, arrondi aux 5 minutes d'avant.
pub fn leave_at(start: NaiveDateTime, minutes: i64) -> NaiveDateTime {
    let t = start - Duration::minutes(minutes);
    t.date().and_hms_opt(t.hour(), t.minute() / 5 * 5, 0).unwrap()
}

/// D'où l'on part vraiment : le départ écrit, sinon le départ habituel. Vide si aucun n'est utilisable ici.
pub fn departure<'a>(event: &'a str, home: &'a str) -> &'a str {
    [event.trim(), home.trim()].into_iter().find(|s| !s.is_empty() && !is_here(s)).unwrap_or("")
}

// ---------- Réseau ----------

/// Pas de réponse (réseau coupé, serveur en panne) : à distinguer de « rien trouvé ».
#[derive(Debug)]
struct Offline;

static AGENT: LazyLock<ureq::Agent> = LazyLock::new(|| {
    ureq::Agent::config_builder()
        .timeout_global(Some(StdDuration::from_secs(15)))
        .user_agent(concat!("DomoTech/", env!("CARGO_PKG_VERSION")))
        .build()
        .new_agent()
});

fn get(url: &str, params: &[(&str, &str)]) -> Result<Value, Offline> {
    let mut res = AGENT.get(url).query_pairs(params.iter().copied()).call().map_err(|_| Offline)?;
    let text = res.body_mut().read_to_string().map_err(|_| Offline)?;
    serde_json::from_str(&text).map_err(|_| Offline)
}

const PHOTON: &str = "https://photon.komoot.io/api/";

fn photon(query: &str, limit: &str, near: Option<&Place>) -> Result<Vec<Value>, Offline> {
    let near = near.map(|p| (format!("{:.3}", p.lat), format!("{:.3}", p.lon)));
    let mut q = vec![("q", query.trim()), ("limit", limit), ("lang", "fr")];
    if let Some((lat, lon)) = &near {
        q.push(("lat", lat));
        q.push(("lon", lon));
    }
    Ok(get(PHOTON, &q)?["features"].as_array().cloned().unwrap_or_default())
}

fn photon_place(f: &Value, label: String) -> Option<Place> {
    let c = &f["geometry"]["coordinates"];
    Some(Place { lat: c[1].as_f64()?, lon: c[0].as_f64()?, label })
}

fn nominatim(query: &str) -> Result<Option<Place>, Offline> {
    // Une demande par seconde au plus (règle du service)
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap();
    if let Some(t) = *last {
        std::thread::sleep(StdDuration::from_millis(1100).saturating_sub(t.elapsed()));
    }
    let v = get("https://nominatim.openstreetmap.org/search", &[("format", "jsonv2"), ("limit", "1"), ("accept-language", "fr"), ("q", query.trim())]);
    *last = Some(Instant::now());
    let v = v?;
    let num = |k: &str| v[0][k].as_str().and_then(|s| s.parse::<f64>().ok());
    Ok(num("lat").zip(num("lon")).map(|(lat, lon)| Place { lat, lon, label: v[0]["display_name"].as_str().unwrap_or(query).to_string() }))
}

// ---------- Adresses ----------

static PLACES: LazyLock<Mutex<HashMap<String, Place>>> = LazyLock::new(Default::default);
static ROUTES: LazyLock<Mutex<HashMap<String, Trip>>> = LazyLock::new(Default::default);

fn key(s: &str) -> String {
    fold_text(s.trim())
}

/// Adresse choisie dans les suggestions : ses coordonnées servent directement au calcul.
pub fn remember(p: &Place) {
    PLACES.lock().unwrap().insert(key(&p.label), p.clone());
}

/// Coordonnées déjà connues pour un texte (sans réseau).
pub fn known(text: &str) -> Option<Place> {
    PLACES.lock().unwrap().get(&key(text)).cloned()
}

fn place(query: &str) -> Result<Place, String> {
    if let Some(p) = known(query) {
        return Ok(p);
    }
    let first = nominatim(query);
    let mut offline = first.is_err();
    let found = first.ok().flatten().or_else(|| match photon(query, "1", None) {
        Ok(l) => { offline = false; l.first().and_then(|f| photon_place(f, query.trim().to_string())) }
        Err(_) => { offline = true; None }
    });
    let p = found.ok_or_else(|| {
        if offline { "Calcul impossible pour l'instant (pas de réseau ?).".to_string() } else { format!("Lieu introuvable : « {} ». Essayez avec la ville.", query.trim()) }
    })?;
    PLACES.lock().unwrap().insert(key(query), p.clone());
    Ok(p)
}

/// Coordonnées d'un départ (None : introuvable, sans réseau, ou « Ma position »).
pub fn locate(text: &str) -> Option<Place> {
    if text.trim().is_empty() || is_here(text) { None } else { place(text).ok() }
}

/// Adresses pour `query`, les plus proches de `near` d'abord.
pub fn suggest(query: &str, near: Option<&Place>) -> Vec<Place> {
    if query.trim().chars().count() < 3 {
        return vec![];
    }
    let mut out: Vec<Place> = vec![];
    for f in photon(query, "7", near).unwrap_or_default() {
        if let Some(p) = photon_label(&f["properties"]).and_then(|l| photon_place(&f, l))
            && !out.iter().any(|x| x.label == p.label) {
                out.push(p);
            }
    }
    out
}

/// « 12 Avenue Charles de Gaulle, 83400 Hyères », « Gare de Nice-Ville, 06000 Nice », « Nice (Alpes-Maritimes) ».
pub fn photon_label(o: &Value) -> Option<String> {
    let s = |k: &str| o[k].as_str().unwrap_or("").trim();
    let (name, street, num) = (s("name"), s("street"), s("housenumber"));
    let city = if s("city").is_empty() { s("county") } else { s("city") };
    let first = if !street.is_empty() && !num.is_empty() {
        if !name.is_empty() && name != street { format!("{name}, {num} {street}") } else { format!("{num} {street}") }
    } else if !street.is_empty() && !name.is_empty() && name != street {
        format!("{name}, {street}")
    } else if !name.is_empty() {
        name.to_string()
    } else if !street.is_empty() {
        street.to_string()
    } else {
        return None;
    };
    let town = [s("postcode"), city].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" ");
    let tail = if first == city {
        if s("state").is_empty() { String::new() } else { format!(" ({})", s("state")) }
    } else if !town.is_empty() {
        format!(", {town}")
    } else {
        String::new()
    };
    let abroad = !s("countrycode").is_empty() && !s("countrycode").eq_ignore_ascii_case("FR");
    Some(format!("{first}{tail}{}", if abroad { format!(", {}", s("country")) } else { String::new() }))
}

// ---------- Itinéraire ----------

pub fn distance_km(a: &Place, b: &Place) -> f64 {
    let (d_lat, d_lon) = ((b.lat - a.lat).to_radians(), (b.lon - a.lon).to_radians());
    let h = (d_lat / 2.0).sin().powi(2) + a.lat.to_radians().cos() * b.lat.to_radians().cos() * (d_lon / 2.0).sin().powi(2);
    2.0 * 6371.0 * h.sqrt().asin()
}

/// Sans itinéraire : distance à vol d'oiseau, allongée des détours, à la vitesse moyenne du mode.
pub fn crow_flies(a: &Place, b: &Place, mode: Mode) -> Trip {
    let (speed, detour) = mode.crow();
    let km = distance_km(a, b) * detour;
    Trip { minutes: ((km / speed * 60.0).round() as i64).max(1), km: km.round() as i64, to: b.clone(), by_road: false }
}

fn route(a: &Place, b: &Place, mode: Mode) -> Result<Trip, String> {
    let k = format!("{}:{:.4},{:.4};{:.4},{:.4}", mode.id(), a.lat, a.lon, b.lat, b.lon);
    if let Some(t) = ROUTES.lock().unwrap().get(&k) {
        return Ok(Trip { to: b.clone(), ..t.clone() });
    }
    let coords = format!("{:.6},{:.6};{:.6},{:.6}", a.lon, a.lat, b.lon, b.lat);
    let mut urls = vec![format!("https://routing.openstreetmap.de/routed-{}/route/v1/driving/{coords}", mode.id())];
    if mode == Mode::Car {
        urls.push(format!("https://router.project-osrm.org/route/v1/driving/{coords}"));
    }
    let crow = distance_km(a, b);
    for url in urls {
        let Ok(v) = get(&url, &[("overview", "false")]) else { continue };
        if v["code"] != "Ok" {
            continue;
        }
        let r = &v["routes"][0];
        let Some((dur, dist)) = r["duration"].as_f64().zip(r["distance"].as_f64()) else { continue };
        let t = Trip { minutes: ((dur / 60.0).round() as i64).max(1), km: (dist / 1000.0).round() as i64, to: b.clone(), by_road: true };
        // Un itinéraire plus court que la ligne droite : points rattachés à de mauvaises routes (mer, autre continent)
        if t.km as f64 >= crow * 0.9 - 1.0 {
            ROUTES.lock().unwrap().insert(k, t.clone());
            return Ok(t);
        }
    }
    if crow > 1000.0 {
        return Err("Pas d'itinéraire entre ces deux lieux.".into());
    }
    Ok(crow_flies(a, b, mode))
}

/// Trajet de `from` à `to` (réseau : hors du fil de la fenêtre), ou un message à montrer.
pub fn estimate(from: &str, to: &str, mode: Mode) -> Result<Trip, String> {
    if from.trim().is_empty() || to.trim().is_empty() {
        return Err("Indiquez un départ et un lieu.".into());
    }
    if is_here(from) {
        return Err("« Ma position » ne marche que sur le téléphone : écrivez une ville ou une adresse.".into());
    }
    let a = place(from)?;
    let mut b = place(to)?;
    // « Avenue de Gaulle » trouvée à l'autre bout du monde : on cherche plutôt près du départ
    if distance_km(&a, &b) > 1000.0
        && let Some(p) = photon(to, "1", Some(&a)).ok().and_then(|l| photon_place(l.first()?, to.trim().to_string())) {
            b = p;
        }
    route(&a, &b, mode)
}

/// Itinéraire à ouvrir dans le navigateur (OpenStreetMap), ou seulement le lieu si le départ est inconnu.
pub fn map_url(from: &str, to: &str, mode: Mode) -> String {
    match (known(from), known(to)) {
        (Some(a), Some(b)) => {
            let engine = match mode { Mode::Car => "fossgis_osrm_car", Mode::Bike => "fossgis_osrm_bike", Mode::Foot => "fossgis_osrm_foot" };
            format!("https://www.openstreetmap.org/directions?engine={engine}&route={:.5}%2C{:.5}%3B{:.5}%2C{:.5}", a.lat, a.lon, b.lat, b.lon)
        }
        (None, Some(b)) => format!("https://www.openstreetmap.org/?mlat={0:.5}&mlon={1:.5}#map=16/{0:.5}/{1:.5}", b.lat, b.lon),
        _ => format!("https://www.openstreetmap.org/search?query={}", encode(to.trim())),
    }
}

/// Texte dans une adresse web.
fn encode(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn p(lat: f64, lon: f64) -> Place {
        Place { lat, lon, label: String::new() }
    }

    /// Mêmes règles que `HabitTravelTest` de Calendrimoi.
    #[test]
    fn adresses_lisibles() {
        let l = |v| photon_label(&v).unwrap();
        assert_eq!(l(json!({"street": "Avenue Charles de Gaulle", "housenumber": "12", "postcode": "83400", "city": "Hyères", "countrycode": "FR"})), "12 Avenue Charles de Gaulle, 83400 Hyères");
        assert_eq!(l(json!({"name": "Nice", "city": "Nice", "state": "Provence-Alpes-Côte d'Azur", "countrycode": "FR"})), "Nice (Provence-Alpes-Côte d'Azur)");
        assert_eq!(l(json!({"name": "Gare de Nice-Ville", "street": "Avenue Thiers", "postcode": "06000", "city": "Nice"})), "Gare de Nice-Ville, Avenue Thiers, 06000 Nice");
        assert_eq!(l(json!({"name": "Genève", "city": "Genève", "countrycode": "CH", "country": "Suisse"})), "Genève, Suisse");
        assert!(photon_label(&json!({"postcode": "83400"})).is_none());
    }

    #[test]
    fn vol_d_oiseau_et_heure_de_depart() {
        let (lyon, paris) = (p(45.76, 4.83), p(48.85, 2.35));
        let km = distance_km(&lyon, &paris);
        assert!((385.0..400.0).contains(&km), "{km}");
        let t = crow_flies(&lyon, &paris, Mode::Car);
        assert!(!t.by_road && (480..=530).contains(&t.km) && (420..=450).contains(&t.minutes), "{t:?}");
        assert!(crow_flies(&lyon, &paris, Mode::Foot).minutes > crow_flies(&lyon, &paris, Mode::Bike).minutes);
        let d = |s| crate::calendar::datetime(s).unwrap();
        assert_eq!(leave_at(d("2026-12-28T09:30"), 47), d("2026-12-28T08:40"));
        assert_eq!(leave_at(d("2026-12-28T00:10"), 30), d("2026-12-27T23:40"));
    }

    #[test]
    fn depart_utilisable_sur_l_ordinateur() {
        assert_eq!(departure("Lyon", "Hyères"), "Lyon");
        assert_eq!(departure("", "Hyères"), "Hyères");
        assert_eq!(departure("ma Position", " Hyères "), "Hyères");
        assert_eq!(departure("Ma position", "Ma position"), "");
        assert!(estimate("Ma position", "Nice", Mode::Car).unwrap_err().contains("téléphone"));
    }

    #[test]
    fn lien_du_plan() {
        assert_eq!(map_url("", "Rue de l'Église, Nîmes", Mode::Car), "https://www.openstreetmap.org/search?query=Rue%20de%20l%27%C3%89glise%2C%20N%C3%AEmes");
        remember(&Place { lat: 1.0, lon: 2.0, label: "Départ-essai".into() });
        remember(&Place { lat: 3.0, lon: 4.0, label: "Arrivée-essai".into() });
        assert!(map_url("depart-essai", "arrivee-essai", Mode::Bike).ends_with("engine=fossgis_osrm_bike&route=1.00000%2C2.00000%3B3.00000%2C4.00000"));
    }

    /// Avec le réseau : `cargo test -- --ignored vrai_trajet --nocapture`.
    #[test]
    #[ignore]
    fn vrai_trajet() {
        for m in Mode::ALL {
            let t = estimate("Hyères", "Toulon", m).unwrap();
            println!("{m:?} {} min, {} km, route : {}", t.minutes, t.km, t.by_road);
            assert!(t.by_road && (15..=30).contains(&t.km));
        }
        assert!(estimate("Lyon", "zzqxw vbnmk", Mode::Car).unwrap_err().contains("introuvable"));
        let s = suggest("12 avenue de belgique", locate("Hyères").as_ref());
        println!("{:#?}", s.iter().map(|p| &p.label).collect::<Vec<_>>());
        assert!(!s.is_empty());
    }
}

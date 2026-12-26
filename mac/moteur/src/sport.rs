//! Séances de sport : bilan d'une période, détail d'une séance (tracé, kilomètres, zones de pouls), records.

use crate::sante::{Point, Seance, Vue};
use chrono::{DateTime, Datelike, Local, NaiveDate, TimeZone};
use entrepot::stats::Period;
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub fn nom_sport(cle: &str) -> String {
    match cle {
        "running" => "Course à pied", "treadmill" => "Course sur tapis", "walking" => "Marche", "hiking" => "Randonnée", "cycling" | "biking" => "Vélo",
        "indoor_cycling" => "Vélo d'appartement", "swimming" => "Natation", "strength" | "weightlifting" => "Musculation", "hiit" => "Fractionné (HIIT)",
        "yoga" => "Yoga", "pilates" => "Pilates", "elliptical" => "Elliptique", "rowing" => "Aviron / rameur", "football" => "Football", "basketball" => "Basket",
        "tennis" => "Tennis", "badminton" => "Badminton", "climbing" => "Escalade", "boxing" => "Boxe / arts martiaux", "dancing" => "Danse", "skiing" => "Ski",
        "mtb" => "VTT", "trail" => "Trail", "roller" => "Roller", "skateboard" => "Skateboard", "kayak" => "Kayak / canoë", "bmx" => "BMX",
        "street_workout" => "Street workout", _ => "Autre activité",
    }.into()
}

pub fn quand(ms: i64) -> DateTime<Local> {
    Local.timestamp_millis_opt(ms).single().unwrap_or_default()
}

fn jour(s: &Seance) -> NaiveDate { quand(s.debut).date_naive() }
fn minutes(s: &Seance) -> f64 { ((s.fin - s.debut) as f64 / 60_000.0).max(0.0) }

pub fn resume(s: &Seance) -> Value {
    json!({
        "id": s.id, "sport": s.sport, "nom": if s.titre.is_empty() { nom_sport(&s.sport) } else { s.titre.clone() }, "genre": nom_sport(&s.sport),
        "debut": s.debut, "minutes": minutes(s), "km": s.distance.map(|d| d / 1000.0), "kcal": s.kcal, "denivele": s.denivele,
        "fcMoy": s.fc_moy, "fcMax": s.fc_max, "trace": s.trace.is_some(), "source": s.source,
    })
}

#[derive(Default, Clone, Copy)]
struct Total { n: usize, min: f64, km: f64, kcal: f64, dplus: f64 }

impl Total {
    fn plus(&mut self, s: &Seance) {
        self.n += 1;
        self.min += minutes(s);
        self.km += s.distance.unwrap_or(0.0) / 1000.0;
        self.kcal += s.kcal.unwrap_or(0.0);
        self.dplus += s.denivele.unwrap_or(0.0);
    }
    fn json(&self) -> Value { json!({ "seances": self.n, "minutes": self.min, "km": self.km, "kcal": self.kcal, "denivele": self.dplus }) }
}

pub fn bilan(v: &Vue, p: Period, jour_vu: NaiveDate, sport: Option<&str>) -> Value {
    let (du, au) = p.range(jour_vu);
    let (pdu, pau) = p.range(p.shift(jour_vu, -1));
    let garde = |s: &&Seance| sport.is_none_or(|x| x == s.sport);
    let (mut t, mut avant) = (Total::default(), Total::default());
    let mut par_sport: BTreeMap<&str, Total> = BTreeMap::new();
    let mut barres: BTreeMap<NaiveDate, Total> = BTreeMap::new();
    let mut liste = vec![];
    for s in v.seances.iter().filter(garde) {
        let j = jour(s);
        if j >= du && j <= au {
            t.plus(s);
            par_sport.entry(&s.sport).or_default().plus(s);
            let b = if p == Period::Year { j.with_day(1).unwrap() } else { j };
            barres.entry(b).or_default().plus(s);
            liste.push(resume(s));
        } else if j >= pdu && j <= pau {
            avant.plus(s);
        }
    }
    // Toutes les barres, même vides
    let mut b = vec![];
    let mut d = du;
    while d <= au {
        b.push(json!({ "date": d, "total": barres.get(&d).copied().unwrap_or_default().json() }));
        d = if p == Period::Year { d + chrono::Months::new(1) } else { d + chrono::Days::new(1) };
    }
    let mut sports: Vec<_> = par_sport.into_iter().collect();
    sports.sort_by(|a, b| b.1.min.total_cmp(&a.1.min));
    let mut connus: Vec<(String, usize)> = vec![];
    for s in &v.seances {
        match connus.iter_mut().find(|c| c.0 == s.sport) { Some(c) => c.1 += 1, None => connus.push((s.sport.clone(), 1)) }
    }
    connus.sort_by_key(|c| std::cmp::Reverse(c.1));
    json!({
        "du": du, "au": au, "titre": p.title(du, au), "precedent": p.previous_label(), "total": t.json(), "avant": avant.json(), "barres": b, "seances": liste,
        "sports": sports.iter().map(|(k, t)| json!({ "sport": k, "nom": nom_sport(k), "total": t.json() })).collect::<Vec<_>>(),
        "connus": connus.iter().map(|(k, n)| json!({ "sport": k, "nom": nom_sport(k), "nombre": n })).collect::<Vec<_>>(),
    })
}

// ---------- Tracés ----------

/// Mètres entre deux points.
fn ecart(a: &Point, b: &Point) -> f64 {
    let (la, lb) = (a.lat.to_radians(), b.lat.to_radians());
    let h = ((lb - la) / 2.0).sin().powi(2) + la.cos() * lb.cos() * ((b.lon - a.lon).to_radians() / 2.0).sin().powi(2);
    2.0 * 6_371_008.8 * h.sqrt().min(1.0).asin()
}

/// Distance parcourue à chaque point (m).
pub fn distances(pts: &[Point]) -> Vec<f64> {
    let mut d = 0.0;
    pts.iter().enumerate().map(|(i, p)| { if i > 0 { d += ecart(&pts[i - 1], p); } d }).collect()
}

/// Dénivelé positif : altitude lissée, comptée quand elle a bougé d'au moins 4 m (comme Moni-sport).
pub fn denivele(pts: &[Point]) -> f64 {
    let alt: Vec<f64> = pts.iter().filter_map(|p| p.alt).filter(|a| a.is_finite()).collect();
    let (mut haut, mut reference) = (0.0, None);
    for i in 0..alt.len() {
        let w = &alt[i.saturating_sub(2)..(i + 3).min(alt.len())];
        let e = w.iter().sum::<f64>() / w.len() as f64;
        match reference {
            None => reference = Some(e),
            Some(r) if e - r >= 4.0 => { haut += e - r; reference = Some(e); }
            Some(r) if r - e >= 4.0 => reference = Some(e),
            _ => {}
        }
    }
    haut
}

/// Temps de chaque kilomètre (secondes) et longueur du dernier.
fn kilometres(pts: &[Point], d: &[f64]) -> Vec<Value> {
    let mut out = vec![];
    let Some(mut t0) = pts.first().and_then(|p| p.t) else { return out };
    let (mut borne, mut fc, mut d0) = (1000.0, vec![], 0.0);
    for i in 1..pts.len() {
        let (Some(a), Some(b)) = (pts[i - 1].t, pts[i].t) else { continue };
        if let Some(f) = pts[i].fc { fc.push(f); }
        while d[i] >= borne && d[i] > d[i - 1] {
            let t = a + ((b - a) as f64 * (borne - d[i - 1]) / (d[i] - d[i - 1])) as i64;
            out.push(json!({ "km": out.len() + 1, "secondes": (t - t0) as f64 / 1000.0, "metres": 1000.0, "fc": moyenne(&fc) }));
            t0 = t;
            d0 = borne;
            borne += 1000.0;
            fc.clear();
        }
    }
    let reste = d.last().copied().unwrap_or(0.0) - d0;
    if reste >= 100.0 && let Some(t) = pts.last().and_then(|p| p.t) {
        out.push(json!({ "km": out.len() + 1, "secondes": (t - t0) as f64 / 1000.0, "metres": reste, "fc": moyenne(&fc) }));
    }
    out
}

fn moyenne(l: &[f64]) -> Option<f64> { (!l.is_empty()).then(|| l.iter().sum::<f64>() / l.len() as f64) }

/// Pouls maximum observé dans toutes les séances (écarte les pics absurdes) : sert aux zones d'effort.
pub fn pouls_max(v: &Vue) -> f64 {
    let mut l: Vec<f64> = v.seances.iter().filter_map(|s| s.fc_max).filter(|f| (100.0..=220.0).contains(f)).collect();
    l.sort_by(|a, b| b.total_cmp(a));
    // La 2e valeur : une seule mesure isolée ne fixe pas toutes les zones
    l.get(1).or(l.first()).copied().unwrap_or(190.0).max(150.0)
}

pub fn detail(v: &Vue, s: &Seance, pts: &[Point]) -> Value {
    let d = distances(pts);
    let max = pouls_max(v);
    let mut zones = [0.0f64; 5];
    for w in pts.windows(2) {
        if let (Some(a), Some(b), Some(f)) = (w[0].t, w[1].t, w[1].fc) {
            let s = (b - a) as f64 / 1000.0;
            if s > 0.0 && s < 60.0 { zones[(((f / max) - 0.5) * 10.0).clamp(0.0, 4.0) as usize] += s; }
        }
    }
    // Au plus 1 200 points pour la carte et les courbes ; vitesse lissée sur une trentaine de secondes
    let pas = pts.len().div_ceil(1200).max(1);
    let mut points = vec![];
    for i in (0..pts.len()).filter(|i| i % pas == 0 || i + 1 == pts.len()) {
        let (mut a, mut b) = (i, i);
        while a > 0 && pts[i].t.zip(pts[a].t).is_some_and(|(x, y)| x - y < 15_000) { a -= 1; }
        while b + 1 < pts.len() && pts[b].t.zip(pts[i].t).is_some_and(|(x, y)| x - y < 15_000) { b += 1; }
        let vit = pts[b].t.zip(pts[a].t).map(|(x, y)| (x - y) as f64 / 1000.0).filter(|t| *t > 0.0).map(|t| (d[b] - d[a]) / t * 3.6);
        let p = &pts[i];
        points.push(json!([p.lat, p.lon, d[i], p.alt, p.fc, vit]));
    }
    let mut o = resume(s);
    o["fin"] = json!(s.fin);
    o["extras"] = json!(s.extras.iter().filter_map(|(k, v)| {
        let (nom, u, dec) = match k.as_str() {
            "power" => ("Puissance moyenne", "W", 0), "max_power" => ("Puissance max", "W", 0), "cadence" => ("Cadence moyenne", "/min", 0),
            "max_speed" => ("Vitesse max", "km/h", 1), "stride" => ("Longueur de foulée", "m", 2), "vosc" => ("Oscillation verticale", "cm", 1),
            "gct" => ("Contact au sol", "ms", 0), "effort" => ("Effort ressenti", "/10", 1), _ => return None,
        };
        Some(json!({ "nom": nom, "valeur": format!("{} {u}", entrepot::stats::num(*v, dec)) }))
    }).collect::<Vec<_>>());
    o["points"] = json!(points);
    o["kilometres"] = json!(kilometres(pts, &d));
    o["zones"] = if zones.iter().sum::<f64>() > 60.0 { json!(zones) } else { Value::Null };
    o["poulsMax"] = json!(max);
    o
}

/// Records par sport : plus longue distance, plus longue séance, plus grand dénivelé.
pub fn records(v: &Vue) -> Value {
    let mut par: BTreeMap<&str, Vec<&Seance>> = BTreeMap::new();
    for s in &v.seances { par.entry(&s.sport).or_default().push(s); }
    let mut l: Vec<_> = par.into_iter().collect();
    l.sort_by_key(|x| std::cmp::Reverse(x.1.len()));
    let top = |l: &[&Seance], f: &dyn Fn(&Seance) -> Option<f64>| l.iter().filter_map(|s| f(s).filter(|v| *v > 0.0).map(|v| (v, s.id.clone(), s.debut))).max_by(|a, b| a.0.total_cmp(&b.0));
    json!(l.iter().map(|(k, l)| {
        let mut r = vec![];
        let mut met = |nom: &str, u: &str, x: Option<(f64, String, i64)>| if let Some((v, id, t)) = x { r.push(json!({ "nom": nom, "unite": u, "valeur": v, "id": id, "debut": t })); };
        met("Plus longue distance", "km", top(l, &|s| s.distance.map(|d| d / 1000.0)));
        met("Plus longue séance", "min", top(l, &|s| Some(minutes(s))));
        met("Plus grand dénivelé", "m", top(l, &|s| s.denivele));
        met("Plus de calories", "kcal", top(l, &|s| s.kcal));
        json!({ "sport": k, "nom": nom_sport(k), "seances": l.len(), "records": r })
    }).collect::<Vec<_>>())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ligne droite vers le nord, un point toutes les 10 s à 3 m/s.
    fn piste(n: usize) -> Vec<Point> {
        (0..n).map(|i| Point { lat: 45.0 + i as f64 * 30.0 / 111_195.0, lon: 6.0, alt: Some(400.0 + i as f64), fc: Some(140.0), t: Some(i as i64 * 10_000) }).collect()
    }

    #[test]
    fn distance_denivele_kilometres() {
        let p = piste(101);
        let d = distances(&p);
        assert!((d[100] - 3000.0).abs() < 5.0, "{}", d[100]);
        let up = denivele(&p);
        assert!(up > 88.0 && up <= 100.0, "{up}");
        let k = kilometres(&p, &d);
        assert!((k[0]["secondes"].as_f64().unwrap() - 333.3).abs() < 2.0, "{}", k[0]);
        assert!(kilometres(&[], &[]).is_empty() && denivele(&[]) == 0.0 && distances(&[]).is_empty());
    }

    #[test]
    fn detail_borne() {
        let v = Vue::default();
        let o = detail(&v, &Seance { sport: "running".into(), ..Default::default() }, &piste(5000));
        assert!(o["points"].as_array().unwrap().len() <= 1201);
        let vit = o["points"][500][5].as_f64().unwrap();
        assert!((vit - 10.8).abs() < 0.2, "{vit}");
        // Séance sans tracé : rien ne casse
        assert!(detail(&v, &Seance::default(), &[])["zones"].is_null());
    }

    #[test]
    fn bilan_compare_a_la_periode_d_avant() {
        let ms = |s: &str| Local.from_local_datetime(&s.parse::<chrono::NaiveDateTime>().unwrap()).unwrap().timestamp_millis();
        let s = |d: &str, km: f64| Seance { id: d.into(), sport: "running".into(), debut: ms(d), fin: ms(d) + 1_800_000, distance: Some(km * 1000.0), ..Default::default() };
        let v = Vue { seances: vec![s("2026-12-23T10:00:00", 5.0), s("2026-12-21T10:00:00", 7.0), s("2026-12-15T10:00:00", 4.0)], ..Default::default() };
        let b = bilan(&v, Period::Week, "2026-12-23".parse().unwrap(), None);
        assert_eq!((b["total"]["seances"].as_i64(), b["avant"]["seances"].as_i64()), (Some(2), Some(1)));
        assert_eq!(b["barres"].as_array().unwrap().len(), 7);
        assert_eq!(bilan(&v, Period::Year, "2026-12-23".parse().unwrap(), Some("yoga"))["barres"].as_array().unwrap().len(), 12);
    }
}

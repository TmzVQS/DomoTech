//! Ce que montre l'onglet Santé : dernières valeurs, courbes, tendances, valeurs inhabituelles.

use crate::mesures::{self, M, MESURES};
use crate::sante::Vue;
use chrono::{Datelike, Days, Local, Months, NaiveDate};
use entrepot::stats::{month_short, num, Period};
use serde_json::{json, Value};
use std::collections::BTreeMap;

type Serie = BTreeMap<NaiveDate, f64>;

fn valeurs(s: &Serie, du: NaiveDate, au: NaiveDate) -> Vec<f64> {
    if du > au { return vec![]; }
    s.range(du..=au).map(|x| *x.1).collect()
}

fn moyenne(l: &[f64]) -> Option<f64> { (!l.is_empty()).then(|| l.iter().sum::<f64>() / l.len() as f64) }

/// « 7 h 24 », « 8 452 », « 72,4 kg ».
pub fn texte(m: &M, v: f64) -> String {
    if m.unite == "h" {
        let t = v.round() as i64;
        return if t < 60 { format!("{t} min") } else { format!("{} h {:02}", t / 60, t % 60) };
    }
    let n = num(m.affiche(v), m.decimales);
    if m.unite.is_empty() { n } else if m.unite.starts_with('/') { format!("{n}{}", m.unite) } else { format!("{n} {}", m.unite) }
}

/// Toutes les mesures qui ont des données, avec leur dernière valeur et les 7 derniers jours.
pub fn mesures(v: &Vue, auj: NaiveDate) -> Value {
    let l: Vec<Value> = MESURES.iter().filter_map(|m| {
        let s = v.jours.get(m.cle)?;
        let (jour, val) = s.range(..=auj).next_back()?;
        let debut = auj - Days::new(6);
        let spark: Vec<Option<f64>> = (0..7).map(|i| s.get(&(debut + Days::new(i))).map(|x| m.affiche(*x))).collect();
        // Aujourd'hui n'est pas fini : les cumuls se comparent sur 7 jours entiers
        let depuis = if m.cumul { debut - Days::new(1) } else { debut };
        let recent = moyenne(&valeurs(s, depuis, depuis + Days::new(6)));
        let avant = moyenne(&valeurs(s, depuis - Days::new(7), depuis - Days::new(1)));
        Some(json!({
            "cle": m.cle, "nom": m.nom, "court": m.court, "unite": m.unite, "famille": m.famille, "cumul": m.cumul, "decimales": m.decimales, "sens": m.sens, "info": m.info,
            "jour": jour, "valeur": m.affiche(*val), "texte": texte(m, *val), "sparkline": spark, "moyenne": recent.map(|x| texte(m, x)),
            "evolution": recent.zip(avant).filter(|x| x.1.abs() > 1e-9).map(|(a, b)| a / b - 1.0), "jours": s.len(),
        }))
    }).collect();
    json!(l)
}

/// Une tranche de la courbe (un jour, une semaine, un mois ou une heure).
fn tranches(periode: &str, jour: NaiveDate) -> (NaiveDate, NaiveDate, Vec<(NaiveDate, NaiveDate)>) {
    match periode {
        "jour" => (jour, jour, vec![(jour, jour)]),
        "semaine" | "mois" => {
            let (a, b) = if periode == "mois" { Period::Month } else { Period::Week }.range(jour);
            (a, b, a.iter_days().take_while(|d| *d <= b).map(|d| (d, d)).collect())
        }
        "6mois" => {
            let fin = Period::Week.range(jour).1;
            let debut = fin - Days::new(26 * 7 - 1);
            (debut, fin, (0..26).map(|i| { let a = debut + Days::new(i * 7); (a, a + Days::new(6)) }).collect())
        }
        _ => {
            let (a, b) = Period::Year.range(jour);
            (a, b, (0..12).map(|i| { let d = a + Months::new(i); (d, d + Months::new(1) - Days::new(1)) }).collect())
        }
    }
}

fn recule(periode: &str, jour: NaiveDate) -> NaiveDate {
    match periode {
        "jour" => jour - Days::new(1),
        "semaine" => jour - Days::new(7),
        "mois" => jour - Months::new(1),
        "6mois" => jour - Days::new(26 * 7),
        _ => jour - Months::new(12),
    }
}

/// Mesures qui ont un minimum et un maximum à part.
fn bornes(cle: &str) -> Option<(&'static str, &'static str)> {
    (cle == "hr_avg").then_some(("hr_min", "hr_max"))
}

pub fn courbe(v: &Vue, cles: &[String], periode: &str, jour: NaiveDate, auj: NaiveDate) -> Value {
    let (du, au, tr) = tranches(periode, jour);
    let (pdu, pau, _) = tranches(periode, recule(periode, jour));
    let vide = Serie::new();
    let series: Vec<Value> = cles.iter().filter_map(|c| {
        let m = mesures::de(c)?;
        let s = v.jours.get(m.cle).unwrap_or(&vide);
        let minmax = bornes(m.cle).and_then(|(a, b)| Some((v.jours.get(a)?, v.jours.get(b)?)));
        let mut points: Vec<Value> = vec![];
        let heures = |c: &str| (periode == "jour").then(|| v.heures.get(c)?.get(&jour)).flatten();
        if let Some(h) = heures(m.cle) {
            let (hmin, hmax) = bornes(m.cle).map(|(a, b)| (heures(a), heures(b))).unwrap_or_default();
            for (i, x) in h.iter().enumerate() {
                let lit = |l: Option<&Vec<Option<f32>>>| l.and_then(|l| l[i]).map(|x| m.affiche(x as f64));
                if let Some(x) = x { points.push(json!({ "date": jour, "heure": i, "v": m.affiche(*x as f64), "min": lit(hmin), "max": lit(hmax) })); }
            }
        } else {
            for (a, b) in &tr {
                let l = valeurs(s, *a, *b);
                let Some(moy) = moyenne(&l) else { continue };
                let (min, max) = match minmax {
                    Some((i, x)) => (valeurs(i, *a, *b).into_iter().reduce(f64::min), valeurs(x, *a, *b).into_iter().reduce(f64::max)),
                    None => (l.iter().copied().reduce(f64::min), l.iter().copied().reduce(f64::max)),
                };
                points.push(json!({ "date": a, "v": m.affiche(moy), "min": min.map(|x| m.affiche(x)), "max": max.map(|x| m.affiche(x)), "texte": texte(m, moy) }));
            }
        }
        let l = valeurs(s, du, au.min(auj));
        let (now, avant) = (moyenne(&l), moyenne(&valeurs(s, pdu, pau)));
        Some(json!({
            "cle": m.cle, "nom": m.nom, "court": m.court, "unite": m.unite, "cumul": m.cumul, "decimales": m.decimales, "sens": m.sens, "points": points,
            "moyenne": now.map(|x| texte(m, x)), "moyenneValeur": now.map(|x| m.affiche(x)), "total": m.cumul.then(|| texte(m, l.iter().sum())),
            "min": l.iter().copied().reduce(f64::min).map(|x| texte(m, x)), "max": l.iter().copied().reduce(f64::max).map(|x| texte(m, x)),
            "evolution": now.zip(avant).filter(|x| x.1.abs() > 1e-9).map(|(a, b)| a / b - 1.0), "jours": l.len(),
        }))
    }).collect();
    let titre = match periode {
        "6mois" => format!("{} {} – {} {} {}", du.day(), month_short(du.month()), au.day(), month_short(au.month()), au.year()),
        "jour" => Period::Day.title(du, au),
        "semaine" => Period::Week.title(du, au),
        "mois" => Period::Month.title(du, au),
        _ => Period::Year.title(du, au),
    };
    json!({ "du": du, "au": au, "titre": titre, "series": series, "dernier": au >= auj })
}

pub fn nuit(v: &Vue, jour: Option<NaiveDate>) -> Value {
    let Some((j, n)) = (match jour { Some(j) => v.nuits.get_key_value(&j), None => v.nuits.iter().next_back() }) else { return Value::Null };
    json!({ "jour": j, "phases": n.phases.iter().map(|p| json!({ "du": p.0, "au": p.1, "phase": p.2 })).collect::<Vec<_>>() })
}

/// Mesures dont on surveille la tendance, avec le changement minimum pour en parler.
const TENDANCES: &[(&str, f64)] = &[
    ("steps", 0.07), ("active_kcal", 0.07), ("active_min", 0.10), ("distance", 0.07), ("sleep_total", 0.04), ("hr_resting", 0.03), ("hrv_sdnn", 0.06), ("hrv", 0.06),
    ("weight", 0.01), ("fat_ratio", 0.02), ("vo2max", 0.02), ("hr_walking", 0.03), ("walk_speed", 0.03), ("daylight", 0.15), ("energy_in", 0.06), ("hydration", 0.1), ("floors", 0.1),
];

/// Les 4 dernières semaines comparées aux 3 mois d'avant.
pub fn tendances(v: &Vue, auj: NaiveDate) -> Value {
    let mut out = vec![];
    for (cle, seuil) in TENDANCES {
        let (Some(m), Some(s)) = (mesures::de(cle), v.jours.get(*cle)) else { continue };
        // Aujourd'hui n'est pas fini : les cumuls s'arrêtent à hier
        let fin = if m.cumul { auj - Days::new(1) } else { auj };
        let milieu = fin - Days::new(27);
        let (r, a) = (valeurs(s, milieu, fin), valeurs(s, milieu - Days::new(90), milieu - Days::new(1)));
        let assez = if m.cumul || *cle == "sleep_total" { (14, 30) } else { (3, 5) };
        if r.len() < assez.0 || a.len() < assez.1 { continue; }
        let (r, a) = (moyenne(&r).unwrap(), moyenne(&a).unwrap());
        if a.abs() < 1e-9 { continue; }
        let c = r / a - 1.0;
        if c.abs() < *seuil { continue; }
        out.push(json!({
            "cle": m.cle, "nom": m.nom, "famille": m.famille, "hausse": c > 0.0, "bien": if m.sens == 0 { Value::Null } else { json!((c > 0.0) == (m.sens > 0)) },
            "recent": m.affiche(r), "avant": m.affiche(a), "recentTexte": texte(m, r), "avantTexte": texte(m, a), "evolution": c,
            "texte": format!("{} en moyenne ces 4 dernières semaines, contre {} les 3 mois d'avant.", texte(m, r), texte(m, a)),
        }));
    }
    json!(out)
}

/// Valeurs de la dernière nuit comparées à l'habitude (28 jours) : dans la fourchette, ou pas.
pub fn signes(v: &Vue, auj: NaiveDate) -> Value {
    let mut out = vec![];
    for cle in ["hr_resting", "hrv_sdnn", "resp_rate", "skin_temp", "spo2", "sleep_total"] {
        let (Some(m), Some(s)) = (mesures::de(cle), v.jours.get(cle)) else { continue };
        let Some((j, x)) = s.range(auj - Days::new(1)..=auj).next_back() else { continue };
        let l = valeurs(s, *j - Days::new(28), *j - Days::new(1));
        if l.len() < 7 { continue; }
        let moy = moyenne(&l).unwrap();
        let ecart = (l.iter().map(|y| (y - moy).powi(2)).sum::<f64>() / (l.len() - 1) as f64).sqrt();
        // Fourchette jamais plus étroite que la précision affichée
        let marge = (2.0 * ecart).max(moy.abs() * 0.01).max(1e-6);
        let etat = if *x > moy + marge { 1 } else if *x < moy - marge { -1 } else { 0 };
        out.push(json!({ "cle": cle, "nom": m.nom, "court": m.court, "jour": j, "texte": texte(m, *x), "etat": etat, "position": ((x - moy) / marge).clamp(-2.0, 2.0),
            "fourchette": format!("{} à {}", texte(m, moy - marge), texte(m, moy + marge)) }));
    }
    json!(out)
}

/// Anneaux du jour : bouger, exercice, debout.
pub fn anneaux(v: &Vue, jour: NaiveDate) -> Value {
    let lit = |c: &str| v.jours.get(c).and_then(|s| s.get(&jour)).copied().unwrap_or(0.0);
    let o = v.objectifs;
    let but = |x: Option<f64>, defaut: f64| x.filter(|v| *v > 0.0).unwrap_or(defaut);
    let donnees = ["active_kcal", "active_min", "stand_hours"].iter().any(|c| v.jours.get(*c).is_some_and(|s| s.contains_key(&jour)));
    json!({ "bouger": lit("active_kcal"), "butBouger": but(o.map(|o| o.bouger), 500.0), "exercice": lit("active_min"), "butExercice": but(o.map(|o| o.exercice), 30.0),
        "debout": lit("stand_hours"), "butDebout": but(o.map(|o| o.debout), 12.0), "connus": o.is_some(),
        "donnees": donnees })
}

pub fn aujourdhui() -> NaiveDate {
    if cfg!(debug_assertions) && let Some(d) = std::env::var("ENTREPOT_JOUR_ESSAI").ok().and_then(|d| d.parse().ok()) { return d; }
    Local::now().date_naive()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vue(cle: &str, f: impl Fn(u64) -> Option<f64>) -> (Vue, NaiveDate) {
        let auj: NaiveDate = "2026-12-23".parse().unwrap();
        let mut v = Vue::default();
        v.jours.insert(cle.into(), (0..200).filter_map(|i| Some((auj - Days::new(i), f(i)?))).collect());
        (v, auj)
    }

    #[test]
    fn courbes_de_chaque_periode() {
        let (v, auj) = vue("steps", |i| Some(1000.0 + i as f64));
        for (p, n) in [("jour", 1), ("semaine", 3), ("mois", 23), ("6mois", 26)] {
            let c = courbe(&v, &["steps".into()], p, auj, auj);
            assert_eq!(c["series"][0]["points"].as_array().unwrap().len(), n, "{p}");
        }
        let c = courbe(&v, &["steps".into(), "inconnue".into(), "weight".into()], "annee", auj, auj);
        assert_eq!(c["series"].as_array().unwrap().len(), 2);
        assert!(c["series"][1]["moyenne"].is_null());
        // Un 31 : le mois d'avant existe quand même
        courbe(&v, &["steps".into()], "mois", "2026-12-31".parse().unwrap(), auj);
    }

    #[test]
    fn tendance_vue_seulement_si_elle_est_nette() {
        let (v, auj) = vue("steps", |i| Some(if i < 29 { 9000.0 } else { 7000.0 }));
        let t = tendances(&v, auj);
        assert_eq!((t[0]["cle"].as_str(), t[0]["hausse"].as_bool(), t[0]["bien"].as_bool()), (Some("steps"), Some(true), Some(true)));
        let (v, auj) = vue("steps", |_| Some(8000.0));
        assert_eq!(tendances(&v, auj), json!([]));
        let (v, auj) = vue("steps", |i| (i < 5).then_some(8000.0));
        assert_eq!(tendances(&v, auj), json!([]), "trop peu de jours");
    }

    #[test]
    fn signe_inhabituel() {
        let (v, auj) = vue("hr_resting", |i| Some(if i == 0 { 70.0 } else { 54.0 + (i % 3) as f64 }));
        assert_eq!(signes(&v, auj)[0]["etat"], 1);
        let (v, auj) = vue("hr_resting", |i| Some(54.0 + (i % 3) as f64));
        assert_eq!(signes(&v, auj)[0]["etat"], 0);
    }

    #[test]
    fn textes() {
        let t = |c: &str, v: f64| texte(mesures::de(c).unwrap(), v);
        assert_eq!(t("sleep_total", 444.0), "7 h 24");
        assert_eq!(t("weight", 72.44), "72,4 kg");
        assert_eq!(t("distance", 5120.0), "5,1 km");
    }
}

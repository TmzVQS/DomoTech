//! Repas écrits dans Santé par une appli de l'iPhone (MyFitnessPal, Bevel, Yazio…) : par jour, par repas, par aliment.

use crate::sante::{Aliment, Vue};
use chrono::{Days, NaiveDate};
use entrepot::stats::Period;
use serde_json::{json, Value};
use std::collections::BTreeMap;

const MACROS: [&str; 6] = ["energy_in", "protein", "carbs", "fat", "fiber", "sugar"];

/// Nom du repas : celui de l'appli (souvent en anglais), sinon d'après l'heure.
fn moment(a: &Aliment) -> &'static str {
    let r = a.repas.to_lowercase();
    if ["snack", "collation", "goûter", "encas", "en-cas"].iter().any(|x| r.contains(x)) { return "Collations"; }
    if r.contains("breakfast") || (r.contains("petit") && r.contains("d")) { return "Petit déjeuner"; }
    if r.contains("lunch") || r.contains("déjeuner") || r.contains("dejeuner") { return "Déjeuner"; }
    if r.contains("dinner") || r.contains("supper") || r.contains("dîner") || r.contains("diner") { return "Dîner"; }
    match a.minute { 240..=659 => "Petit déjeuner", 690..=899 => "Déjeuner", 1110..=1380 => "Dîner", _ => "Collations" }
}
const MOMENTS: [&str; 4] = ["Petit déjeuner", "Déjeuner", "Collations", "Dîner"];

fn somme<'a>(l: impl Iterator<Item = &'a Aliment>) -> [f64; 6] {
    l.fold([0.0; 6], |mut t, a| { for (x, v) in t.iter_mut().zip([a.kcal, a.proteines, a.glucides, a.lipides, a.fibres, a.sucres]) { *x += v; } t })
}
fn macros(t: [f64; 6]) -> Value { json!({ "kcal": t[0], "proteines": t[1], "glucides": t[2], "lipides": t[3], "fibres": t[4], "sucres": t[5] }) }

pub fn connus(v: &Vue) -> bool { v.jours.get("energy_in").is_some_and(|s| !s.is_empty()) || !v.repas.is_empty() }

pub fn bilan(v: &Vue, p: Period, jour: NaiveDate, auj: NaiveDate) -> Value {
    if !connus(v) { return json!({ "etat": "vide" }); }
    let (du, au) = p.range(jour);
    // Les totaux de Santé (sans doublon entre deux applis) font foi ; les aliments servent au détail
    let total = |d: &NaiveDate| -> Option<[f64; 6]> {
        let mut t = [0.0; 6];
        for (x, k) in t.iter_mut().zip(MACROS) { *x = v.jours.get(k).and_then(|s| s.get(d)).copied().unwrap_or(0.0); }
        // Total absent de Santé (ou pas encore calculé) : la somme des aliments
        if let Some(l) = v.repas.get(d) { for (x, y) in t.iter_mut().zip(somme(l.iter())) { if *x <= 0.0 { *x = y; } } }
        (t[0] > 0.0).then_some(t)
    };
    let moyenne = |du: NaiveDate, au: NaiveDate| -> (usize, [f64; 6]) {
        // Aujourd'hui n'est pas fini : il ne compte que s'il est seul
        let l: Vec<[f64; 6]> = du.iter_days().take_while(|d| *d <= au).filter(|d| p == Period::Day || *d < auj).filter_map(|d| total(&d)).collect();
        let mut m = [0.0; 6];
        for t in &l { for (x, y) in m.iter_mut().zip(t) { *x += y / l.len() as f64; } }
        (l.len(), m)
    };
    let (n, m) = moyenne(du, au);
    let (pdu, pau) = p.range(p.shift(jour, -1));
    let (na, ma) = moyenne(pdu, pau);
    // Barres : un jour, ou la moyenne d'un mois
    let mut barres = vec![];
    let (bdu, bau) = if p == Period::Day { (jour - Days::new(6), jour) } else { (du, au) };
    let mut d = bdu;
    while d <= bau {
        let (t, suite) = if p == Period::Year { let s = d + chrono::Months::new(1); let (n, t) = moyenne(d, s - Days::new(1)); ((n > 0).then_some(t), s) } else { (total(&d), d + Days::new(1)) };
        let depense = if p == Period::Year { None } else { v.jours.get("total_kcal").and_then(|s| s.get(&d)).copied() };
        barres.push(json!({ "date": d, "total": t.map(macros), "depense": depense }));
        d = suite;
    }
    let aliments: Vec<(&NaiveDate, &Aliment)> = v.repas.range(du..=au).flat_map(|(d, l)| l.iter().map(move |a| (d, a))).collect();
    let kcal: f64 = aliments.iter().map(|a| a.1.kcal).sum();
    let repas: Vec<Value> = MOMENTS.iter().filter_map(|r| {
        let l: Vec<&Aliment> = aliments.iter().map(|a| a.1).filter(|a| moment(a) == *r).collect();
        if l.is_empty() { return None; }
        let jours = aliments.iter().filter(|a| moment(a.1) == *r).map(|a| a.0).collect::<std::collections::BTreeSet<_>>().len();
        let t = somme(l.iter().copied());
        // Un seul jour : ses aliments, un par un
        let detail: Vec<Value> = if p == Period::Day { l.iter().map(|a| json!({ "nom": a.nom, "minute": a.minute, "source": a.source, "total": macros(somme(std::iter::once(*a))) })).collect() } else { vec![] };
        Some(json!({ "nom": r, "part": if kcal > 0.0 { t[0] / kcal } else { 0.0 }, "total": macros(t.map(|x| x / jours as f64)), "jours": jours, "aliments": detail }))
    }).collect();
    let mut top: BTreeMap<&str, (usize, f64)> = BTreeMap::new();
    for (_, a) in aliments.iter().filter(|a| !a.1.nom.is_empty()) { let e = top.entry(&a.nom).or_default(); e.0 += 1; e.1 += a.kcal; }
    let mut top: Vec<_> = top.into_iter().collect();
    top.sort_by(|a, b| b.1.1.total_cmp(&a.1.1));
    let sources: std::collections::BTreeSet<&str> = aliments.iter().map(|a| a.1.source.as_str()).filter(|s| !s.is_empty()).collect();
    let poids = v.jours.get("weight").and_then(|s| s.range(..=au).next_back()).map(|x| *x.1).filter(|w| *w > 30.0);
    json!({ "etat": "pret", "titre": p.title(du, au), "precedent": p.previous_label(), "du": du, "au": au, "dernier": au >= auj, "jours": n, "moyenne": macros(m), "avant": (na > 0).then(|| macros(ma)),
        "barres": barres, "repas": repas, "aliments": top.iter().take(12).map(|(n, x)| json!({ "nom": n, "fois": x.0, "kcal": x.1 })).collect::<Vec<_>>(), "sources": sources,
        "proteinesKg": poids.filter(|_| n > 0 && m[1] > 0.0).map(|w| m[1] / w) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repas_d_une_appli() {
        let auj = NaiveDate::from_ymd_opt(2026, 12, 26).unwrap();
        let hier = auj - Days::new(1);
        let a = |minute, repas: &str, nom: &str, kcal| Aliment { minute, repas: repas.into(), nom: nom.into(), kcal, proteines: 10.0, source: "MyFitnessPal".into(), ..Default::default() };
        let mut v = Vue::default();
        assert_eq!(bilan(&v, Period::Day, hier, auj)["etat"], "vide");
        v.repas.insert(hier, vec![a(480, "Breakfast", "Avoine", 400.0), a(1200, "", "Saumon", 600.0), a(960, "Snack", "Pomme", 80.0)]);
        v.repas.insert(auj, vec![a(490, "", "Avoine", 400.0)]);
        // Total de Santé : fait foi (deux applis qui notent le même repas)
        v.jours.entry("energy_in".into()).or_default().insert(hier, 1000.0);
        let r = bilan(&v, Period::Day, hier, auj);
        assert_eq!(r["repas"].as_array().unwrap().iter().map(|x| x["nom"].as_str().unwrap()).collect::<Vec<_>>(), ["Petit déjeuner", "Collations", "Dîner"]);
        assert_eq!((r["moyenne"]["kcal"].as_f64(), r["repas"][2]["aliments"][0]["nom"].as_str()), (Some(1000.0), Some("Saumon")));
        // La semaine ne compte pas la journée en cours
        let r = bilan(&v, Period::Week, auj, auj);
        assert_eq!((r["jours"].as_u64(), r["moyenne"]["kcal"].as_f64(), r["barres"].as_array().unwrap().len()), (Some(1), Some(1000.0), 7));
        assert_eq!(r["aliments"][0]["nom"], "Avoine");
    }
}

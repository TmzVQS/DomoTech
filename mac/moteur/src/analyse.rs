//! Analyses : où en est la personne (récupération, sommeil, charge, énergie), ce qui a changé cette semaine, et les liens
//! entre ses habitudes et ses mesures.
//!
//! Règles : chacun est comparé à sa propre habitude, jamais à une moyenne générale ; rien n'est affiché sans assez de jours ;
//! un lien n'est montré que s'il résiste à un test statistique corrigé du nombre de liens essayés (Benjamini-Hochberg), et
//! il est toujours présenté comme un constat, pas comme une cause.

use crate::mesures::{self, M};
use crate::sante::{Seance, Vue};
use crate::sport::quand;
use crate::tableau::texte;
use chrono::{Datelike, Days, NaiveDate, Timelike};
use entrepot::stats::{num, nutrifood};
use serde_json::{json, Value};
use std::collections::BTreeMap;

type Serie = BTreeMap<NaiveDate, f64>;

fn moyenne(l: &[f64]) -> Option<f64> { (!l.is_empty()).then(|| l.iter().sum::<f64>() / l.len() as f64) }
fn ecart_type(l: &[f64]) -> f64 {
    if l.len() < 2 { return 0.0; }
    let m = moyenne(l).unwrap();
    (l.iter().map(|x| (x - m).powi(2)).sum::<f64>() / (l.len() - 1) as f64).sqrt()
}
fn plage(s: &Serie, du: NaiveDate, au: NaiveDate) -> Vec<f64> { if du > au { vec![] } else { s.range(du..=au).map(|x| *x.1).collect() } }

/// Mesures par jour, plus celles qu'on déduit : charge du jour, heure du coucher, heure du dernier repas ; et les repas de
/// NutriFood les jours où Santé n'en a pas.
pub fn series(v: &Vue, nutri: Option<&nutrifood::Data>) -> BTreeMap<String, Serie> {
    let mut j = v.jours.clone();
    if let Some(n) = nutri {
        let mut par_jour: BTreeMap<NaiveDate, [f64; 5]> = BTreeMap::new();
        for e in &n.entries {
            let t = par_jour.entry(e.day).or_default();
            for (i, x) in [e.values.kcal, e.values.proteins, e.values.carbs, e.values.fat, e.values.fiber].into_iter().enumerate() { t[i] += x.unwrap_or(0.0); }
        }
        let connus: Vec<NaiveDate> = j.get("energy_in").map(|s| s.keys().copied().collect()).unwrap_or_default();
        for (d, t) in par_jour.into_iter().filter(|x| x.1[0] > 0.0 && connus.binary_search(&x.0).is_err()) {
            for (k, x) in ["energy_in", "protein", "carbs", "fat", "fiber"].into_iter().zip(t) { if x > 0.0 { j.entry(k.into()).or_default().entry(d).or_insert(x); } }
        }
    }
    let charge = j.entry("charge".into()).or_default();
    let (repos, max) = (v.jours.get("hr_resting").and_then(|s| moyenne(&s.values().rev().take(30).copied().collect::<Vec<_>>())).unwrap_or(60.0), crate::sport::pouls_max(v));
    for s in &v.seances { *charge.entry(quand(s.debut).date_naive()).or_default() += effort(s, repos, max); }
    // Coucher : minutes par rapport à minuit (négatif : avant minuit), rangé au jour du réveil
    for (d, n) in &v.nuits {
        let Some(t) = n.phases.iter().filter(|p| p.2 <= 3).map(|p| p.0).min() else { continue };
        let h = quand(t * 1000);
        let m = (h.date_naive() - *d).num_minutes() as f64 + (h.hour() * 60 + h.minute()) as f64;
        if (-420.0..=300.0).contains(&m) { j.entry("coucher".into()).or_default().insert(*d, m); }
    }
    for (d, l) in &v.repas {
        if let Some(m) = l.iter().filter(|a| a.kcal >= 100.0).map(|a| a.minute).max().filter(|m| *m >= 17 * 60) { j.entry("diner".into()).or_default().insert(*d, m as f64); }
    }
    j
}

/// Charge d'une séance (TRIMP de Banister) : durée × intensité au pouls ; sans pouls, une intensité habituelle du sport.
pub fn effort(s: &Seance, repos: f64, max: f64) -> f64 {
    let min = ((s.fin - s.debut) as f64 / 60_000.0).clamp(0.0, 1440.0);
    let i = match s.fc_moy {
        Some(f) if f > repos && max > repos + 20.0 => ((f - repos) / (max - repos)).clamp(0.0, 1.0),
        _ => match s.sport.as_str() { "walking" | "yoga" | "pilates" => 0.3, "hiking" | "strength" | "weightlifting" | "badminton" => 0.45, "running" | "trail" | "hiit" | "boxing" | "football" | "basketball" => 0.7, _ => 0.55 },
    };
    min * i * 0.64 * (1.92 * i).exp()
}

// ---------- Où j'en suis ----------

/// Mot et teinte (2 bien, 1 moyen, 0 bas) d'un score sur 100.
fn mot(score: f64, mots: [&str; 3]) -> (String, i32) { if score >= 67.0 { (mots[0].into(), 2) } else if score >= 34.0 { (mots[1].into(), 1) } else { (mots[2].into(), 0) } }

fn recuperation(j: &BTreeMap<String, Serie>, auj: NaiveDate) -> Value {
    // (mesure, nom, sens, poids) ; 0 : seule une hausse nette compte (fièvre, maladie)
    let criteres = [(if j.contains_key("hrv_sdnn") { "hrv_sdnn" } else { "hrv" }, "Variabilité cardiaque", 1.0, 0.4), ("hr_resting", "Pouls au repos", -1.0, 0.3), ("sleep_total", "Sommeil", 1.0, 0.2), ("resp_rate", "Respiration", 0.0, 0.05), ("skin_temp", "Température", 0.0, 0.05)];
    let (mut total, mut poids, mut facteurs) = (0.0, 0.0, vec![]);
    for (cle, nom, sens, p) in criteres {
        let (Some(m), Some(s)) = (mesures::de(cle), j.get(cle)) else { continue };
        let Some((d, x)) = s.range(auj - Days::new(1)..=auj).next_back() else { continue };
        let base = plage(s, *d - Days::new(60), *d - Days::new(1));
        if base.len() < 14 { continue; }
        let (moy, e) = (moyenne(&base).unwrap(), ecart_type(&base).max(1e-6));
        let z = ((x - moy) / e).clamp(-3.0, 3.0);
        let effet = if sens == 0.0 { -(z - 1.0).max(0.0) } else { z * sens };
        total += effet * p;
        poids += p;
        facteurs.push(json!({ "cle": cle, "nom": nom, "texte": texte(m, *x), "habitude": texte(m, moy), "effet": if effet > 0.5 { 1 } else if effet < -0.5 { -1 } else { 0 } }));
    }
    // Au moins le pouls au repos ou la VFC : le sommeil seul ne dit rien de la récupération
    if poids < 0.3 || !facteurs.iter().any(|f| f["cle"] != "sleep_total" && f["cle"] != "resp_rate" && f["cle"] != "skin_temp") { return Value::Null; }
    let score = (60.0 + 22.0 * total / poids).clamp(1.0, 99.0).round();
    let (m, t) = mot(score, ["Bonne", "Moyenne", "Faible"]);
    let conseil = match t { 2 => "Votre corps a bien récupéré par rapport à votre habitude.", 1 => "Une journée dans vos eaux habituelles.", _ => "En dessous de votre habitude : une journée plus calme peut aider." };
    json!({ "score": score, "mot": m, "teinte": t, "conseil": conseil, "facteurs": facteurs })
}

fn sommeil(j: &BTreeMap<String, Serie>, auj: NaiveDate) -> Value {
    let Some(s) = j.get("sleep_total") else { return Value::Null };
    let l = plage(s, auj - Days::new(6), auj);
    if l.len() < 3 { return Value::Null; }
    let moy = moyenne(&l).unwrap();
    const BESOIN: f64 = 7.0 * 60.0;
    let duree = ((moy - 240.0) / (450.0 - 240.0)).clamp(0.0, 1.0);
    let dette: f64 = l.iter().map(|x| (BESOIN - x).max(0.0)).sum();
    let couchers = j.get("coucher").map(|s| plage(s, auj - Days::new(13), auj)).unwrap_or_default();
    let irregularite = (couchers.len() >= 5).then(|| ecart_type(&couchers));
    let efficacite = j.get("sleep_efficiency").and_then(|s| moyenne(&plage(s, auj - Days::new(6), auj)));
    let mut notes = vec![(duree, 0.6)];
    if let Some(i) = irregularite { notes.push(((1.0 - (i - 20.0) / 80.0).clamp(0.0, 1.0), 0.25)); }
    if let Some(e) = efficacite { notes.push((((e - 75.0) / 17.0).clamp(0.0, 1.0), 0.15)); }
    let score = (100.0 * notes.iter().map(|n| n.0 * n.1).sum::<f64>() / notes.iter().map(|n| n.1).sum::<f64>()).round();
    // Une bonne régularité ne compense pas des nuits trop courtes
    let score = if dette >= 120.0 { score.min(66.0) } else { score };
    let (m, t) = mot(score, ["Bon", "Moyen", "Insuffisant"]);
    let h = mesures::de("sleep_total").unwrap();
    let mut f = vec![json!({ "nom": "Durée moyenne", "texte": texte(h, moy), "effet": if moy >= BESOIN { 1 } else { -1 } })];
    if dette >= 30.0 { f.push(json!({ "nom": "Manque sur 7 nuits", "texte": texte(h, dette), "effet": -1 })); }
    if let Some(i) = irregularite { f.push(json!({ "nom": "Heure du coucher", "texte": format!("± {} min", i.round()), "effet": if i <= 45.0 { 1 } else if i > 75.0 { -1 } else { 0 } })); }
    if let Some(e) = efficacite { f.push(json!({ "nom": "Efficacité", "texte": format!("{} %", e.round()), "effet": if e >= 88.0 { 1 } else if e < 80.0 { -1 } else { 0 } })); }
    let conseil = if dette >= 120.0 { "Il manque du sommeil cette semaine, au regard des 7 h conseillées aux adultes." }
        else if irregularite.is_some_and(|i| i > 75.0) { "Vos heures de coucher varient beaucoup : la régularité compte autant que la durée." }
        else { "Moyenne des 7 dernières nuits, avec au moins 7 h conseillées aux adultes." };
    json!({ "score": score, "mot": m, "teinte": t, "conseil": conseil, "facteurs": f })
}

fn charge(j: &BTreeMap<String, Serie>, auj: NaiveDate) -> Value {
    let Some(s) = j.get("charge").filter(|s| !s.is_empty()) else { return Value::Null };
    let premier = *s.keys().next().unwrap();
    let somme = |d: NaiveDate, n: u64| plage(s, d - Days::new(n - 1), d).iter().sum::<f64>();
    let (sem, hab) = (somme(auj, 7), somme(auj, 28) / 4.0);
    if (auj - premier).num_days() < 28 || (sem < 1.0 && hab < 1.0) { return Value::Null; }
    let serie: Vec<Value> = (0..90u64).rev().map(|i| auj - Days::new(i)).map(|d| json!({ "date": d, "semaine": somme(d, 7), "habitude": somme(d, 28) / 4.0 })).collect();
    let ratio = (hab >= 20.0).then(|| sem / hab);
    let (m, t, conseil) = match ratio {
        None => ("Légère", 1, "Peu de séances ces quatre dernières semaines."),
        Some(r) if r < 0.8 => ("En baisse", 1, "Moins que vos quatre dernières semaines : repos, ou reprise à prévoir."),
        Some(r) if r <= 1.3 => ("Équilibrée", 2, "Dans la continuité de vos quatre dernières semaines."),
        Some(r) if r <= 1.5 => ("En hausse", 1, "Un peu plus que d'habitude : gardez des jours faciles."),
        _ => ("Forte hausse", 0, "Nettement plus que d'habitude : augmenter plus doucement est plus prudent."),
    };
    json!({ "score": ratio.map(|r| (r * 100.0).round()), "mot": m, "teinte": t, "conseil": conseil, "serie": serie, "facteurs": [
        json!({ "nom": "7 derniers jours", "texte": num(sem, 0), "effet": 0 }), json!({ "nom": "Semaine habituelle", "texte": num(hab, 0), "effet": 0 })] })
}

/// Pente par semaine (droite des moindres carrés).
fn pente(s: &Serie, du: NaiveDate, au: NaiveDate) -> Option<f64> {
    let p: Vec<(f64, f64)> = s.range(du..=au).map(|(d, v)| ((*d - du).num_days() as f64, *v)).collect();
    if p.len() < 4 || p.last()?.0 - p[0].0 < 14.0 { return None; }
    let n = p.len() as f64;
    let (mx, my) = (p.iter().map(|x| x.0).sum::<f64>() / n, p.iter().map(|x| x.1).sum::<f64>() / n);
    let v = p.iter().map(|x| (x.0 - mx).powi(2)).sum::<f64>();
    (v > 0.0).then(|| p.iter().map(|x| (x.0 - mx) * (x.1 - my)).sum::<f64>() / v * 7.0)
}

fn energie(j: &BTreeMap<String, Serie>, auj: NaiveDate) -> Value {
    let hier = auj - Days::new(1);
    let du = hier - Days::new(27);
    let vide = Serie::new();
    let lit = |k: &str| j.get(k).unwrap_or(&vide);
    // Un jour noté à moitié fausserait tout : au moins 800 kcal
    let jours: Vec<(f64, Option<f64>)> = lit("energy_in").range(du..=hier).filter(|x| *x.1 >= 800.0).map(|(d, v)| (*v, lit("total_kcal").get(d).copied().filter(|t| *t > 800.0))).collect();
    let poids = pente(lit("weight"), du, auj);
    let dernier = lit("weight").iter().next_back().map(|x| *x.1);
    if jours.len() < 7 { return if let Some(p) = poids { json!({ "poidsSemaine": p, "jours": jours.len() }) } else { Value::Null }; }
    let apports = moyenne(&jours.iter().map(|x| x.0).collect::<Vec<_>>()).unwrap();
    let couples: Vec<(f64, f64)> = jours.iter().filter_map(|x| Some((x.0, x.1?))).collect();
    let depenses = (couples.len() >= 7).then(|| moyenne(&couples.iter().map(|x| x.1).collect::<Vec<_>>()).unwrap());
    let solde = depenses.map(|_| moyenne(&couples.iter().map(|x| x.0 - x.1).collect::<Vec<_>>()).unwrap());
    let prevu = solde.map(|s| s * 7.0 / 7700.0);
    let prot = moyenne(&plage(lit("protein"), du, hier));
    let signe = |v: f64, d: usize| format!("{}{}", if v > 0.0 { "+" } else if v < 0.0 { "−" } else { "" }, num(v.abs(), d));
    let dit = match (solde, poids, prevu) {
        (Some(s), Some(p), Some(q)) if (p - q).abs() <= 0.25 => format!("Le solde de {} kcal par jour correspond à votre poids ({} kg par semaine).", signe(s.round(), 0), signe(p, 2)),
        (Some(_), Some(p), Some(q)) if p > q => format!("Votre poids ({} kg par semaine) baisse moins, ou monte plus, que le solde ne le laisse penser ({} kg) : des repas non notés, ou une dépense surestimée par la montre.", signe(p, 2), signe(q, 2)),
        (Some(_), Some(p), Some(q)) => format!("Votre poids ({} kg par semaine) baisse plus, ou monte moins, que le solde ne le laisse penser ({} kg) : la dépense est sans doute sous-estimée, ou des jours sont comptés en trop.", signe(p, 2), signe(q, 2)),
        (Some(s), None, _) => format!("Solde moyen de {} kcal par jour. Pesez-vous de temps en temps pour le vérifier.", signe(s.round(), 0)),
        _ => "La dépense totale du jour manque pour calculer un solde.".into(),
    };
    json!({ "apports": apports, "depenses": depenses, "solde": solde, "poidsSemaine": poids, "poidsPrevu": prevu, "jours": jours.len(),
        "proteinesKg": prot.zip(dernier).filter(|x| x.1 > 30.0).map(|(p, w)| p / w), "texte": dit })
}

// ---------- Ce qui a changé ----------

const FAITS: &[&str] = &["sleep_total", "sleep_deep", "hr_resting", "hrv_sdnn", "steps", "active_min", "active_kcal", "distance", "floors", "energy_in", "protein", "fiber", "sugar", "alcohol", "caffeine", "hydration", "weight", "daylight", "mood", "walk_speed", "vo2max", "headphone_noise"];

/// Les 7 derniers jours complets contre les 8 semaines d'avant, quand l'écart dépasse la variation normale d'une semaine à l'autre.
fn faits(j: &BTreeMap<String, Serie>, auj: NaiveDate) -> Vec<Value> {
    let hier = auj - Days::new(1);
    let mut out: Vec<(f64, Value)> = FAITS.iter().filter_map(|cle| {
        let (m, s) = (mesures::de(cle)?, j.get(*cle)?);
        let fin = if m.cumul { hier } else { auj };
        let r = plage(s, fin - Days::new(6), fin);
        let semaines: Vec<f64> = (1..=8u64).filter_map(|i| { let f = fin - Days::new(7 * i); let l = plage(s, f - Days::new(6), f); if l.len() >= if *cle == "weight" { 1 } else { 3 } { moyenne(&l) } else { None } }).collect();
        if semaines.len() < 4 || r.len() < if *cle == "weight" || *cle == "vo2max" { 1 } else { 4 } { return None; }
        let (x, moy, e) = (moyenne(&r)?, moyenne(&semaines)?, ecart_type(&semaines));
        if moy.abs() < 1e-9 { return None; }
        let (z, rel) = ((x - moy) / e.max(moy.abs() * 0.01), x / moy - 1.0);
        if z.abs() < 1.8 || rel.abs() < if *cle == "weight" { 0.007 } else { 0.03 } || texte(m, x) == texte(m, moy) { return None; }
        Some((z.abs().min(6.0), json!({ "cle": cle, "famille": m.famille, "nom": m.nom, "hausse": rel > 0.0, "evolution": rel, "bien": if m.sens == 0 { Value::Null } else { json!((rel > 0.0) == (m.sens > 0)) },
            "texte": format!("{} par jour en moyenne cette semaine, contre {} les huit semaines d'avant.", texte(m, x), texte(m, moy)).replace(" par jour en moyenne", if m.cumul { " par jour" } else { " en moyenne" }) })))
    }).collect();
    out.sort_by(|a, b| b.0.total_cmp(&a.0));
    out.into_iter().take(6).map(|x| x.1).collect()
}

// ---------- Liens ----------

/// Mesures déduites, absentes de la table.
fn mesure(cle: &str) -> Option<(String, Box<dyn Fn(f64) -> String>)> {
    let heure = |x: f64| { let t = (x.round() as i64).rem_euclid(1440); format!("{} h {:02}", t / 60, t % 60) };
    Some(match cle {
        "charge" => ("Charge d'entraînement".into(), Box::new(|x| num(x, 0))),
        "coucher" => ("Heure du coucher".into(), Box::new(heure)),
        "diner" => ("Heure du dernier repas".into(), Box::new(heure)),
        _ => { let m: &'static M = mesures::de(cle)?; (m.nom.to_string(), Box::new(move |x| texte(m, x))) }
    })
}

/// (habitude, effet, décalage en jours, début de phrase quand elle est haute, quand elle est basse). Une nuit est rangée au jour du
/// réveil : ce qu'on fait un jour agit donc sur la nuit du lendemain (décalage 1).
const LIENS: &[(&str, &str, u64, &str, &str)] = &[
    ("steps", "sleep_total", 1, "Après une journée très marchée", "après une journée peu marchée"),
    ("steps", "sleep_deep", 1, "Après une journée très marchée", "après une journée peu marchée"),
    ("active_min", "sleep_deep", 1, "Après une journée active", "après une journée calme"),
    ("charge", "hrv_sdnn", 1, "Le lendemain d'un gros entraînement", "sans gros entraînement la veille"),
    ("charge", "hr_resting", 1, "Le lendemain d'un gros entraînement", "sans gros entraînement la veille"),
    ("charge", "sleep_total", 1, "La nuit après un gros entraînement", "sans gros entraînement"),
    ("alcohol", "hrv_sdnn", 1, "Le lendemain d'un soir avec alcool", "sans alcool la veille"),
    ("alcohol", "hr_resting", 1, "Le lendemain d'un soir avec alcool", "sans alcool la veille"),
    ("alcohol", "sleep_deep", 1, "La nuit après avoir bu de l'alcool", "sans alcool"),
    ("caffeine", "sleep_total", 1, "Après une journée riche en caféine", "après une journée avec peu de caféine"),
    ("caffeine", "sleep_latency", 1, "Après une journée riche en caféine", "après une journée avec peu de caféine"),
    ("diner", "sleep_deep", 1, "Après un dîner tardif", "après un dîner plus tôt"),
    ("diner", "hr_resting", 1, "Après un dîner tardif", "après un dîner plus tôt"),
    ("energy_in", "sleep_total", 1, "Après une journée où vous mangez plus", "après une journée où vous mangez moins"),
    ("sugar", "sleep_deep", 1, "Après une journée très sucrée", "après une journée peu sucrée"),
    ("fiber", "sleep_deep", 1, "Après une journée riche en fibres", "après une journée pauvre en fibres"),
    ("daylight", "sleep_total", 1, "Après une journée passée dehors", "après une journée surtout à l'intérieur"),
    ("daylight", "mood", 0, "Les jours passés dehors", "les jours surtout à l'intérieur"),
    ("coucher", "sleep_total", 0, "En vous couchant tard", "en vous couchant tôt"),
    ("coucher", "hrv_sdnn", 0, "En vous couchant tard", "en vous couchant tôt"),
    ("coucher", "hr_resting", 0, "En vous couchant tard", "en vous couchant tôt"),
    ("sleep_total", "steps", 0, "Après une longue nuit", "après une nuit courte"),
    ("sleep_total", "active_min", 0, "Après une longue nuit", "après une nuit courte"),
    ("sleep_total", "hrv_sdnn", 0, "Après une longue nuit", "après une nuit courte"),
    ("sleep_total", "hr_resting", 0, "Après une longue nuit", "après une nuit courte"),
    ("sleep_total", "energy_in", 0, "Après une longue nuit", "après une nuit courte"),
    ("sleep_total", "sugar", 0, "Après une longue nuit", "après une nuit courte"),
    ("sleep_total", "mood", 0, "Après une longue nuit", "après une nuit courte"),
    ("steps", "mood", 0, "Les jours très marchés", "les jours peu marchés"),
    ("active_kcal", "energy_in", 0, "Les jours où vous dépensez plus", "les jours où vous dépensez moins"),
    ("mindful_min", "mood", 0, "Les jours avec pleine conscience", "les jours sans"),
];

fn rangs(l: &[f64]) -> Vec<f64> {
    let mut i: Vec<usize> = (0..l.len()).collect();
    i.sort_by(|a, b| l[*a].total_cmp(&l[*b]));
    let mut r = vec![0.0; l.len()];
    let mut k = 0;
    while k < i.len() {
        let mut f = k;
        while f + 1 < i.len() && l[i[f + 1]] == l[i[k]] { f += 1; }
        for &x in &i[k..=f] { r[x] = (k + f) as f64 / 2.0; }
        k = f + 1;
    }
    r
}

fn pearson(a: &[f64], b: &[f64]) -> f64 {
    let (ma, mb) = (moyenne(a).unwrap_or(0.0), moyenne(b).unwrap_or(0.0));
    let (mut n, mut va, mut vb) = (0.0, 0.0, 0.0);
    for (x, y) in a.iter().zip(b) { n += (x - ma) * (y - mb); va += (x - ma).powi(2); vb += (y - mb).powi(2); }
    if va * vb <= 0.0 { 0.0 } else { n / (va * vb).sqrt() }
}

/// Probabilité d'une corrélation au moins aussi forte par hasard (transformation de Fisher).
fn hasard(r: f64, n: f64) -> f64 {
    if n < 6.0 { return 1.0; }
    let z = r.clamp(-0.999, 0.999).atanh().abs() * ((n - 3.0) / 1.06).sqrt() / std::f64::consts::SQRT_2;
    // erfc (Abramowitz et Stegun 7.1.26)
    let t = 1.0 / (1.0 + 0.3275911 * z);
    ((((1.061405429 * t - 1.453152027) * t + 1.421413741) * t - 0.284496736) * t + 0.254829592) * t * (-z * z).exp()
}

/// Écart à la moyenne des deux semaines autour : une saison ou une perte de poids ne crée pas de faux lien.
fn sans_tendance(s: &Serie) -> Serie { s.iter().map(|(d, v)| (*d, v - moyenne(&plage(s, *d - Days::new(14), *d + Days::new(14))).unwrap())).collect() }

pub fn liens(j: &BTreeMap<String, Serie>, auj: NaiveDate) -> Vec<Value> {
    struct L { p: f64, r: f64, v: Value }
    let du = auj - Days::new(270);
    let mut plats: BTreeMap<&str, Serie> = BTreeMap::new();
    let recente = |k: &str| -> Option<Serie> {
        // Aujourd'hui n'est pas fini
        let mut s: Serie = j.get(k)?.range(du..auj).map(|(d, v)| (*d, *v)).collect();
        // Pas d'alcool, de séance ou de caféine notés un jour suivi : c'est zéro, pas une absence
        let temoin = match k { "alcohol" | "caffeine" => Some("energy_in"), "charge" | "mindful_min" => Some("steps"), _ => None };
        if let Some(t) = temoin.and_then(|t| j.get(t)) { for d in t.range(du..auj).map(|x| *x.0) { s.entry(d).or_insert(0.0); } }
        Some(s)
    };
    let mut l: Vec<L> = vec![];
    let mut essais = 0usize;
    for &(a, b, dec, haut, bas) in LIENS {
        let (Some(sa), Some(sb)) = (recente(a), recente(b)) else { continue };
        for (k, s) in [(a, &sa), (b, &sb)] { plats.entry(k).or_insert_with(|| sans_tendance(s)); }
        let couples: Vec<(NaiveDate, f64, f64)> = sa.iter().filter_map(|(d, x)| Some((*d, *x, *sb.get(&(*d + Days::new(dec)))?))).collect();
        if couples.len() < 40 { continue; }
        essais += 1;
        let (pa, pb) = (&plats[a], &plats[b]);
        let (x, y): (Vec<f64>, Vec<f64>) = couples.iter().map(|c| (pa[&c.0], pb[&(c.0 + Days::new(dec))])).unzip();
        let r = pearson(&rangs(&x), &rangs(&y));
        // Des jours voisins se ressemblent : ils ne comptent pas comme autant de preuves séparées
        let auto = |l: &[f64]| pearson(&l[1..], &l[..l.len() - 1]).max(0.0);
        let k = auto(&x) * auto(&y);
        let n = couples.len() as f64 * (1.0 - k) / (1.0 + k);
        // Tiers haut contre tiers bas ; « avec » contre « sans » quand c'est souvent zéro
        let mut t: Vec<f64> = couples.iter().map(|c| c.1).collect();
        t.sort_by(f64::total_cmp);
        let zeros = t.iter().filter(|x| **x == 0.0).count() * 3 >= t.len();
        let (sb_, sh) = if zeros { (0.0, f64::MIN_POSITIVE) } else { (t[t.len() / 3], t[t.len() * 2 / 3]) };
        let (h, z): (Vec<f64>, Vec<f64>) = (couples.iter().filter(|c| c.1 >= sh).map(|c| c.2).collect(), couples.iter().filter(|c| c.1 <= sb_).map(|c| c.2).collect());
        if h.len() < 10 || z.len() < 10 || sh <= sb_ { continue; }
        let (mh, mz) = (moyenne(&h).unwrap(), moyenne(&z).unwrap());
        let (Some((na, ta)), Some((nb, tb))) = (mesure(a), mesure(b)) else { continue };
        if (mh - mz) * r <= 0.0 || tb(mh) == tb(mz) { continue; }
        let m = mesures::de(b).unwrap();
        l.push(L { p: hasard(r, n), r, v: json!({
            "a": a, "b": b, "nomA": na, "nomB": nb, "famille": m.famille, "jours": couples.len(), "force": r,
            "titre": format!("{haut} : {} {}", nb.chars().next().map(|c| c.to_lowercase().to_string() + &nb[c.len_utf8()..]).unwrap_or_default(), if mh > mz { "en hausse" } else { "en baisse" }),
            "texte": format!("{haut}{} : {} en moyenne, contre {} {bas}{}.", if zeros { String::new() } else { format!(" ({} ou plus)", ta(sh)) }, tb(mh), tb(mz), if zeros { String::new() } else { format!(" ({} ou moins)", ta(sb_)) }),
            "haut": m.affiche(mh), "bas": m.affiche(mz), "hautTexte": tb(mh), "basTexte": tb(mz), "bien": if m.sens == 0 { Value::Null } else { json!((mh > mz) == (m.sens > 0)) },
            "points": couples.iter().rev().take(200).map(|c| json!([if mesures::de(a).is_some() { mesures::de(a).unwrap().affiche(c.1) } else { c.1 }, m.affiche(c.2)])).collect::<Vec<_>>(),
        }) });
    }
    // Benjamini-Hochberg à 5 % : sur trente liens essayés, un ou deux « marcheraient » toujours par hasard
    l.sort_by(|a, b| a.p.total_cmp(&b.p));
    let garde = l.iter().enumerate().rposition(|(i, x)| x.p <= 0.05 * (i + 1) as f64 / essais.max(1) as f64).map_or(0, |i| i + 1);
    l.truncate(garde);
    l.retain(|x| x.r.abs() >= 0.15);
    l.sort_by(|a, b| b.r.abs().total_cmp(&a.r.abs()));
    l.into_iter().map(|x| x.v).collect()
}

/// Moyenne de chaque jour de la semaine, sur 12 semaines.
fn habitudes(j: &BTreeMap<String, Serie>, auj: NaiveDate) -> Vec<Value> {
    ["steps", "sleep_total", "active_min", "energy_in"].iter().filter_map(|k| {
        let (m, s) = (mesures::de(k)?, j.get(*k)?);
        let mut l: [Vec<f64>; 7] = Default::default();
        for (d, v) in s.range(auj - Days::new(84)..auj) { l[d.weekday().num_days_from_monday() as usize].push(*v); }
        if l.iter().any(|x| x.len() < 4) { return None; }
        let moy: Vec<f64> = l.iter().map(|x| moyenne(x).unwrap()).collect();
        let (h, b) = (moy.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1))?, moy.iter().enumerate().min_by(|a, b| a.1.total_cmp(b.1))?);
        const N: [&str; 7] = ["lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi", "dimanche"];
        Some(json!({ "cle": k, "nom": m.nom, "famille": m.famille, "unite": m.unite, "valeurs": moy.iter().map(|v| m.affiche(*v)).collect::<Vec<_>>(), "textes": moy.iter().map(|v| texte(m, *v)).collect::<Vec<_>>(),
            "texte": format!("Le plus le {} ({}), le moins le {} ({}).", N[h.0], texte(m, *h.1), N[b.0], texte(m, *b.1)) }))
    }).collect()
}

pub fn bilan(v: &Vue, nutri: Option<&nutrifood::Data>, auj: NaiveDate) -> Value {
    let j = series(v, nutri);
    json!({ "recuperation": recuperation(&j, auj), "sommeil": sommeil(&j, auj), "charge": charge(&j, auj), "energie": energie(&j, auj),
        "faits": faits(&j, auj), "liens": liens(&j, auj), "habitudes": habitudes(&j, auj) })
}

#[cfg(test)]
mod tests {
    use super::*;

    struct H(u64);
    impl H { fn n(&mut self) -> f64 { self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); ((self.0 >> 33) as f64) / (1u64 << 31) as f64 } }

    fn jours(n: u64) -> (NaiveDate, Vec<NaiveDate>) { let a = NaiveDate::from_ymd_opt(2026, 12, 26).unwrap(); (a, (0..n).rev().map(|i| a - Days::new(i)).collect()) }

    #[test]
    fn lien_vrai_trouve_et_hasard_ecarte() {
        let (auj, l) = jours(200);
        // Beaucoup de séries sans aucun rapport : presque jamais de lien inventé
        let mut inventes = 0;
        for graine in 1..=40u64 {
            let mut h = H(graine * 7919);
            let mut j: BTreeMap<String, Serie> = BTreeMap::new();
            for k in ["steps", "sleep_total", "sleep_deep", "active_min", "hr_resting", "hrv_sdnn", "daylight", "energy_in", "sugar", "mood", "active_kcal", "fiber"] { j.insert(k.into(), l.iter().map(|d| (*d, 50.0 + 40.0 * h.n())).collect()); }
            inventes += liens(&j, auj).len();
        }
        assert!(inventes <= 6, "{inventes} liens inventés sur 40 essais");
        // Les nuits suivent les pas de la veille
        let mut h = H(3);
        let pas: Serie = l.iter().map(|d| (*d, 4000.0 + 9000.0 * h.n())).collect();
        let nuits: Serie = pas.iter().map(|(d, p)| (*d + Days::new(1), 380.0 + p / 200.0 + 40.0 * h.n())).collect();
        let r = liens(&BTreeMap::from([("steps".to_string(), pas), ("sleep_total".to_string(), nuits)]), auj);
        assert_eq!((r[0]["a"].as_str(), r[0]["b"].as_str(), r[0]["bien"].as_bool()), (Some("steps"), Some("sleep_total"), Some(true)));
        assert!(r[0]["texte"].as_str().unwrap().starts_with("Après une journée très marchée ("), "{}", r[0]["texte"]);
    }

    #[test]
    fn tendance_commune_n_est_pas_un_lien() {
        // Deux mesures qui montent ensemble au fil des mois, sans rapport d'un jour à l'autre
        let (auj, l) = jours(200);
        let mut h = H(11);
        let mut s = |b: f64| -> Serie { l.iter().enumerate().map(|(i, d)| (*d, b + i as f64 + 20.0 * h.n())).collect() };
        let j = BTreeMap::from([("steps".to_string(), s(5000.0)), ("sleep_total".to_string(), s(300.0))]);
        assert!(liens(&j, auj).is_empty());
    }

    #[test]
    fn scores_et_energie() {
        let (auj, l) = jours(80);
        let c = |v: f64| -> Serie { l.iter().enumerate().map(|(i, d)| (*d, v * (1.0 + 0.02 * (i % 3) as f64))).collect() };
        let mut j = BTreeMap::from([("hrv_sdnn".to_string(), c(50.0)), ("hr_resting".to_string(), c(55.0)), ("sleep_total".to_string(), c(450.0)), ("energy_in".to_string(), c(2000.0)), ("total_kcal".to_string(), c(2550.0)),
            ("weight".to_string(), l.iter().enumerate().map(|(i, d)| (*d, 80.0 - 0.5 / 7.0 * i as f64)).collect())]);
        assert!(recuperation(&j, auj)["score"].as_f64().unwrap() >= 40.0);
        // VFC effondrée et pouls en hausse : récupération faible
        j.get_mut("hrv_sdnn").unwrap().insert(auj, 30.0);
        j.get_mut("hr_resting").unwrap().insert(auj, 66.0);
        assert_eq!(recuperation(&j, auj)["mot"], "Faible");
        let e = energie(&j, auj);
        assert!((e["poidsSemaine"].as_f64().unwrap() + 0.5).abs() < 0.01 && e["solde"].as_f64().unwrap() < -500.0);
        assert!(e["texte"].as_str().unwrap().contains("correspond à"), "{}", e["texte"]);
        assert_eq!(sommeil(&j, auj)["mot"], "Bon");
        // Trop peu de jours : rien n'est affiché
        assert!(recuperation(&BTreeMap::from([("hr_resting".to_string(), Serie::from([(auj, 50.0)]))]), auj).is_null());
        assert!(charge(&j, auj).is_null());
    }

    #[test]
    fn charge_selon_le_pouls() {
        let s = |fc| Seance { fin: 3_600_000, fc_moy: fc, sport: "running".into(), ..Default::default() };
        assert!(effort(&s(Some(170.0)), 55.0, 190.0) > 2.0 * effort(&s(Some(120.0)), 55.0, 190.0));
        assert!(effort(&s(None), 55.0, 190.0) > 0.0);
    }
}

//! Statistiques NutriFood, lues dans une sauvegarde `nutrifood-sauvegarde` (mêmes calculs que l'appli).

use super::*;
use std::collections::{BTreeMap, HashMap, HashSet};

const MEALS: [&str; 4] = ["Petit-déjeuner", "Déjeuner", "Dîner", "Collations"];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Nutrients {
    pub kcal: Option<f64>,
    pub proteins: Option<f64>,
    pub carbs: Option<f64>,
    pub sugars: Option<f64>,
    pub fat: Option<f64>,
    pub saturated: Option<f64>,
    pub fiber: Option<f64>,
    pub salt: Option<f64>,
}

fn add(a: Option<f64>, b: Option<f64>) -> Option<f64> {
    match (a, b) {
        (None, None) => None,
        _ => Some(a.unwrap_or(0.0) + b.unwrap_or(0.0)),
    }
}

impl Nutrients {
    fn plus(&self, o: &Nutrients) -> Nutrients {
        Nutrients {
            kcal: add(self.kcal, o.kcal),
            proteins: add(self.proteins, o.proteins),
            carbs: add(self.carbs, o.carbs),
            sugars: add(self.sugars, o.sugars),
            fat: add(self.fat, o.fat),
            saturated: add(self.saturated, o.saturated),
            fiber: add(self.fiber, o.fiber),
            salt: add(self.salt, o.salt),
        }
    }

    fn from_json(v: &serde_json::Value) -> Nutrients {
        let g = |k: &str| v.get(k).and_then(|x| x.as_f64());
        Nutrients { kcal: g("kcal"), proteins: g("p"), carbs: g("g"), sugars: g("s"), fat: g("l"), saturated: g("ags"), fiber: g("f"), salt: g("sel") }
    }
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub day: NaiveDate,
    pub meal: usize,
    pub name: String,
    pub values: Nutrients,
    pub recipe: bool,
}

#[derive(Clone, Debug)]
pub struct Goals {
    pub kcal: f64,
    pub proteins: f64,
    pub carbs: f64,
    pub fat: f64,
}

#[derive(Clone, Debug)]
pub struct Data {
    pub entries: Vec<Entry>,
    pub weights: Vec<(NaiveDate, f64)>,
    pub goals: Goals,
    pub created: String,
}

/// « Tajine (×2) » → « Tajine »
fn food_name(name: &str) -> String {
    match name.rfind(" (×") {
        Some(i) if name.ends_with(')') => name[..i].trim().to_string(),
        _ => name.trim().to_string(),
    }
}

pub fn parse(text: &str) -> anyhow::Result<Data> {
    let v: serde_json::Value = serde_json::from_str(text)?;
    anyhow::ensure!(v.get("type").and_then(|t| t.as_str()) == Some("nutrifood-sauvegarde"), "Ce fichier n'est pas une sauvegarde NutriFood.");
    let tables = &v["tables"];
    let mut entries = Vec::new();
    for e in tables["journal"].as_array().into_iter().flatten() {
        let Some(day) = e["day"].as_str().and_then(|d| NaiveDate::parse_from_str(d, "%Y-%m-%d").ok()) else { continue };
        let values = e["json"].as_str().and_then(|j| serde_json::from_str::<serde_json::Value>(j).ok()).map(|j| Nutrients::from_json(&j)).unwrap_or_default();
        entries.push(Entry {
            day,
            meal: e["meal"].as_u64().unwrap_or(0).min(3) as usize,
            name: e["name"].as_str().unwrap_or("?").to_string(),
            values,
            recipe: e["source"].as_str().is_some_and(|s| s.starts_with("recette:")),
        });
    }
    entries.sort_by_key(|e| e.day);
    let mut weights: Vec<(NaiveDate, f64)> = tables["weight"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|w| Some((NaiveDate::parse_from_str(w["day"].as_str()?, "%Y-%m-%d").ok()?, w["kg"].as_f64()?)))
        .collect();
    weights.sort_by_key(|w| w.0);
    let goal = |k: &str, def: f64| v["reglages"]["objectifs"][k]["v"].as_f64().unwrap_or(def);
    Ok(Data {
        entries,
        weights,
        goals: Goals { kcal: goal("kcal", 2000.0), proteins: goal("p", 75.0), carbs: goal("g", 250.0), fat: goal("l", 70.0) },
        created: v["date"].as_str().unwrap_or("").to_string(),
    })
}

struct PeriodNumbers {
    logged: usize,
    days: usize,
    avg: Nutrients,
    by_day: BTreeMap<NaiveDate, Nutrients>,
    kcal_by_meal: [f64; 4],
    distinct: usize,
    recipes: usize,
    /// Journées incomplètes (moins de la moitié de l'objectif, aujourd'hui exclu : il n'est pas fini)
    partial: Vec<NaiveDate>,
}

/// Une journée sous la moitié de l'objectif de calories est sans doute notée à moitié (repas oublié).
pub const PARTIAL_SHARE: f64 = 0.5;

/// [skip_partial] : les journées incomplètes ne comptent pas dans les moyennes (sauf si toutes le sont).
fn numbers(d: &Data, from: NaiveDate, to: NaiveDate, today: NaiveDate, skip_partial: bool) -> PeriodNumbers {
    let end = to.min(today);
    let mut by_day: BTreeMap<NaiveDate, Nutrients> = BTreeMap::new();
    let mut kcal_by_meal = [0.0; 4];
    let mut names = HashSet::new();
    let mut recipes = 0;
    for e in d.entries.iter().filter(|e| e.day >= from && e.day <= end) {
        let t = by_day.entry(e.day).or_default();
        *t = t.plus(&e.values);
        kcal_by_meal[e.meal] += e.values.kcal.unwrap_or(0.0);
        names.insert(food_name(&e.name).to_lowercase());
        if e.recipe {
            recipes += 1;
        }
    }
    by_day.retain(|_, n| n.kcal.unwrap_or(0.0) > 0.0);
    let logged = by_day.len();
    let partial: Vec<NaiveDate> = by_day.iter().filter(|(day, n)| **day < today && n.kcal.unwrap_or(0.0) < d.goals.kcal * PARTIAL_SHARE).map(|(day, _)| *day).collect();
    if skip_partial && partial.len() < logged {
        by_day.retain(|day, _| !partial.contains(day));
    }
    let n = by_day.len();
    let avg_of = |sel: fn(&Nutrients) -> Option<f64>| -> Option<f64> {
        if n == 0 || by_day.values().all(|x| sel(x).is_none()) { None } else { Some(by_day.values().map(|x| sel(x).unwrap_or(0.0)).sum::<f64>() / n as f64) }
    };
    let avg = Nutrients {
        kcal: avg_of(|x| x.kcal),
        proteins: avg_of(|x| x.proteins),
        carbs: avg_of(|x| x.carbs),
        sugars: avg_of(|x| x.sugars),
        fat: avg_of(|x| x.fat),
        saturated: avg_of(|x| x.saturated),
        fiber: avg_of(|x| x.fiber),
        salt: avg_of(|x| x.salt),
    };
    let days = if end < from { 0 } else { (end - from).num_days() as usize + 1 };
    PeriodNumbers { logged, days, avg, by_day, kcal_by_meal, distinct: names.len(), recipes, partial }
}

/// [keep_partial] : compter aussi les journées incomplètes dans les moyennes (réglage).
pub fn report(d: &Data, period: Period, anchor: NaiveDate, today: NaiveDate, keep_partial: bool) -> Report {
    let (from, to) = period.range(anchor);
    let (pf, pt) = period.range(period.shift(anchor, -1));
    let skip = !keep_partial && period != Period::Day;
    let cur = numbers(d, from, to, today, skip);
    let prev = numbers(d, pf, pt, today, skip);
    let g = &d.goals;
    let per_day = if period == Period::Day { "" } else { " / jour" };
    let mut r = Report::default();

    if cur.logged == 0 {
        r.recap.push("Rien de noté sur cette période.".into());
        return r;
    }

    // Chiffres clés
    r.kpis.push(Kpi { label: "Calories".into(), value: num(cur.avg.kcal.unwrap_or(0.0), 0), unit: format!("kcal{per_day}"), delta: change(cur.avg.kcal, prev.avg.kcal), better: 0 });
    r.kpis.push(Kpi { label: "Protéines".into(), value: num(cur.avg.proteins.unwrap_or(0.0), 0), unit: format!("g{per_day}"), delta: change(cur.avg.proteins, prev.avg.proteins), better: 1 });
    if period != Period::Day {
        r.kpis.push(Kpi { label: "Jours notés".into(), value: format!("{}/{}", cur.logged, cur.days), unit: String::new(), delta: None, better: 0 });
        let on_target = cur.by_day.values().filter(|n| { let k = n.kcal.unwrap_or(0.0); k >= g.kcal * 0.9 && k <= g.kcal * 1.1 }).count();
        r.kpis.push(Kpi { label: "Dans l'objectif".into(), value: on_target.to_string(), unit: if on_target > 1 { "jours".into() } else { "jour".into() }, delta: None, better: 0 });
    }

    // Récapitulatif
    if period != Period::Day {
        r.recap.push(format!("Noté {} jour{} sur {} ({} %).", cur.logged, if cur.logged > 1 { "s" } else { "" }, cur.days, (100 * cur.logged) / cur.days.max(1)));
        let p = cur.partial.len();
        if p > 0 {
            let s = if p > 1 { "s" } else { "" };
            let mut days: Vec<String> = cur.partial.iter().take(5).map(|d| format!("{} {}", d.day(), month_short(d.month()))).collect();
            if p > 5 {
                days.push("…".into());
            }
            let counted = if !skip || p == cur.logged { format!("comptée{s} quand même dans les moyennes") } else { format!("pas comptée{s} dans les moyennes") };
            r.recap.push(format!("{p} journée{s} incomplète{s}, sous la moitié de l'objectif ({}) : {counted}.", days.join(", ")));
        }
    }
    if let Some(k) = cur.avg.kcal {
        let ch = change(cur.avg.kcal, prev.avg.kcal).filter(|c| c.abs() >= 0.03);
        r.recap.push(format!("{} kcal{}{} (objectif {}).", num(k, 0), if period == Period::Day { "" } else { " par jour en moyenne" },
            ch.map(|c| compared(c, period)).unwrap_or_default(), num(g.kcal, 0)));
    }
    if let Some(p) = cur.avg.proteins {
        r.recap.push(format!("Protéines : {} g{} pour un objectif de {} g.", num(p, 0), if period == Period::Day { "" } else { " par jour" }, num(g.proteins, 0)));
    }
    if let Some(f) = cur.avg.fiber.filter(|f| *f < 18.0) {
        r.recap.push(format!("Fibres : {} g, loin des 30 g conseillés.", num(f, 0)));
    }
    if let Some(s) = cur.avg.salt.filter(|s| *s > 5.0) {
        r.recap.push(format!("Sel : {} g, au-dessus des 5 g conseillés.", num(s, 1)));
    }
    let before: HashSet<String> = d.entries.iter().filter(|e| e.day < from).map(|e| food_name(&e.name).to_lowercase()).collect();
    let mut new_foods: Vec<String> = Vec::new();
    for e in d.entries.iter().filter(|e| e.day >= from && e.day <= to) {
        let n = food_name(&e.name);
        if !before.contains(&n.to_lowercase()) && !new_foods.iter().any(|x| x.eq_ignore_ascii_case(&n)) {
            new_foods.push(n);
        }
    }
    if period != Period::Day {
        r.recap.push(format!("{} aliment{} différent{}{}.", cur.distinct, if cur.distinct > 1 { "s" } else { "" }, if cur.distinct > 1 { "s" } else { "" },
            if new_foods.is_empty() { String::new() } else { format!(", dont {} jamais noté{} avant", new_foods.len(), if new_foods.len() > 1 { "s" } else { "" }) }));
    }
    if cur.recipes > 0 {
        r.recap.push(format!("{} recette{} mangée{}.", cur.recipes, if cur.recipes > 1 { "s" } else { "" }, if cur.recipes > 1 { "s" } else { "" }));
    }
    let w_in: Vec<&(NaiveDate, f64)> = d.weights.iter().filter(|w| w.0 >= from && w.0 <= to).collect();
    let w_start = d.weights.iter().rev().find(|w| w.0 < from).or(w_in.first().copied());
    if let (Some(a), Some(b)) = (w_start, w_in.last())
        && a.0 != b.0 {
            let dl = b.1 - a.1;
            r.recap.push(format!("Poids : de {} à {} kg ({}{} kg).", num(a.1, 1), num(b.1, 1), if dl > 0.0 { "+" } else if dl < 0.0 { "−" } else { "" }, num(dl.abs(), 1)));
        }

    // Graphique des calories
    if period != Period::Day {
        let all = numbers(d, from, to, today, false);
        r.charts.push(
            Chart::series(
                if period == Period::Year { "Calories : moyenne par jour, mois par mois" } else { "Calories jour par jour" },
                day_bars(period, from, to, today, |day| all.by_day.get(&day).and_then(|n| n.kcal), "kcal", 0),
                ChartKind::Bars,
                color::ORANGE,
                "kcal",
                0,
            )
            .with_goal(g.kcal),
        );
    }
    // D'où viennent les calories (protéines et glucides : 4 kcal/g, lipides : 9 kcal/g)
    let energy = [("Protéines", cur.avg.proteins.unwrap_or(0.0) * 4.0), ("Glucides", cur.avg.carbs.unwrap_or(0.0) * 4.0), ("Lipides", cur.avg.fat.unwrap_or(0.0) * 9.0)];
    let energy_total: f64 = energy.iter().map(|e| e.1).sum();
    if energy_total > 0.0 {
        r.charts.push(Chart::parts(
            format!("D'où viennent les calories{}", if period == Period::Day { "" } else { " (moyenne par jour)" }),
            energy.iter().map(|(l, k)| Bar { label: (*l).into(), value: *k, tooltip: format!("{l} : {} kcal, soit {} %", num(*k, 0), (k / energy_total * 100.0).round()), date: None, empty: *k <= 0.0 }).collect(),
            ChartKind::Pie,
            "kcal",
            0,
        ));
    }
    if period != Period::Day && w_in.len() >= 2 {
        r.charts.push(Chart::series(
            "Poids",
            w_in.iter().map(|(day, kg)| Bar { label: format!("{}/{}", day.day(), day.month()), value: *kg, tooltip: format!("{} {} : {} kg", day.day(), month(day.month()), num(*kg, 1)), date: Some(*day), empty: false }).collect(),
            ChartKind::Curve,
            color::VIOLET,
            "kg",
            1,
        ));
    }

    // Sections
    let macro_row = |label: &str, v: Option<f64>, goal: f64, prev: Option<f64>| {
        Row::new(label, format!("{} / {} g", num(v.unwrap_or(0.0), 0), num(goal, 0)))
            .share((v.unwrap_or(0.0) / goal).clamp(0.0, 1.0) as f32)
            .note_opt(change(v, prev).map(|c| if (c * 100.0).round() == 0.0 { format!("stable vs {}", period.previous_label()) } else { format!("{}{} % vs {}", if c > 0.0 { "+" } else { "−" }, (c.abs() * 100.0).round(), period.previous_label()) }))
    };
    r.sections.push(Section::new(
        "Protéines, glucides, lipides",
        if period == Period::Day { None } else { Some("moyenne par jour noté, par rapport à l'objectif".into()) },
        color::BLUE,
        vec![
            macro_row("Protéines", cur.avg.proteins, g.proteins, prev.avg.proteins),
            macro_row("Glucides", cur.avg.carbs, g.carbs, prev.avg.carbs),
            macro_row("Lipides", cur.avg.fat, g.fat, prev.avg.fat),
        ],
    ));
    let reference = |label: &str, v: Option<f64>, limit: f64, at_least: bool, dec: usize| {
        let status = match v {
            None => "pas de données",
            Some(x) if (at_least && x >= limit) || (!at_least && x <= limit) => "bien",
            Some(x) if (at_least && x >= limit * 0.7) || (!at_least && x <= limit * 1.2) => "presque",
            _ => if at_least { "trop peu" } else { "trop" },
        };
        Row::new(label, format!("{} g", v.map(|x| num(x, dec)).unwrap_or("–".into()))).note(format!("{} {} g · {status}", if at_least { "au moins" } else { "au plus" }, num(limit, dec)))
    };
    r.sections.push(Section::new(
        "Repères",
        Some("ANSES, OMS".into()),
        color::AQUA,
        vec![
            reference("Fibres", cur.avg.fiber, 30.0, true, 0),
            reference("Sucres", cur.avg.sugars, 50.0, false, 0),
            reference("Graisses saturées", cur.avg.saturated, 20.0, false, 0),
            reference("Sel", cur.avg.salt, 5.0, false, 1),
        ],
    ));
    let total_meal: f64 = cur.kcal_by_meal.iter().sum();
    r.sections.push(
        Section::new(
            "Répartition par repas",
            None,
            color::BLUE,
            MEALS
                .iter()
                .enumerate()
                .map(|(i, m)| {
                    let k = cur.kcal_by_meal[i] / cur.logged.max(1) as f64;
                    Row::new(*m, format!("{} kcal{per_day}", num(k, 0)))
                        .share(if total_meal > 0.0 { (cur.kcal_by_meal[i] / total_meal) as f32 } else { 0.0 })
                        .note(format!("{} % des calories", if total_meal > 0.0 { (cur.kcal_by_meal[i] / total_meal * 100.0).round() } else { 0.0 }))
                        .amount(k)
                })
                .collect(),
        )
        .pie(0.0),
    );
    let mut counts: HashMap<String, (usize, f64)> = HashMap::new();
    for e in d.entries.iter().filter(|e| e.day >= from && e.day <= to) {
        let c = counts.entry(food_name(&e.name)).or_default();
        c.0 += 1;
        c.1 += e.values.kcal.unwrap_or(0.0);
    }
    let mut by_count: Vec<(String, (usize, f64))> = counts.into_iter().collect();
    by_count.sort_by(|a, b| b.1 .0.cmp(&a.1 .0).then(a.0.cmp(&b.0)));
    let max = by_count.first().map(|x| x.1 .0).unwrap_or(1) as f32;
    r.sections.push(Section::new("Ce que tu manges le plus", None, color::GREEN, by_count.iter().take(8).map(|(n, (c, _))| Row::new(n.clone(), format!("{c} fois")).share(*c as f32 / max)).collect()));
    by_count.sort_by(|a, b| b.1 .1.total_cmp(&a.1 .1));
    let kmax = by_count.first().map(|x| x.1 .1).unwrap_or(1.0).max(1.0);
    let ktotal: f64 = by_count.iter().map(|x| x.1 .1).sum();
    let kshown: f64 = by_count.iter().take(6).map(|x| x.1 .1).sum();
    r.sections.push(
        Section::new(
            "Ce qui apporte le plus de calories",
            None,
            color::ORANGE,
            by_count.iter().take(6).map(|(n, (_, k))| Row::new(n.clone(), format!("{} kcal", num(*k, 0))).share((*k / kmax) as f32).amount(*k)).collect(),
        )
        .pie(ktotal - kshown),
    );
    if !new_foods.is_empty() && period != Period::Day {
        r.sections.push(Section::new(
            "Nouveaux aliments",
            Some(format!("{} jamais noté{} avant", new_foods.len(), if new_foods.len() > 1 { "s" } else { "" })),
            color::MAGENTA,
            new_foods.iter().take(15).map(|n| Row::new(n.clone(), "")).collect(),
        ));
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_and_computes() {
        let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/testdata/Nutrifood-2026-12-03.json")).unwrap();
        let d = parse(&text).unwrap();
        assert!(d.entries.len() > 400);
        assert_eq!(d.goals.kcal, 2210.0);
        assert!(!d.weights.is_empty());
        let today = NaiveDate::from_ymd_opt(2026, 12, 3).unwrap();
        let r = report(&d, Period::Month, NaiveDate::from_ymd_opt(2026, 11, 15).unwrap(), today, false);
        assert_eq!(r.charts[0].bars.len(), 30);
        assert!(r.recap[0].starts_with("Noté 2"), "{:?}", r.recap);
        assert!(r.kpis[0].delta.is_some());
        let y = report(&d, Period::Year, today, today, false);
        assert_eq!(y.charts[0].bars.len(), 12);
        assert!(y.charts[0].bars[11].value > 0.0 && y.charts[0].bars[0].empty);
        assert!(parse(r#"{"type":"autre"}"#).is_err());
        assert_eq!(food_name("Tajine (×1,5)"), "Tajine");
        // Rien noté : un seul message
        let empty = report(&d, Period::Week, NaiveDate::from_ymd_opt(2026, 1, 5).unwrap(), today, false);
        assert_eq!(empty.recap, vec!["Rien de noté sur cette période.".to_string()]);
    }
}

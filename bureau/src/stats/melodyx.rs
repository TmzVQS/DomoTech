//! Statistiques d'écoute MeloDyx, lues dans une sauvegarde `melodyx-backup`.

use super::*;
use chrono::{Local, TimeZone, Timelike};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug)]
pub struct Listen {
    pub at: chrono::DateTime<Local>,
    pub title: String,
    pub artist: String,
    pub seconds: f64,
    /// Date exacte (journal) ; sinon écoute reconstituée depuis l'historique par titre.
    pub exact: bool,
}

#[derive(Clone, Debug)]
pub struct Playlist {
    pub name: String,
    pub tracks: usize,
    /// Durée totale (même règle que les écoutes).
    pub seconds: f64,
    /// « Titre · Artiste » dans l'ordre de la playlist.
    pub titles: Vec<String>,
    pub artists: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct Data {
    pub listens: Vec<Listen>,
    pub playlists: Vec<Playlist>,
}

/// Mêmes règles que le récap de MeloDyx (data/Recap.kt) : un morceau très long ne compte que 20 min,
/// une durée inconnue compte 3 min, deux écoutes du même titre à moins de 10 s n'en font qu'une.
const MAX_SECONDS: f64 = 20.0 * 60.0;
const DEFAULT_SECONDS: f64 = 3.0 * 60.0;
const DUPLICATE_GAP_MS: i64 = 10_000;

fn listen_seconds(d: f64) -> f64 {
    (if d > 0.0 { d } else { DEFAULT_SECONDS }).min(MAX_SECONDS)
}

fn artist_or_unknown(a: &str) -> String {
    if a.is_empty() { "Artiste inconnu".into() } else { a.to_string() }
}

pub fn parse(text: &str) -> anyhow::Result<Data> {
    let v: serde_json::Value = serde_json::from_str(text)?;
    anyhow::ensure!(v.get("format").and_then(|t| t.as_str()) == Some("melodyx-backup"), "Ce fichier n'est pas une sauvegarde MeloDyx.");
    let at = |ms: i64| Local.timestamp_millis_opt(ms).single();
    // Journal daté : [date (ms), identifiant, titre, artiste, durée (s)]
    let mut raw: Vec<(i64, String, String, String, f64)> = v["listens"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|l| {
            let a = l.as_array()?;
            Some((
                a.first()?.as_i64()?,
                a.get(1).and_then(|x| x.as_str()).unwrap_or("").to_string(),
                a.get(2)?.as_str().unwrap_or("?").to_string(),
                a.get(3).and_then(|x| x.as_str()).unwrap_or("").to_string(),
                a.get(4).and_then(|x| x.as_f64()).unwrap_or(0.0),
            ))
        })
        .collect();
    raw.sort_by_key(|r| r.0);
    let mut listens = Vec::new();
    let mut last_at: HashMap<String, i64> = HashMap::new();
    let mut raw_by_id: HashMap<String, Vec<i64>> = HashMap::new();
    for (ms, id, title, artist, dur) in &raw {
        let dup = last_at.get(id).is_some_and(|p| ms - p <= DUPLICATE_GAP_MS);
        last_at.insert(id.clone(), *ms);
        raw_by_id.entry(id.clone()).or_default().push(*ms);
        if dup {
            continue;
        }
        if let Some(t) = at(*ms) {
            listens.push(Listen { at: t, title: title.clone(), artist: artist_or_unknown(artist), seconds: listen_seconds(*dur), exact: true });
        }
    }
    // Historique par titre (avant le journal) : les écoutes manquantes sont réparties régulièrement
    for h in v["history"].as_array().into_iter().flatten() {
        let Some(id) = h["id"].as_str().filter(|s| !s.is_empty()) else { continue };
        let n = h["n"].as_i64().unwrap_or(1).max(1);
        let first = h["first"].as_i64().unwrap_or(0);
        let last = h["last"].as_i64().unwrap_or(0);
        let logged = raw_by_id.get(id).map(|v| v.as_slice()).unwrap_or(&[]);
        let old = n - logged.len() as i64;
        if old <= 0 || first <= 0 {
            continue;
        }
        let end = logged.iter().min().map(|m| m - 1).unwrap_or(last).max(first);
        let title = h["title"].as_str().unwrap_or("?").to_string();
        let artist = artist_or_unknown(h["artist"].as_str().unwrap_or(""));
        let seconds = listen_seconds(h["dur"].as_f64().unwrap_or(0.0));
        for k in 0..old {
            let ms = if old == 1 { first } else { first + (end - first) * k / (old - 1) };
            let exact = k == 0 || (k == old - 1 && logged.is_empty());
            if let Some(t) = at(ms) {
                listens.push(Listen { at: t, title: title.clone(), artist: artist.clone(), seconds, exact });
            }
        }
    }
    listens.sort_by_key(|l| l.at);
    let playlists = v["playlists"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|p| p["deletedAt"].as_i64().unwrap_or(0) == 0)
        .map(|p| {
            let entries: Vec<&serde_json::Value> = p["entries"].as_array().map(|e| e.iter().collect()).unwrap_or_default();
            Playlist {
                name: p["name"].as_str().unwrap_or("?").to_string(),
                tracks: entries.len(),
                seconds: entries.iter().map(|e| listen_seconds(e["dur"].as_f64().unwrap_or(0.0))).sum(),
                titles: entries.iter().map(|e| e["title"].as_str().unwrap_or("?").to_string()).collect(),
                artists: entries.iter().map(|e| artist_or_unknown(e["artist"].as_str().unwrap_or(""))).collect(),
            }
        })
        .collect();
    Ok(Data { listens, playlists })
}

/// Réunit plusieurs sauvegardes `melodyx-backup` (iPhone + Android…), mêmes règles que MeloDyx
/// (docs/SYNCHRO.md de MeloDyx) : écoutes réunies (une écoute = date + titre), totaux par titre au plus
/// grand (plus les écoutes que seul l'autre connaît), playlists réunies (la version la plus récente).
pub fn merge_texts(texts: &[String]) -> anyhow::Result<String> {
    use serde_json::{json, Value};
    let docs: Vec<Value> = texts.iter().filter_map(|t| serde_json::from_str::<Value>(t).ok())
        .filter(|v| v.get("format").and_then(|f| f.as_str()) == Some("melodyx-backup")).collect();
    anyhow::ensure!(!docs.is_empty(), "Aucune sauvegarde MeloDyx lisible.");
    // Écoutes
    let mut seen = HashSet::new();
    let mut listens: Vec<Value> = Vec::new();
    let mut per_doc_keys: Vec<HashSet<(i64, String)>> = Vec::new();
    for d in &docs {
        let mut keys = HashSet::new();
        for l in d["listens"].as_array().into_iter().flatten() {
            let (Some(at), Some(id)) = (l.get(0).and_then(|x| x.as_i64()), l.get(1).and_then(|x| x.as_str())) else { continue };
            keys.insert((at, id.to_string()));
            if seen.insert((at, id.to_string())) { listens.push(l.clone()); }
        }
        per_doc_keys.push(keys);
    }
    listens.sort_by_key(|l| l.get(0).and_then(|x| x.as_i64()).unwrap_or(0));
    // Totaux par titre
    let mut history: HashMap<String, Value> = HashMap::new();
    let mut order: Vec<String> = Vec::new();
    for (i, d) in docs.iter().enumerate() {
        // Écoutes datées connues des autres sauvegardes seulement
        let others: HashSet<&(i64, String)> = per_doc_keys.iter().enumerate().filter(|(j, _)| *j != i).flat_map(|(_, k)| k.iter()).collect();
        let _ = others;
        for h in d["history"].as_array().into_iter().flatten() {
            let Some(id) = h["id"].as_str().filter(|s| !s.is_empty()) else { continue };
            match history.get_mut(id) {
                None => { order.push(id.to_string()); history.insert(id.to_string(), h.clone()); }
                Some(cur) => {
                    // Écoutes datées de ce titre que la sauvegarde courante n'avait pas
                    let only_here = per_doc_keys[i].iter().filter(|k| k.1 == id).filter(|k| !per_doc_keys.iter().take(i).any(|p| p.contains(*k))).count() as i64;
                    let n = (cur["n"].as_i64().unwrap_or(1) + only_here).max(h["n"].as_i64().unwrap_or(1));
                    let first = [cur["first"].as_i64().unwrap_or(0), h["first"].as_i64().unwrap_or(0)].into_iter().filter(|x| *x > 0).min().unwrap_or(0);
                    let last = cur["last"].as_i64().unwrap_or(0).max(h["last"].as_i64().unwrap_or(0));
                    cur["n"] = json!(n); cur["first"] = json!(first); cur["last"] = json!(last);
                }
            }
        }
    }
    // Au moins le nombre d'écoutes datées réunies
    let mut counted: HashMap<String, i64> = HashMap::new();
    for l in &listens { if let Some(id) = l.get(1).and_then(|x| x.as_str()) { *counted.entry(id.to_string()).or_default() += 1; } }
    for (id, n) in counted {
        if let Some(h) = history.get_mut(&id) { if h["n"].as_i64().unwrap_or(0) < n { h["n"] = json!(n); } }
    }
    // Playlists : la version modifiée en dernier, titres réunis
    let mut playlists: HashMap<String, Value> = HashMap::new();
    let mut porder: Vec<String> = Vec::new();
    for d in &docs {
        for p in d["playlists"].as_array().into_iter().flatten() {
            let Some(id) = p["id"].as_str() else { continue };
            match playlists.get_mut(id) {
                None => { porder.push(id.to_string()); playlists.insert(id.to_string(), p.clone()); }
                Some(cur) => {
                    let (newer, older) = if p["updated"].as_i64().unwrap_or(0) > cur["updated"].as_i64().unwrap_or(0) { (p.clone(), cur.clone()) } else { (cur.clone(), p.clone()) };
                    let removed: HashSet<String> = newer["removed"].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(String::from)).collect();
                    let mut ids: HashSet<String> = HashSet::new();
                    let mut entries: Vec<Value> = Vec::new();
                    for e in newer["entries"].as_array().into_iter().flatten().chain(older["entries"].as_array().into_iter().flatten()) {
                        let Some(eid) = e["id"].as_str() else { continue };
                        if removed.contains(eid) || !ids.insert(eid.to_string()) { continue }
                        entries.push(e.clone());
                    }
                    let mut m = newer;
                    m["entries"] = Value::Array(entries);
                    *cur = m;
                }
            }
        }
    }
    let mut out = docs[0].clone();
    out["listens"] = Value::Array(listens);
    out["history"] = Value::Array(order.into_iter().filter_map(|id| history.remove(&id)).collect());
    out["playlists"] = Value::Array(porder.into_iter().filter_map(|id| playlists.remove(&id)).collect());
    Ok(serde_json::to_string(&out)?)
}

/// « 3 h 20 », « 45 min »
pub fn duration(seconds: f64) -> String {
    let m = (seconds / 60.0).round() as i64;
    if m >= 60 { format!("{} h {:02}", m / 60, m % 60) } else { format!("{m} min") }
}

fn in_range(d: &Data, from: NaiveDate, to: NaiveDate) -> Vec<&Listen> {
    d.listens.iter().filter(|l| { let day = l.at.date_naive(); day >= from && day <= to }).collect()
}

pub fn report(d: &Data, period: Period, anchor: NaiveDate, today: NaiveDate) -> Report {
    let (from, to) = period.range(anchor);
    let (pf, pt) = period.previous_range(anchor, today);
    let cur = in_range(d, from, to);
    // La journée en cours ne se compare pas à la veille entière
    let prev = if period == Period::Day && anchor == today { vec![] } else { in_range(d, pf, pt) };
    let mut r = Report::default();
    if cur.is_empty() {
        r.recap.push("Aucune écoute sur cette période.".into());
        r.sections.extend(playlists(d));
        return r;
    }
    let secs: f64 = cur.iter().map(|l| l.seconds).sum();
    let prev_secs: f64 = prev.iter().map(|l| l.seconds).sum();
    let artists: HashSet<&str> = cur.iter().map(|l| l.artist.as_str()).collect();
    let titles: HashSet<(&str, &str)> = cur.iter().map(|l| (l.title.as_str(), l.artist.as_str())).collect();
    r.kpis.push(Kpi { label: "Temps d'écoute".into(), value: duration(secs), unit: String::new(), delta: change(Some(secs), Some(prev_secs).filter(|s| *s > 0.0)), better: 0 });
    r.kpis.push(Kpi { label: "Écoutes".into(), value: num(cur.len() as f64, 0), unit: String::new(), delta: change(Some(cur.len() as f64), Some(prev.len() as f64).filter(|n| *n > 0.0)), better: 0 });
    r.kpis.push(Kpi { label: "Artistes".into(), value: artists.len().to_string(), unit: String::new(), delta: None, better: 0 });
    r.kpis.push(Kpi { label: "Titres".into(), value: titles.len().to_string(), unit: String::new(), delta: None, better: 0 });

    // Découvertes : premier passage pendant la période
    let seen_artists: HashSet<&str> = d.listens.iter().filter(|l| l.at.date_naive() < from).map(|l| l.artist.as_str()).collect();
    let mut new_artists: Vec<&str> = Vec::new();
    for l in &cur {
        if !seen_artists.contains(l.artist.as_str()) && !new_artists.contains(&l.artist.as_str()) {
            new_artists.push(&l.artist);
        }
    }

    // Classements
    let mut by_artist: HashMap<&str, (usize, f64)> = HashMap::new();
    let mut by_title: HashMap<(&str, &str), usize> = HashMap::new();
    let mut by_hour = [0.0f64; 24];
    for l in &cur {
        let a = by_artist.entry(&l.artist).or_default();
        a.0 += 1;
        a.1 += l.seconds;
        *by_title.entry((&l.title, &l.artist)).or_default() += 1;
        // Heures : dates exactes seulement (comme le récap de MeloDyx)
        if l.exact {
            by_hour[l.at.hour() as usize] += l.seconds / 60.0;
        }
    }
    let mut artists_sorted: Vec<(&str, (usize, f64))> = by_artist.into_iter().collect();
    artists_sorted.sort_by(|a, b| b.1 .1.total_cmp(&a.1 .1).then(a.0.cmp(b.0)));
    let mut titles_sorted: Vec<((&str, &str), usize)> = by_title.into_iter().collect();
    titles_sorted.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));

    r.recap.push(format!("{} d'écoute{}{}.", duration(secs), if period == Period::Day { String::new() } else { format!(", {} écoutes", num(cur.len() as f64, 0)) },
        change(Some(secs), Some(prev_secs).filter(|s| *s > 0.0)).filter(|c| c.abs() >= 0.05)
            .map(|c| compared(c, period)).unwrap_or_default()));
    if let Some((a, (n, s))) = artists_sorted.first() {
        r.recap.push(format!("Artiste le plus écouté : {a} ({n} écoute{}, {}).", if *n > 1 { "s" } else { "" }, duration(*s)));
    }
    if let Some(((t, a), n)) = titles_sorted.first() {
        r.recap.push(format!("Titre le plus écouté : {t} de {a} ({n} fois)."));
    }
    let peak = (0..24).max_by(|a, b| by_hour[*a].total_cmp(&by_hour[*b])).unwrap_or(0);
    r.recap.push(format!("Tu écoutes surtout vers {peak} h."));
    if cur.iter().any(|l| !l.exact) {
        r.recap.push("Une partie de ces écoutes date d'avant le journal détaillé de MeloDyx : leurs dates sont estimées.".into());
    }
    if !new_artists.is_empty() && period != Period::Day {
        r.recap.push(format!("{} artiste{} découvert{} : {}.", new_artists.len(), if new_artists.len() > 1 { "s" } else { "" }, if new_artists.len() > 1 { "s" } else { "" },
            new_artists.iter().take(5).cloned().collect::<Vec<_>>().join(", ")));
    }

    // Graphiques
    if period != Period::Day {
        let mut per_day: HashMap<NaiveDate, f64> = HashMap::new();
        // Jour par jour : dates exactes seulement ; mois par mois (année) : avec les écoutes estimées, comme MeloDyx
        for l in d.listens.iter().filter(|l| l.exact || period == Period::Year) {
            *per_day.entry(l.at.date_naive()).or_default() += l.seconds / 60.0;
        }
        r.charts.push(Chart::series(
            if period == Period::Year { "Minutes d'écoute : moyenne par jour, mois par mois" } else { "Minutes d'écoute par jour" },
            day_bars(period, from, to, today, |day| per_day.get(&day).copied(), "min", 0),
            ChartKind::Bars,
            color::MAGENTA,
            "min",
            0,
        ));
    }
    let mut hours = Chart::series(
        "Heures d'écoute dans la journée",
        (0..24).map(|h| Bar { label: if h % 3 == 0 { format!("{h} h") } else { String::new() }, value: by_hour[h], tooltip: format!("{h} h – {} h : {}", h + 1, duration(by_hour[h] * 60.0)), date: None, empty: false }).collect(),
        ChartKind::Area,
        color::VIOLET,
        "min",
        0,
    );
    hours.average = None;
    r.charts.push(hours);

    // Sections
    let amax = artists_sorted.first().map(|a| a.1 .1).unwrap_or(1.0).max(1.0);
    let top: f64 = artists_sorted.iter().take(10).map(|a| a.1 .1).sum();
    r.sections.push(
        Section::new(
            "Artistes les plus écoutés",
            None,
            color::MAGENTA,
            artists_sorted.iter().take(10).map(|(a, (n, s))| Row::new(*a, duration(*s)).share((*s / amax) as f32).note(format!("{n} écoute{}", if *n > 1 { "s" } else { "" })).amount(*s)).collect(),
        )
        .pie(secs - top),
    );
    let tmax = titles_sorted.first().map(|t| t.1).unwrap_or(1) as f32;
    r.sections.push(Section::new(
        "Titres les plus écoutés",
        None,
        color::BLUE,
        titles_sorted.iter().take(10).map(|((t, a), n)| Row::new(format!("{t} · {a}"), format!("{n} fois")).share(*n as f32 / tmax)).collect(),
    ));
    if !new_artists.is_empty() {
        r.sections.push(Section::new(
            "Découvertes",
            Some("artistes écoutés pour la première fois".into()),
            color::GREEN,
            new_artists.iter().take(12).map(|a| Row::new(*a, "")).collect(),
        ));
    }
    r.sections.extend(playlists(d));
    r
}

/// Les playlists (les plus fournies d'abord, en camembert) et les artistes qui y reviennent le plus.
fn playlists(d: &Data) -> Vec<Section> {
    if d.playlists.is_empty() {
        return Vec::new();
    }
    let mut list: Vec<&Playlist> = d.playlists.iter().collect();
    list.sort_by(|a, b| b.tracks.cmp(&a.tracks).then(a.name.cmp(&b.name)));
    let total: usize = list.iter().map(|p| p.tracks).sum();
    let max = list.first().map(|p| p.tracks).unwrap_or(1).max(1) as f32;
    let shown: Vec<&&Playlist> = list.iter().take(12).collect();
    let rest: usize = list.iter().skip(12).map(|p| p.tracks).sum();
    let rows: Vec<Row> = shown
        .iter()
        .map(|p| {
            let value = format!("{} titre{}{}", p.tracks, if p.tracks > 1 { "s" } else { "" }, if p.tracks > 0 { format!(" · {}", duration(p.seconds)) } else { String::new() });
            let mut row = Row::new(p.name.clone(), value).share(p.tracks as f32 / max).amount(p.tracks as f64);
            if !p.titles.is_empty() {
                row = row.note(format!("{}{}", p.titles.iter().take(3).cloned().collect::<Vec<_>>().join(", "), if p.titles.len() > 3 { ", …" } else { "" }));
            }
            row
        })
        .collect();
    let pie = rows.len() >= 2 && total > 0;
    let mut sections = vec![{
        let s = Section::new("Playlists", Some(format!("{} playlist{}, {} titres au total", list.len(), if list.len() > 1 { "s" } else { "" }, total)), color::AQUA, rows);
        if pie { s.pie(rest as f64) } else { s }
    }];
    // Artistes les plus présents dans les playlists
    let mut by_artist: HashMap<&str, usize> = HashMap::new();
    for p in &d.playlists {
        for a in &p.artists {
            *by_artist.entry(a.as_str()).or_default() += 1;
        }
    }
    let mut artists: Vec<(&str, usize)> = by_artist.into_iter().collect();
    artists.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    if let Some(top) = artists.first().map(|a| a.1).filter(|_| artists.len() >= 2) {
        sections.push(Section::new(
            "Artistes les plus présents dans tes playlists",
            None,
            color::YELLOW,
            artists.iter().take(8).map(|(a, n)| Row::new(*a, format!("{n} titre{}", if *n > 1 { "s" } else { "" })).share(*n as f32 / top as f32)).collect(),
        ));
    }
    sections
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merges_iphone_and_android() {
        let android = r#"{"format":"melodyx-backup","listens":[[1764500000000,"a","A","X",200],[1764600000000,"b","B","Y",200]],
            "history":[{"id":"a","n":5,"first":1764000000000,"last":1764500000000,"dur":200,"title":"A","artist":"X"}],
            "playlists":[{"id":"p","name":"Rock","updated":10,"removed":[],"entries":[{"id":"a","title":"A","artist":"X","dur":200}]}]}"#;
        let iphone = r#"{"format":"melodyx-backup","listens":[[1764600000000,"b","B","Y",200],[1764700000000,"c","C","Z",200]],
            "history":[],"playlists":[{"id":"p","name":"Rock","updated":20,"removed":[],"entries":[{"id":"c","title":"C","artist":"Z","dur":200}]}]}"#;
        let merged = merge_texts(&[android.to_string(), iphone.to_string()]).unwrap();
        let d = parse(&merged).unwrap();
        // 3 écoutes datées distinctes + 4 anciennes de « a » (5 au total, 1 datée)
        assert_eq!(d.listens.iter().filter(|l| l.exact).count() >= 3, true);
        assert_eq!(d.listens.len(), 7);
        assert_eq!(d.playlists.len(), 1);
        assert_eq!(d.playlists[0].tracks, 2);
    }

    #[test]
    fn reads_and_computes() {
        let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/testdata/MeloDyx-auto-2026-12-01.json")).unwrap();
        let d = parse(&text).unwrap();
        assert!(d.listens.len() > 500);
        assert_eq!(d.playlists.len(), 2, "la playlist à la corbeille n'est pas comptée");
        let today = NaiveDate::from_ymd_opt(2026, 12, 3).unwrap();
        let r = report(&d, Period::Month, NaiveDate::from_ymd_opt(2026, 11, 10).unwrap(), today);
        assert_eq!(r.kpis.len(), 4);
        assert!(r.recap.iter().any(|l| l.contains("M83")), "M83 apparaît en novembre : {:?}", r.recap);
        assert_eq!(r.charts[1].bars.len(), 24);
        assert_eq!(duration(3.0 * 3600.0 + 20.0 * 60.0), "3 h 20");
        assert_eq!(duration(45.0 * 60.0), "45 min");
        assert!(parse(r#"{"format":"autre"}"#).is_err());
        // Doublon à 5 s retiré ; historique réparti (Kids : 12 écoutes de juin à septembre, dates estimées)
        assert_eq!(d.listens.iter().filter(|l| l.exact && l.title == "Kids").count(), 2, "première et dernière écoute exactes");
        assert_eq!(d.listens.iter().filter(|l| l.title == "Kids").count(), 12);
        assert!(d.listens.iter().filter(|l| l.title == "Long mix").all(|l| l.seconds == MAX_SECONDS), "un mix d'une heure compte 20 min");
        assert!(d.listens.iter().filter(|l| l.title == "Intro").all(|l| l.seconds == DEFAULT_SECONDS));
        let summer = report(&d, Period::Month, NaiveDate::from_ymd_opt(2026, 7, 10).unwrap(), today);
        assert!(summer.recap.iter().any(|l| l.contains("estimées")), "{:?}", summer.recap);
        let pl = summer.sections.iter().find(|s| s.title == "Playlists").unwrap();
        assert_eq!(pl.rows[0].label, "Années 2000");
        assert!(pl.pie && pl.rows[0].value.starts_with("4 titres · "));
        let art = summer.sections.iter().find(|s| s.title.starts_with("Artistes les plus présents")).unwrap();
        assert_eq!((art.rows[0].label.as_str(), art.rows[0].value.as_str()), ("Justice", "2 titres"));
    }
}

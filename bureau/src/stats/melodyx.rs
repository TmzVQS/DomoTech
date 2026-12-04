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
}

#[derive(Clone, Debug)]
pub struct Playlist {
    pub name: String,
    pub tracks: usize,
}

#[derive(Clone, Debug)]
pub struct Data {
    pub listens: Vec<Listen>,
    pub playlists: Vec<Playlist>,
}

pub fn parse(text: &str) -> anyhow::Result<Data> {
    let v: serde_json::Value = serde_json::from_str(text)?;
    anyhow::ensure!(v.get("format").and_then(|t| t.as_str()) == Some("melodyx-backup"), "Ce fichier n'est pas une sauvegarde MeloDyx.");
    let mut listens: Vec<Listen> = v["listens"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|l| {
            let a = l.as_array()?;
            let at = Local.timestamp_millis_opt(a.first()?.as_i64()?).single()?;
            Some(Listen {
                at,
                title: a.get(2)?.as_str().unwrap_or("?").to_string(),
                artist: a.get(3).and_then(|x| x.as_str()).filter(|s| !s.is_empty()).unwrap_or("Artiste inconnu").to_string(),
                seconds: a.get(4).and_then(|x| x.as_f64()).filter(|s| *s > 0.0).unwrap_or(210.0),
            })
        })
        .collect();
    listens.sort_by_key(|l| l.at);
    let playlists = v["playlists"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|p| p["deletedAt"].as_i64().unwrap_or(0) == 0)
        .map(|p| Playlist { name: p["name"].as_str().unwrap_or("?").to_string(), tracks: p["entries"].as_array().map(|e| e.len()).unwrap_or(0) })
        .collect();
    Ok(Data { listens, playlists })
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
    let (pf, pt) = period.range(period.shift(anchor, -1));
    let cur = in_range(d, from, to);
    let prev = in_range(d, pf, pt);
    let mut r = Report::default();
    if cur.is_empty() {
        r.recap.push("Aucune écoute sur cette période.".into());
        if !d.playlists.is_empty() {
            r.sections.push(playlists(d));
        }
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
        by_hour[l.at.hour() as usize] += l.seconds / 60.0;
    }
    let mut artists_sorted: Vec<(&str, (usize, f64))> = by_artist.into_iter().collect();
    artists_sorted.sort_by(|a, b| b.1 .1.total_cmp(&a.1 .1).then(a.0.cmp(b.0)));
    let mut titles_sorted: Vec<((&str, &str), usize)> = by_title.into_iter().collect();
    titles_sorted.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));

    r.recap.push(format!("{} d'écoute{}{}.", duration(secs), if period == Period::Day { String::new() } else { format!(", {} écoutes", num(cur.len() as f64, 0)) },
        change(Some(secs), Some(prev_secs).filter(|s| *s > 0.0)).filter(|c| c.abs() >= 0.05)
            .map(|c| format!(", {} % de {} que {}", (c.abs() * 100.0).round(), if c > 0.0 { "plus" } else { "moins" }, period.previous_label())).unwrap_or_default()));
    if let Some((a, (n, s))) = artists_sorted.first() {
        r.recap.push(format!("Artiste le plus écouté : {a} ({n} écoute{}, {}).", if *n > 1 { "s" } else { "" }, duration(*s)));
    }
    if let Some(((t, a), n)) = titles_sorted.first() {
        r.recap.push(format!("Titre le plus écouté : {t} de {a} ({n} fois)."));
    }
    let peak = (0..24).max_by(|a, b| by_hour[*a].total_cmp(&by_hour[*b])).unwrap_or(0);
    r.recap.push(format!("Tu écoutes surtout vers {peak} h."));
    if !new_artists.is_empty() && period != Period::Day {
        r.recap.push(format!("{} artiste{} découvert{} : {}.", new_artists.len(), if new_artists.len() > 1 { "s" } else { "" }, if new_artists.len() > 1 { "s" } else { "" },
            new_artists.iter().take(5).cloned().collect::<Vec<_>>().join(", ")));
    }

    // Graphiques
    if period != Period::Day {
        let mut per_day: HashMap<NaiveDate, f64> = HashMap::new();
        for l in d.listens.iter() {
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
    if !d.playlists.is_empty() {
        r.sections.push(playlists(d));
    }
    r
}

fn playlists(d: &Data) -> Section {
    Section::new(
        "Playlists",
        Some(format!("{} au total", d.playlists.len())),
        color::AQUA,
        d.playlists.iter().map(|p| Row::new(p.name.clone(), format!("{} titre{}", p.tracks, if p.tracks > 1 { "s" } else { "" }))).collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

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
    }
}

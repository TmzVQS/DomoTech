//! Fabrique une santé inventée (13 mois) pour essayer et photographier l'appli :
//! `cargo run --example sante_demo -- <dossier de config> <clé base64>` (la même clé dans ENTREPOT_SANTE_CLE).
use base64::Engine;
use chrono::{Datelike, Days, Local, NaiveDate, TimeZone};
use domotech_moteur::sante::{Coffre, Nuit, Objectifs, Point, Seance};

struct Hasard(u64);
impl Hasard {
    fn n(&mut self) -> f64 { self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); ((self.0 >> 33) as f64) / (1u64 << 31) as f64 }
    fn entre(&mut self, a: f64, b: f64) -> f64 { a + (b - a) * self.n() }
}

fn main() -> anyhow::Result<()> {
    let a: Vec<String> = std::env::args().collect();
    let cle: [u8; 32] = base64::engine::general_purpose::STANDARD.decode(&a[2])?.try_into().unwrap();
    let mut c = Coffre::avec(std::path::Path::new(&a[1]).join("sante"), cle)?;
    let mut h = Hasard(42);
    let auj = Local::now().date_naive();
    let ms = |d: NaiveDate, m: f64| Local.from_local_datetime(&d.and_hms_opt(0, 0, 0).unwrap()).unwrap().timestamp_millis() + (m * 60_000.0) as i64;
    let j = &mut c.donnees.iphone;
    for i in (0..400u64).rev() {
        let d = auj - Days::new(i);
        let forme = 1.0 - i as f64 / 1600.0;
        let we = d.weekday().num_days_from_monday() >= 5;
        let part = if i == 0 { 0.6 } else { 1.0 };
        let mut met = |k: &str, v: f64| { j.jours.entry(k.into()).or_default().insert(d, v); };
        let pas = h.entre(if we { 6500.0 } else { 5200.0 }, if we { 15500.0 } else { 11000.0 }) * forme * part;
        met("steps", pas.round()); met("distance", pas * 0.74); met("active_kcal", pas * 0.048 + h.entre(40.0, 190.0) * part); met("active_min", (pas / 260.0).round()); met("stand_hours", (h.entre(9.0, 14.0) * part).floor()); met("floors", h.entre(2.0, 16.0).floor());
        met("hr_resting", h.entre(53.0, 57.0) + (1.0 - forme) * 30.0); met("hrv_sdnn", h.entre(44.0, 64.0) * forme); met("resp_rate", h.entre(13.4, 14.8)); met("spo2", h.entre(96.0, 98.6)); met("skin_temp", h.entre(35.2, 35.7));
        met("hr_avg", h.entre(68.0, 79.0)); met("hr_min", h.entre(47.0, 53.0)); met("hr_max", h.entre(118.0, 172.0)); met("daylight", h.entre(15.0, if we { 150.0 } else { 70.0 })); met("walk_speed", h.entre(4.9, 5.5)); met("headphone_noise", h.entre(62.0, 78.0));
        if i % 3 == 0 { met("weight", 74.5 - 3.1 * forme * 1.6 + h.entre(-0.35, 0.35)); met("fat_ratio", h.entre(18.0, 18.8)); }
        if i % 9 == 0 { met("systolic", h.entre(114.0, 125.0)); met("diastolic", h.entre(72.0, 79.0)); met("vo2max", 41.0 + 3.0 * forme + h.entre(-0.4, 0.4)); }
        // Une nuit : cycles d'environ 90 minutes
        let mut t = ms(d, h.entre(-75.0, -10.0)) / 1000;
        let mut n = Nuit { phases: vec![] };
        let mut tot = [0f64; 6];
        for cy in 0..5 {
            for (p, m) in [(2u8, h.entre(22.0, 38.0)), (0, h.entre(8.0, 34.0) / (1.0 + cy as f64 * 0.6)), (2, h.entre(12.0, 24.0)), (1, h.entre(8.0, 16.0) + cy as f64 * 4.0), (4, h.entre(0.5, 6.0))] {
                let f = t + (m * 60.0) as i64;
                n.phases.push((t, f, p)); tot[p as usize] += m; t = f;
            }
        }
        met("sleep_total", tot[0] + tot[1] + tot[2]); met("sleep_deep", tot[0]); met("sleep_rem", tot[1]); met("sleep_light", tot[2]); met("sleep_awake", tot[4]);
        j.nuits.insert(d, n);
        if i < 8 {
            let v: Vec<Option<f32>> = (0..24).map(|x| ((7..=22).contains(&x) && (i > 0 || x < 15)).then(|| (pas / 16.0 * h.entre(0.2, 1.8)) as f32)).collect();
            j.heures.entry("steps".into()).or_default().insert(d, v);
            for (k, a, b) in [("hr_avg", 58.0, 88.0), ("hr_min", 47.0, 57.0), ("hr_max", 90.0, 150.0)] { let l = (0..24).map(|_| Some(h.entre(a, b) as f32)).collect(); j.heures.entry(k.into()).or_default().insert(d, l); }
        }
    }
    let mut traces = vec![];
    for i in (0..395u64).step_by(3) {
        let d = auj - Days::new(i + 1);
        let (sport, km, vit) = match i % 15 { 0 | 6 => ("running", h.entre(5.0, 12.0), 10.6), 3 => ("strength", 0.0, 0.0), 9 => ("biking", h.entre(18.0, 46.0), 23.0), _ => ("hiking", h.entre(5.0, 13.0), 4.6) };
        let min = if km > 0.0 { km / vit * 60.0 } else { h.entre(38.0, 62.0) };
        let debut = ms(d, h.entre(560.0, 1080.0));
        let id = format!("demo-{i}");
        let mut s = Seance { id: id.clone(), sport: sport.into(), titre: String::new(), source: "Apple Watch".into(), debut, fin: debut + (min * 60_000.0) as i64, distance: (km > 0.0).then_some(km * 1000.0), kcal: Some(min * 9.0), denivele: None, fc_moy: Some(h.entre(122.0, 152.0)), fc_max: Some(h.entre(164.0, 183.0)), extras: Default::default(), trace: None };
        if km > 0.0 && i < 60 {
            // Boucle inventée au bord d'un lac
            let n = (min * 60.0 / 5.0) as usize;
            let r = km / std::f64::consts::TAU / 111.0;
            let pts: Vec<Point> = (0..n).map(|k| {
                let x = k as f64 / n as f64 * std::f64::consts::TAU;
                let w = 1.0 + 0.18 * (3.0 * x).sin() + 0.07 * (7.0 * x).cos();
                Point { lat: 45.895 + r * w * x.sin(), lon: 6.150 + r * w * x.cos() / 0.696, alt: Some(455.0 + 55.0 * (x * 2.0).sin() + 14.0 * (x * 9.0).sin()), fc: Some(138.0 + 26.0 * (x * 2.0 - 0.5).sin() + h.entre(-4.0, 4.0)), t: Some(debut + k as i64 * 5000) }
            }).collect();
            s.denivele = Some(domotech_moteur::sport::denivele(&pts).round());
            s.trace = Some(id.clone());
            traces.push((id.clone(), pts));
        }
        j.seances.insert(id, s);
    }
    c.donnees.objectifs = Some(Objectifs { bouger: 520.0, exercice: 30.0, debout: 12.0 });
    c.donnees.recu = Some(Local::now().timestamp_millis());
    c.donnees.resume = "400 jours, 132 séances".into();
    for (n, p) in &traces { c.garde_trace(n, p)?; }
    c.garde()
}

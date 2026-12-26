//! Calendrimoi pour l'appli Swift : tout est calculé par le moteur, en JSON.

use anyhow::{anyhow, bail, Context, Result};
use chrono::{Duration, Local, NaiveDate, NaiveDateTime};
use entrepot::calendar::{self, Cal, Error, Event, Occ, Opened, Rrule, Snapshot};
use entrepot::calform::{self, propose, Cache, Editor};
use entrepot::calsettings::{self, Settings};
use entrepot::store::{Source, Store};
use entrepot::travel::{self, Mode};
use entrepot::{calfmt, habits, phrase};
use serde_json::{json, Value};
use std::sync::Mutex;

#[derive(Default)]
pub struct Agenda {
    cache: Mutex<Cache>,
    /// Mot de passe entré sans être retenu.
    session: Mutex<Option<String>>,
}

type Pret = (std::sync::Arc<Snapshot>, std::sync::Arc<Vec<Event>>, Settings);

impl Agenda {
    /// Dernière sauvegarde du téléphone, ouverte ; `None` : rien reçu.
    fn ouvre(&self, store: &Store) -> Option<Result<Opened, Error>> {
        let chemin = store.latest(Source::Calendrimoi)?;
        let mdp = self.session.lock().unwrap().clone().or_else(calendar::saved_password);
        Some(match mdp {
            Some(m) => calendar::open(&chemin, &m),
            None => Err(Error::WrongPassword),
        })
    }

    fn pret(&self, store: &Store) -> Result<Pret> {
        let o = self.ouvre(store).context("aucune sauvegarde de Calendrimoi")?.map_err(|e| anyhow!("{e}"))?;
        let set = calsettings::get();
        let mut c = self.cache.lock().unwrap();
        c.update(&o.2, &set);
        Ok((c.snap.clone(), c.events.clone(), set))
    }

    fn editeur(&self, a: &Value) -> Result<Editor> { serde_json::from_value(a["editeur"].clone()).context("formulaire illisible") }

    pub fn appel(&self, m: &str, a: &Value, store: &Store) -> Result<Value> {
        let t = |k: &str| a[k].as_str().unwrap_or("").to_string();
        let jour = |k: &str| a[k].as_str().and_then(|d| d.parse::<NaiveDate>().ok());
        let auj = crate::tableau::aujourdhui();
        match m {
            "etat" => return Ok(self.etat(store)),
            "motdepasse" => {
                let chemin = store.latest(Source::Calendrimoi).context("aucune sauvegarde de Calendrimoi")?;
                calendar::open(&chemin, &t("mdp")).map_err(|e| anyhow!("{e}"))?;
                *self.session.lock().unwrap() = Some(t("mdp"));
                let retenu = a["retenir"] == true && calendar::remember_password(&t("mdp"));
                return Ok(json!({ "retenu": retenu }));
            }
            "repetition" => return Ok(json!(Rrule::parse(&self.editeur(a)?.rule()).map(|r| r.describe()))),
            "adresses" => {
                let q = t("texte");
                let pres = (!t("pres").is_empty()).then(|| travel::locate(&t("pres"))).flatten();
                return Ok(json!(travel::suggest(&q, pres.as_ref()).into_iter().map(|p| { travel::remember(&p); p.label }).collect::<Vec<_>>()));
            }
            _ => {}
        }
        let (snap, events, set) = self.pret(store)?;
        let maintenant = Local::now().naive_local();
        let trouve = |uid: &str| events.iter().find(|e| e.uid == uid).cloned().context("ce rendez-vous n'existe plus");
        let sur_tel = |uid: &str| snap.events.iter().any(|e| e.uid == uid);
        Ok(match m {
            "jours" => {
                let (du, au) = (jour("du").context("du")?, jour("au").context("au")?);
                if (au - du).num_days() > 800 { bail!("période trop longue"); }
                let mut c = self.cache.lock().unwrap();
                let attente = c.waiting.clone();
                let d = c.days(du, au);
                Value::Object(d.iter().map(|(d, l)| (d.to_string(), l.iter().map(|o| occ(o, &attente, &set, &snap)).collect())).collect())
            }
            "cherche" => {
                let mut c = self.cache.lock().unwrap();
                let attente = c.waiting.clone();
                c.search(&t("texte")).iter().take(200).map(|o| occ(o, &attente, &set, &snap)).collect()
            }
            "phrase" => self.phrase(a, &snap, &set, auj, maintenant)?,
            "nouveau" => {
                let j = jour("jour").unwrap_or(auj);
                let ed = match a["heure"].as_u64() { Some(h) => Editor::new(&snap, j.and_hms_opt(h.min(23) as u32, 0, 0).unwrap()), None => Editor::on_day(&snap, j) };
                json!(ed)
            }
            "modifie" => { let e = trouve(&t("uid"))?; json!(Editor::edit(&e, sur_tel(&e.uid), jour("date"))) }
            "copie" => {
                let e = trouve(&t("uid"))?;
                let debut: NaiveDateTime = calendar::datetime(&t("debut")).unwrap_or(e.start);
                let cal = snap.calendars.iter().find(|c| c.id == e.calendar && c.can_edit()).or(snap.calendars.iter().find(|c| c.id == snap.default_calendar && c.can_edit())).or(snap.calendars.iter().find(|c| c.can_edit()));
                json!(Editor::copy_of(&Event { rrule: String::new(), ..e }, debut, cal.context("aucun calendrier modifiable")?.id))
            }
            "enregistre" => {
                let mut ed = self.editeur(a)?;
                let e = ed.build(&snap).map_err(|m| anyhow!(m))?;
                let cal = snap.calendars.iter().find(|c| c.id == e.calendar);
                if !cal.is_some_and(Cal::can_edit) { bail!("Ce calendrier ne peut pas être modifié."); }
                ed.save(&snap).context("enregistrement impossible")?;
                json!({ "jour": e.start.date(), "texte": format!("« {} » enregistré : {} · {}.", e.title, calfmt::day_long(e.start.date()), calfmt::when_label(&e)) })
            }
            "supprime" => {
                let e = trouve(&t("uid"))?;
                if !snap.calendars.iter().find(|c| c.id == e.calendar).is_some_and(Cal::can_edit) { bail!("Ce calendrier est en lecture seule."); }
                match (t("portee").as_str(), jour("date")) {
                    ("date", Some(d)) => calendar::delete_occurrence(&e, d),
                    ("suite", Some(d)) => calendar::delete_following(&e, d, sur_tel(&e.uid)),
                    ("tout", _) => calendar::delete_event(&e.uid, sur_tel(&e.uid)),
                    _ => bail!("que supprimer ?"),
                }
                Value::Null
            }
            "lieux" => {
                let q = phrase::fold_text(t("texte").trim());
                if q.chars().count() < 2 { return Ok(json!([])); }
                let c = self.cache.lock().unwrap();
                let mut l: Vec<String> = c.places.iter().filter(|p| { let f = phrase::fold_text(p); f != q && (f.starts_with(&q) || f.split([' ', ',', '-', '\'']).any(|w| w.starts_with(&q))) }).take(3).cloned().collect();
                for v in phrase::cities_starting(&q, 4) { if !l.iter().any(|x| phrase::fold_text(x) == phrase::fold_text(v)) { l.push(v.into()); } }
                json!(l)
            }
            "trajet" => {
                let de = travel::departure(&t("de"), set.home(&snap)).to_string();
                let mode = set.mode(&snap, &t("mode"));
                let r = travel::estimate(&de, &t("a"), mode).map_err(|m| anyhow!(m))?;
                let debut = calendar::datetime(&t("debut"));
                let duree = calfmt::duration(r.minutes);
                json!({ "texte": format!("{duree} {} · {} km{}", match mode { Mode::Car => "de route", Mode::Bike => "à vélo", Mode::Foot => "à pied" }, r.km, if r.by_road { "" } else { " (estimation à vol d'oiseau)" }),
                    "depart": debut.map(|d| format!("Partir vers {}", calfmt::hm(travel::leave_at(d, r.minutes)))), "lien": travel::map_url(&de, &t("a"), mode), "lat": r.to.lat, "lon": r.to.lon, "de": de })
            }
            "reglages" => {
                calsettings::update(|s| {
                    if let Some(x) = a["rappels"].as_bool() { s.reminders = x; }
                    if let Some(x) = a["depart"].as_bool() { s.leave = Some(x); }
                    if let Some(x) = a["avance"].as_bool() { s.early = Some(x); }
                    if let Some(x) = a["maison"].as_str() { s.home = (!x.trim().is_empty()).then(|| x.trim().to_string()); }
                    if let Some(x) = a["mode"].as_str() { s.mode = Some(x.to_string()); }
                    if let (Some(id), Some(x)) = (a["calendrier"].as_i64(), a["montre"].as_bool()) { s.shown.insert(id, x); }
                });
                self.etat(store)
            }
            _ => bail!("méthode inconnue : cal.{m}"),
        })
    }

    fn etat(&self, store: &Store) -> Value {
        let o = match self.ouvre(store) {
            None => return json!({ "etat": "vide" }),
            Some(Err(Error::WrongPassword)) => return json!({ "etat": "motdepasse" }),
            Some(Err(e)) => return json!({ "etat": "erreur", "erreur": e.to_string() }),
            Some(Ok(o)) => o,
        };
        let pris = calendar::acknowledge(&o.2);
        let set = calsettings::get();
        let mut s = (*o.2).clone();
        set.apply(&mut s);
        json!({
            "etat": "pret", "cree": s.created, "pris": pris, "attente": calendar::waiting_uids(&s).len(), "peutAjouter": s.calendars.iter().any(Cal::can_edit),
            "calendriers": s.calendars.iter().map(|c| json!({ "id": c.id, "nom": c.name, "couleur": c.color, "visible": c.visible, "modifiable": c.can_edit() })).collect::<Vec<_>>(),
            "rappels": set.reminders, "depart": set.leave(&s), "avance": set.early(&s), "maison": set.home(&s), "mode": set.mode(&s, "").id(), "retenu": calendar::saved_password().is_some(),
            "couleurs": calform::COLORS.iter().map(|c| json!({ "couleur": c.0, "nom": c.1 })).collect::<Vec<_>>(),
            "choixRappels": rappels(&calfmt::REMINDERS_QUICK, &calfmt::REMINDERS_MORE, false), "choixRappelsJournee": rappels(&calfmt::REMINDERS_ALL_DAY, &[], true),
        })
    }

    fn phrase(&self, a: &Value, snap: &Snapshot, set: &Settings, auj: NaiveDate, maintenant: NaiveDateTime) -> Result<Value> {
        let texte = a["texte"].as_str().unwrap_or("");
        let choisi = a["jour"].as_str().and_then(|d| d.parse().ok()).unwrap_or(auj);
        let hab = self.cache.lock().unwrap().habits.clone();
        let lu = phrase::parse_cached(texte);
        let ville = phrase::city_being_typed(texte);
        let vide = texte.trim().is_empty();
        let habitude = a["habitude"] != false;
        // Idées : la ville qu'on écrit, sinon les rendez-vous habituels
        let lettres: Vec<char> = texte.chars().collect();
        let (genre, idees) = match &ville {
            Some((i, l)) => ("Ville :", l.iter().map(|c| json!({ "nom": c, "detail": "", "phrase": format!("{}{c} ", lettres[..*i].iter().collect::<String>()) })).collect::<Vec<_>>()),
            None => (if vide { "Vos habitudes :" } else if lu.title.is_empty() { "C'est peut-être :" } else { "Compléter :" },
                habits::suggest(&hab, &lu, maintenant, 5).into_iter().map(|h| {
                    let heure = h.usual_time.filter(|_| lu.time.is_none() && !h.all_day).map(calfmt::clock);
                    let duree = (h.duration_min > 0 && !h.all_day).then(|| calfmt::duration(h.duration_min));
                    let reste = lu.spans.iter().map(|s| lettres[s.clone()].iter().collect::<String>().trim().to_string()).collect::<Vec<_>>().join(" ");
                    let a = heure.as_ref().filter(|_| !vide).map(|t| format!("à {t}")).unwrap_or_default();
                    let phrase = [h.title.as_str(), &reste, &a].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" ") + " ";
                    json!({ "nom": h.title, "detail": heure.iter().chain(duree.iter()).cloned().collect::<Vec<_>>().join(" · "),
                        "phrase": phrase })
                }).collect()),
        };
        let p = propose(snap, &hab, choisi, &lu, habitude, maintenant);
        let mut o = json!({ "genre": genre, "idees": idees, "zones": lu.spans.iter().map(|s| [s.start, s.end]).collect::<Vec<_>>(), "conseils": lu.hints, "vide": vide });
        if !p.predicted.is_empty() {
            o["prevu"] = json!(p.predicted.iter().map(|w| if w.starts_with("le ") { w.clone() } else { format!("à {w}") }).collect::<Vec<_>>().join(" "));
        }
        if vide { return Ok(o); }
        match p.editor.build(snap) {
            Ok(e) => {
                o["titre"] = json!(e.title);
                o["quand"] = json!(format!("{} · {}", calfmt::day_long(e.start.date()), calfmt::when_label(&e)));
                o["repetition"] = json!(Rrule::parse(&e.rrule).map(|r| r.describe()));
                o["lieu"] = json!(e.location);
                o["depart"] = json!(e.departure);
                o["mode"] = json!(set.mode(snap, &e.travel_mode).id());
                o["debut"] = json!((!e.all_day).then_some(e.start));
                o["lieuFini"] = json!(ville.is_none());
                o["rappels"] = json!(e.reminders.iter().map(|m| calfmt::reminder(*m, e.all_day)).collect::<Vec<_>>());
                o["commeDHabitude"] = json!(p.from_habit);
                o["editeur"] = json!(p.editor);
            }
            Err(m) => o["manque"] = json!(if p.parsed.title.is_empty() { "Ajoutez un titre, par exemple « Dentiste ».".to_string() } else { m }),
        }
        Ok(o)
    }
}

fn rappels(a: &[i32], b: &[i32], journee: bool) -> Vec<Value> {
    let mut l: Vec<i32> = a.iter().chain(b).copied().collect();
    if !journee { l.sort(); }
    l.into_iter().map(|m| json!({ "minutes": m, "nom": calfmt::reminder(m, journee) })).collect()
}

fn occ(o: &Occ, attente: &std::collections::HashSet<String>, set: &Settings, snap: &Snapshot) -> Value {
    let e = &o.event;
    let (_, dernier) = o.days();
    json!({
        "uid": e.uid, "titre": e.title, "lieu": e.location, "notes": e.notes, "journee": e.all_day, "debut": o.start, "fin": o.end, "jour": o.start.date(), "dernier": dernier,
        "couleur": o.color(), "calendrier": o.cal.as_ref().map(|c| c.name.clone()), "ferie": o.is_holiday(), "attente": attente.contains(&e.uid),
        "modifiable": o.cal.as_ref().is_some_and(Cal::can_edit), "serie": !e.rrule.is_empty(), "repetition": Rrule::parse(&e.rrule).map(|r| r.describe()),
        "quand": calfmt::when(e.all_day, o.start, o.end), "jourLong": calfmt::day_long(o.start.date()), "relatif": calfmt::relative(o.start, o.end, e.all_day, Local::now().naive_local()),
        "rappels": e.reminders.iter().map(|m| calfmt::reminder(*m, e.all_day)).collect::<Vec<_>>(), "depart": travel::departure(&e.departure, set.home(snap)), "mode": set.mode(snap, &e.travel_mode).id(),
    })
}

/// Prochains rendez-vous (page d'accueil).
pub fn prochains(ag: &Agenda, store: &Store, n: usize) -> Value {
    let Ok((snap, events, set)) = ag.pret(store) else { return json!([]) };
    let maintenant = Local::now().naive_local();
    let auj = crate::tableau::aujourdhui();
    let attente = ag.cache.lock().unwrap().waiting.clone();
    calendar::occurrences(&snap, &events, auj, auj + Duration::days(30)).iter().filter(|o| o.end > maintenant && !o.is_holiday()).take(n).map(|o| occ(o, &attente, &set, &snap)).collect()
}

/// Rendez-vous copiés dans le calendrier de l'iPhone : un mois en arrière, un an en avant, chaque date d'une série à part.
/// Sans les jours fériés ni les abonnements (l'iPhone a les siens).
pub fn pour_iphone(ag: &Agenda, store: &Store) -> Result<Value> {
    let (snap, events, _) = ag.pret(store)?;
    let auj = Local::now().date_naive();
    Ok(calendar::occurrences(&snap, &events, auj - Duration::days(30), auj + Duration::days(365)).iter()
        .filter(|o| !o.is_holiday() && o.cal.as_ref().is_some_and(|c| c.kind != "SUBSCRIPTION"))
        .take(4000)
        .map(|o| {
            let e = &o.event;
            let f = |d: NaiveDateTime| d.format("%Y-%m-%dT%H:%M").to_string();
            // Journée entière : le dernier jour compris, comme dans le calendrier d'Apple
            let fin = if e.all_day { o.days().1.and_time(Default::default()) } else { o.end };
            json!({ "cle": format!("{}|{}", e.uid, f(o.start)), "titre": e.title, "lieu": e.location, "notes": e.notes, "journee": e.all_day, "debut": f(o.start), "fin": f(fin), "rappels": e.reminders })
        }).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Une vraie sauvegarde de test : lue, une phrase ajoutée, retrouvée, modifiée puis supprimée.
    #[test]
    fn calendrier_de_bout_en_bout() {
        let t = tempfile::tempdir().unwrap();
        // Jamais le vrai trousseau dans un test (macOS ouvrirait sa fenêtre et le test l'attendrait)
        unsafe { std::env::set_var("ENTREPOT_CALENDRIER_MDP", "test-calendrier") };
        let store = Store::new(t.path().join("racine"));
        store.ensure().unwrap();
        calendar::init(t.path());
        calsettings::init(t.path());
        let ag = Agenda::default();
        let dans = Local::now().date_naive() + Duration::days(20);
        let d = dans.to_string();
        assert_eq!(ag.appel("etat", &json!({}), &store).unwrap()["etat"], "vide");
        let data = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../bureau/tests/testdata/calendrimoi-essai.sauvegarde")).unwrap();
        store.put_bytes(Source::Calendrimoi, "Calendrimoi-2026-12-20.sauvegarde", &data, None).unwrap();
        assert!(ag.appel("motdepasse", &json!({ "mdp": "faux" }), &store).is_err());
        let e = ag.appel("etat", &json!({}), &store).unwrap();
        assert_eq!(e["etat"], "pret", "{e}");
        let p = ag.appel("phrase", &json!({ "texte": format!("Dentiste le {} à 9h30", dans.format("%d/%m/%Y")), "jour": Local::now().date_naive() }), &store).unwrap();
        assert_eq!(p["titre"], "Dentiste", "{p}");
        let r = ag.appel("enregistre", &json!({ "editeur": p["editeur"] }), &store).unwrap();
        assert_eq!(r["jour"], d);
        let j = ag.appel("jours", &json!({ "du": d, "au": d }), &store).unwrap();
        let o = &j[&d][0];
        assert_eq!((o["titre"].as_str(), o["attente"].as_bool()), (Some("Dentiste"), Some(true)));
        // L'iPhone reçoit le même rendez-vous, une fois
        let i = pour_iphone(&ag, &store).unwrap();
        let mien: Vec<_> = i.as_array().unwrap().iter().filter(|x| x["cle"].as_str().unwrap().starts_with(o["uid"].as_str().unwrap())).collect();
        assert_eq!(mien.len(), 1);
        assert_eq!((mien[0]["titre"].as_str(), mien[0]["debut"].as_str()), (Some("Dentiste"), Some(format!("{d}T09:30").as_str())));
        let mut ed = ag.appel("modifie", &json!({ "uid": o["uid"] }), &store).unwrap();
        ed["title"] = json!("Dentiste (contrôle)");
        ag.appel("enregistre", &json!({ "editeur": ed }), &store).unwrap();
        assert_eq!(ag.appel("cherche", &json!({ "texte": "contrôle" }), &store).unwrap().as_array().unwrap().len(), 1);
        ag.appel("supprime", &json!({ "uid": o["uid"], "portee": "tout" }), &store).unwrap();
        assert!(ag.appel("jours", &json!({ "du": d, "au": d }), &store).unwrap().as_object().unwrap().is_empty());
        assert!(ag.appel("jours", &json!({ "du": "2000-01-01", "au": d }), &store).is_err());
    }
}

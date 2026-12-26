import Charts
import MapKit
import SwiftUI

enum SportUI {
    static func symbole(_ s: String) -> String {
        ["running": "figure.run", "treadmill": "figure.run", "trail": "figure.run", "walking": "figure.walk", "hiking": "figure.hiking", "cycling": "figure.outdoor.cycle", "biking": "figure.outdoor.cycle", "mtb": "figure.outdoor.cycle", "bmx": "figure.outdoor.cycle", "indoor_cycling": "figure.indoor.cycle",
         "swimming": "figure.pool.swim", "strength": "figure.strengthtraining.traditional", "weightlifting": "figure.strengthtraining.traditional", "street_workout": "figure.strengthtraining.functional", "hiit": "figure.highintensity.intervaltraining", "yoga": "figure.yoga", "pilates": "figure.pilates",
         "elliptical": "figure.elliptical", "rowing": "figure.rower", "football": "figure.soccer", "basketball": "figure.basketball", "tennis": "figure.tennis", "badminton": "figure.badminton", "climbing": "figure.climbing", "boxing": "figure.boxing", "dancing": "figure.dance", "skiing": "figure.skiing.downhill", "skateboard": "figure.skating", "roller": "figure.skating", "kayak": "figure.outdoor.rowing"][s] ?? "figure.mixed.cardio"
    }
    /// Course et marche : min/km ; le reste : km/h.
    static func allure(_ sport: String, km: Double, minutes: Double) -> String? {
        guard km > 0.05, minutes > 0 else { return nil }
        if ["running", "treadmill", "trail", "walking", "hiking"].contains(sport) {
            let s = Int((minutes * 60 / km).rounded())
            return "\(s / 60)'\(String(format: "%02d", s % 60))\"/km"
        }
        return "\(nombre(km / minutes * 60, 1)) km/h"
    }
}

struct Sport: View {
    @Bindable var m = Modele.ici
    @AppStorage("periodeSport") private var periode = "month"
    @AppStorage("chiffreSport") private var chiffre = "minutes"
    @State private var jour = Jour.aujourdhui
    @State private var sport = ""
    @State private var r = J()
    @State private var records = J()
    @State private var chemin: [String] = []

    private static let chiffres = [("minutes", "Durée"), ("km", "Distance"), ("kcal", "Calories"), ("seances", "Séances")]
    private var c: Color { Teinte.page(.sport) }

    var body: some View {
        NavigationStack(path: $chemin) {
            Group {
                if r.nul && m.etat.sante.ouvert.b { ProgressView().frame(maxWidth: .infinity, maxHeight: .infinity) }
                else if r.connus.l.isEmpty { SansSante(quoi: "vos séances de sport") }
                else { page }
            }
            .navigationTitle("Sport")
            .navigationDestination(for: String.self) { Seance(id: $0) }
        }
        .task(id: "\(periode) \(Jour.texte(jour)) \(sport) \(m.vSante)") {
            #if DEBUG
            if let p = Essai.lit("PERIODE") { periode = p }
            #endif
            var a: [String: Any] = ["periode": periode, "date": Jour.texte(jour)]
            if !sport.isEmpty { a["sport"] = sport }
            if let x = try? await Moteur.appel("sport.bilan", a) { if !Task.isCancelled { r = x } } else { r = J([String: Any]()) }
            #if DEBUG
            if Essai.lit("SEANCE") != nil, chemin.isEmpty, let s = r.seances.l.first(where: { $0.trace.b }) ?? r.seances.l.first { chemin = [s.id.t] }
            #endif
        }
        .task(id: m.vSante) { records = (try? await Moteur.appel("sport.records")) ?? J() }
        .onChange(of: m.seanceVoulue, initial: true) { _, s in if let s { chemin = [s]; m.seanceVoulue = nil } }
    }

    private var page: some View {
        Defile {
            HStack(spacing: 12) {
                Picker("Période", selection: $periode) { Text("Semaine").tag("week"); Text("Mois").tag("month"); Text("Année").tag("year") }.pickerStyle(.segmented).labelsHidden().fixedSize()
                if r.connus.l.count > 1 || !sport.isEmpty {
                    Picker("Sport", selection: $sport) { Text("Tous les sports").tag(""); ForEach(r.connus.l, id: \.sport.t) { Text($0.nom.t).tag($0.sport.t) } }.labelsHidden().fixedSize()
                }
                Spacer()
            }
            Navigation(titre: r.titre.t, dernier: (r.au.dt ?? .now) >= Jour.aujourdhui, bouge: { d in jour = min(Jour.aujourdhui, Jour.plus(jour, d, ["week": .weekOfYear, "month": .month][periode] ?? .year)) }, aujourdhui: { jour = Jour.aujourdhui })
            Grille(mini: 165) {
                kpi("Séances", r.total.seances.n, r.avant.seances.n, nombre(r.total.seances.n))
                kpi("Durée", r.total.minutes.n, r.avant.minutes.n, duree(minutes: r.total.minutes.n))
                if r.total.km.n > 0 || r.avant.km.n > 0 { kpi("Distance", r.total.km.n, r.avant.km.n, "\(nombre(r.total.km.n, 1)) km") }
                if r.total.kcal.n > 0 || r.avant.kcal.n > 0 { kpi("Calories", r.total.kcal.n, r.avant.kcal.n, "\(nombre(r.total.kcal.n)) kcal") }
                if r.total.denivele.n > 0 || r.avant.denivele.n > 0 { kpi("Dénivelé positif", r.total.denivele.n, r.avant.denivele.n, "\(nombre(r.total.denivele.n)) m") }
            }
            Carte {
                Picker("Montrer", selection: $chiffre) { ForEach(Self.chiffres, id: \.0) { Text($0.1).tag($0.0) } }.pickerStyle(.segmented).labelsHidden().fixedSize()
                BarresSport(r: r, chiffre: chiffre, annee: periode == "year", couleur: c).frame(height: 220)
            }
            if r.sports.l.count > 1 {
                Carte(titre: "Par sport") {
                    ForEach(r.sports.l, id: \.sport.t) { s in
                        VStack(alignment: .leading, spacing: 4) {
                            HStack {
                                Image(systemName: SportUI.symbole(s.sport.t)).foregroundStyle(c).frame(width: 22)
                                Text(s.nom.t)
                                Spacer()
                                Text([nombre(s.total.seances.n) + (s.total.seances.i > 1 ? " séances" : " séance"), duree(minutes: s.total.minutes.n), s.total.km.n > 0.05 ? "\(nombre(s.total.km.n, 1)) km" : nil].compactMap { $0 }.joined(separator: " · ")).foregroundStyle(.secondary).monospacedDigit()
                            }
                            GeometryReader { g in ZStack(alignment: .leading) { Capsule().fill(Teinte.piste); Capsule().fill(c).frame(width: max(5, g.size.width * s.total.minutes.n / max(1, r.total.minutes.n))) } }.frame(height: 5)
                        }
                    }
                }
            }
            Carte(titre: "Séances") {
                if r.seances.l.isEmpty { Text("Aucune séance sur cette période.").foregroundStyle(.secondary) }
                LazyVStack(spacing: 0) {
                    ForEach(r.seances.l, id: \.id.t) { s in NavigationLink(value: s.id.t) { LigneSeance(s: s) }.buttonStyle(.plain); if s.id.t != r.seances.l.last?.id.t { Divider() } }
                }
            }
            if !records.l.isEmpty {
                TitreGroupe("Records")
                Grille(mini: 300) {
                    ForEach(records.l.filter { sport.isEmpty || $0.sport.t == sport }.prefix(6), id: \.sport.t) { x in
                        Carte(titre: x.nom.t, symbole: SportUI.symbole(x.sport.t), couleur: c, note: x.seances.i > 1 ? "\(x.seances.i) séances" : "1 séance") {
                            ForEach(x.records.l, id: \.nom.t) { y in
                                NavigationLink(value: y.id.t) {
                                    HStack { Text(y.nom.t).foregroundStyle(.secondary); Spacer(); Text(y.unite.t == "min" ? duree(minutes: y.valeur.n) : "\(nombre(y.valeur.n, y.unite.t == "km" ? 1 : 0)) \(y.unite.t)").fontWeight(.medium); Text(y.debut.dt.map { Jour.ecrit($0, "MMM yyyy") } ?? "").font(.caption).foregroundStyle(.secondary).frame(width: 74, alignment: .trailing) }.contentShape(Rectangle())
                                }.buttonStyle(.plain)
                            }
                        }
                    }
                }
            }
        }
    }

    private func kpi(_ nom: String, _ v: Double, _ avant: Double, _ t: String) -> some View {
        Carte {
            VStack(alignment: .leading, spacing: 3) {
                Text(nom).font(.callout).foregroundStyle(.secondary)
                Text(t).font(.title2.weight(.semibold)).monospacedDigit().lineLimit(1).minimumScaleFactor(0.7)
                if avant > 0 { Evolution(v: v / avant - 1, sens: 0).help("Par rapport à \(r.precedent.t)") } else { Text(" ").font(.caption) }
            }
        }
    }
}

struct BarresSport: View {
    let r: J
    let chiffre: String
    let annee: Bool
    let couleur: Color
    @State private var vu: Date?
    private func texte(_ t: J) -> String {
        switch chiffre { case "minutes": return duree(minutes: t.minutes.n); case "km": return "\(nombre(t.km.n, 1)) km"; case "kcal": return "\(nombre(t.kcal.n)) kcal"; default: return "\(t.seances.i) séance\(t.seances.i > 1 ? "s" : "")" }
    }
    var body: some View {
        let u: Calendar.Component = annee ? .month : .day
        let div = chiffre == "minutes" ? 60.0 : 1
        Chart {
            ForEach(Array(r.barres.l.enumerated()), id: \.offset) { _, b in
                BarMark(x: .value("Date", b.date.dt ?? .now, unit: u), y: .value("Valeur", b.total[chiffre].n / div), width: .ratio(0.7)).foregroundStyle(couleur).cornerRadius(4)
            }
            if let vu, let b = r.barres.l.first(where: { Jour.cal.dateInterval(of: u, for: $0.date.dt ?? .now)?.contains(vu) ?? false }), b.total.seances.i > 0 {
                RuleMark(x: .value("Date", b.date.dt ?? .now, unit: u)).foregroundStyle(Color.secondary.opacity(0.4)).annotation(position: .top, spacing: 0, overflowResolution: .init(x: .fit(to: .chart), y: .fit(to: .chart))) {
                    Bulle(titre: Jour.ecrit(b.date.dt ?? .now, annee ? "MMMM yyyy" : "EEEE d MMMM").maj, lignes: [texte(b.total)])
                }
            }
        }
        .chartYAxisLabel(["minutes": "heures", "km": "km", "kcal": "kcal"][chiffre] ?? "séances")
        .chartYAxis { AxisMarks { AxisGridLine().foregroundStyle(Teinte.trait); AxisValueLabel() } }
        .chartXAxis {
            if annee { AxisMarks(values: .stride(by: .month)) { AxisValueLabel(format: .dateTime.month(.abbreviated), centered: true) } }
            else if r.barres.l.count <= 7 { AxisMarks(values: .stride(by: .day)) { AxisValueLabel(format: .dateTime.weekday(.abbreviated), centered: true) } }
            else { AxisMarks(values: .stride(by: .day, count: 5)) { AxisValueLabel(format: .dateTime.day()) } }
        }
        .modifier(Survol(date: $vu))
    }
}

struct LigneSeance: View {
    let s: J
    var body: some View {
        HStack(spacing: 12) {
            Image(systemName: SportUI.symbole(s.sport.t)).font(.title3).foregroundStyle(Teinte.page(.sport)).frame(width: 34, height: 34).background(Teinte.page(.sport).opacity(0.13), in: .circle)
            VStack(alignment: .leading, spacing: 1) {
                Text(s.nom.t).fontWeight(.medium).lineLimit(1)
                Text(s.debut.dt.map { "\(Jour.court($0)) à \(Jour.ecrit($0, "HH:mm"))".maj } ?? "").font(.caption).foregroundStyle(.secondary)
            }
            Spacer()
            if s.trace.b { Image(systemName: "map").foregroundStyle(.tertiary).help("Tracé enregistré") }
            Text([s.km.n > 0.05 ? "\(nombre(s.km.n, 2)) km" : nil, duree(minutes: s.minutes.n), s.kcal.n > 0 ? "\(nombre(s.kcal.n)) kcal" : nil].compactMap { $0 }.joined(separator: " · ")).monospacedDigit().foregroundStyle(.secondary)
            Image(systemName: "chevron.right").foregroundStyle(.tertiary)
        }.padding(.vertical, 9).contentShape(Rectangle()).accessibilityElement(children: .combine)
    }
}

/// Une séance : carte, chiffres, profil, kilomètres, zones.
struct Seance: View {
    let id: String
    @State private var s = J()
    @State private var pts: [Pt] = []
    @State private var erreur: String?
    @State private var vu: Double?

    struct Pt: Identifiable { let id: Int; let c: CLLocationCoordinate2D; let km: Double; let alt, fc, vit: Double? }
    private static let zones: [(String, UInt32, UInt32)] = [("Très facile", 0x9fb9d8, 0x6d87a8), ("Facile", 0x5f93cf, 0x4f86c6), ("Modéré", 0x1f9e78, 0x26a883), ("Soutenu", 0xe58a1f, 0xe08a2a), ("Maximum", 0xd4403a, 0xe5605a)]

    var body: some View {
        Defile(retour: true) {
            if let erreur { Text(erreur).foregroundStyle(.secondary) }
            if !s.nul {
                VStack(alignment: .leading, spacing: 2) {
                    Text(s.nom.t).font(.title.bold())
                    Text(s.debut.dt.map { Jour.ecrit($0, "EEEE d MMMM yyyy, HH:mm").maj } ?? "").foregroundStyle(.secondary)
                }
                Grille(mini: 140) {
                    chiffre("Durée", duree(minutes: s.minutes.n))
                    if s.km.n > 0.05 { chiffre("Distance", "\(nombre(s.km.n, 2)) km") }
                    if let a = SportUI.allure(s.sport.t, km: s.km.n, minutes: s.minutes.n) { chiffre(a.hasSuffix("/km") ? "Allure" : "Vitesse", a) }
                    if s.kcal.n > 0 { chiffre("Calories", "\(nombre(s.kcal.n)) kcal") }
                    if s.fcMoy.n > 0 { chiffre("Pouls moyen", "\(nombre(s.fcMoy.n)) bpm") }
                    if s.fcMax.n > 0 { chiffre("Pouls max", "\(nombre(s.fcMax.n)) bpm") }
                    if s.denivele.n > 0 { chiffre("Dénivelé positif", "\(nombre(s.denivele.n)) m") }
                    ForEach(s.extras.l, id: \.nom.t) { chiffre($0.nom.t, $0.valeur.t) }
                }
                if pts.count > 1 {
                    carte.frame(height: 380).clipShape(.rect(cornerRadius: 14))
                    profil("Altitude", "m", Teinte.serie(5), pts.compactMap { p in p.alt.map { (p.km, $0) } }, aire: true)
                    profil("Pouls", "bpm", Teinte.serie(7), pts.compactMap { p in p.fc.map { (p.km, $0) } })
                    profil("Vitesse", "km/h", Teinte.serie(0), pts.compactMap { p in p.vit.map { (p.km, $0) } })
                }
                Grille(mini: 340) {
                    if !s.kilometres.l.isEmpty { kilometres }
                    if !s.zones.nul { zones }
                }
                if !s.source.t.isEmpty { Text("Enregistré par \(s.source.t)").font(.caption).foregroundStyle(.secondary) }
            }
        }
        .navigationTitle(s.genre.s ?? "Séance")
        .task(id: id) {
            do {
                let x = try await Moteur.appel("sport.seance", ["id": id])
                pts = x.points.l.enumerated().map { i, p in Pt(id: i, c: .init(latitude: p[0].n, longitude: p[1].n), km: p[2].n / 1000, alt: p[3].d, fc: p[4].d, vit: p[5].d) }
                s = x
            } catch { erreur = error.localizedDescription }
        }
    }

    private func chiffre(_ nom: String, _ v: String) -> some View {
        Carte { VStack(alignment: .leading, spacing: 2) { Text(nom).font(.caption).foregroundStyle(.secondary); Text(v).font(.title3.weight(.semibold)).monospacedDigit().lineLimit(1).minimumScaleFactor(0.7) } }
    }

    private var carte: some View {
        Map {
            MapPolyline(coordinates: pts.map(\.c)).stroke(Teinte.page(.sport), style: StrokeStyle(lineWidth: 4, lineCap: .round, lineJoin: .round))
            if let a = pts.first, let z = pts.last {
                Annotation("Départ", coordinate: a.c) { Circle().fill(Teinte.bien).stroke(.white, lineWidth: 2).frame(width: 13, height: 13) }
                Annotation("Arrivée", coordinate: z.c) { Circle().fill(Teinte.mal).stroke(.white, lineWidth: 2).frame(width: 13, height: 13) }
            }
            if let vu, let p = pts.min(by: { abs($0.km - vu) < abs($1.km - vu) }) { Annotation("", coordinate: p.c) { Circle().fill(.tint).stroke(.white, lineWidth: 3).frame(width: 16, height: 16) } }
        }.mapStyle(.standard(elevation: .flat, pointsOfInterest: .excludingAll))
    }

    /// Profil le long du parcours : survoler montre l'endroit sur la carte.
    @ViewBuilder private func profil(_ nom: String, _ u: String, _ c: Color, _ l: [(Double, Double)], aire: Bool = false) -> some View {
        if l.count > 10, let bas = l.map(\.1).min(), let haut = l.map(\.1).max() {
            let marge = max((haut - bas) * 0.1, 1)
            Carte(titre: nom, note: vu.flatMap { v in l.min { abs($0.0 - v) < abs($1.0 - v) } }.map { "\(nombre($0.1, u == "km/h" ? 1 : 0)) \(u) au km \(nombre($0.0, 1))" } ?? "de \(nombre(bas)) à \(nombre(haut)) \(u)") {
                Chart {
                    ForEach(Array(l.enumerated()), id: \.offset) { _, p in
                        if aire { AreaMark(x: .value("km", p.0), yStart: .value("Bas", bas - marge), yEnd: .value(nom, p.1)).foregroundStyle(c.opacity(0.18)) }
                        LineMark(x: .value("km", p.0), y: .value(nom, p.1)).foregroundStyle(c).lineStyle(StrokeStyle(lineWidth: 2))
                    }
                    if let vu { RuleMark(x: .value("km", vu)).foregroundStyle(Color.secondary.opacity(0.5)) }
                }
                .chartYScale(domain: (bas - marge)...(haut + marge)).chartXScale(domain: 0...(pts.last?.km ?? 1)).chartXAxisLabel("km")
                .chartYAxis { AxisMarks(values: .automatic(desiredCount: 3)) { AxisGridLine().foregroundStyle(Teinte.trait); AxisValueLabel() } }
                .chartOverlay { p in GeometryReader { g in Rectangle().fill(.clear).contentShape(Rectangle()).onContinuousHover { e in
                    if case .active(let ou) = e, let f = p.plotFrame { vu = p.value(atX: ou.x - g[f].origin.x).map { min(max(0, $0), pts.last?.km ?? 0) } } else { vu = nil }
                } } }
                .frame(height: 120)
            }
        }
    }

    private var kilometres: some View {
        Carte(titre: "Kilomètres") {
            let l = s.kilometres.l
            let allures = l.map { $0.secondes.n / max(1, $0.metres.n) }
            let lent = allures.max() ?? 1
            ForEach(Array(l.enumerated()), id: \.offset) { i, k in
                HStack(spacing: 10) {
                    Text(k.metres.n < 999 ? nombre(k.metres.n / 1000, 2) : "\(k.km.i)").frame(width: 36, alignment: .trailing).foregroundStyle(.secondary)
                    GeometryReader { g in Capsule().fill(Teinte.page(.sport).opacity(0.75)).frame(width: max(6, g.size.width * allures[i] / lent)).frame(maxHeight: .infinity) }.frame(height: 8)
                    Text(SportUI.allure(s.sport.t, km: k.metres.n / 1000, minutes: k.secondes.n / 60) ?? "").frame(width: 84, alignment: .trailing)
                    Text(k.fc.d.map { "\(nombre($0)) bpm" } ?? "").foregroundStyle(.secondary).frame(width: 62, alignment: .trailing)
                }.font(.callout).monospacedDigit()
            }
        }
    }

    private var zones: some View {
        let total = max(1, s.zones.l.reduce(0) { $0 + $1.n })
        return Carte(titre: "Zones de pouls") {
            ForEach(Array(s.zones.l.enumerated()), id: \.offset) { i, z in
                let (nom, a, b) = Self.zones[i]
                VStack(alignment: .leading, spacing: 3) {
                    HStack { Text("Zone \(i + 1) · \(nom)"); Spacer(); Text(duree(minutes: z.n / 60)).monospacedDigit(); Text("\(nombre(z.n / total * 100)) %").foregroundStyle(.secondary).frame(width: 44, alignment: .trailing) }.font(.callout)
                    GeometryReader { g in ZStack(alignment: .leading) { Capsule().fill(Teinte.piste); Capsule().fill(Teinte.deux(a, b)).frame(width: max(z.n > 0 ? 5 : 0, g.size.width * z.n / total)) } }.frame(height: 6)
                }
            }
            Text("Calculées à partir de votre pouls le plus haut observé (\(nombre(s.poulsMax.n)) bpm).").font(.caption).foregroundStyle(.secondary)
        }
    }
}

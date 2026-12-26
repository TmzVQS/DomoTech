import Charts
import SwiftUI

/// Onglet Analyses : où j'en suis, ce qui a changé, et les liens entre mes habitudes et mes mesures (calculs : moteur, `analyse.rs`).
struct Analyses: View {
    @Bindable var m = Modele.ici
    @State private var r = J()

    var body: some View {
        Group {
            if r.nul && m.etat.sante.ouvert.b { ProgressView().frame(maxWidth: .infinity, maxHeight: .infinity) }
            else if m.etat.sante.vide.b || r.nul { SansSante(quoi: "vos analyses") }
            else { page }
        }
        .navigationTitle("Analyses")
        .task(id: "\(m.vSante) \(m.etat.sources.nutrifood.date.n)") { r = (try? await Moteur.appel("analyse")) ?? J([String: Any]()) }
    }

    private var page: some View {
        Defile {
            Fraicheur()
            let bilans = Bilan.lit(r)
            if bilans.isEmpty && r.energie.nul {
                Carte(titre: "Encore un peu de patience", symbole: "hourglass", couleur: .secondary) {
                    Text("DomoTech vous compare à votre propre habitude. Il lui faut environ deux semaines de sommeil et de fréquence cardiaque, et un mois de séances pour la charge d'entraînement.").foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                }
            } else {
                TitreGroupe("Où vous en êtes")
                Grille(mini: 290) { ForEach(bilans) { CarteBilan(b: $0) } }
                if !r.charge.serie.l.isEmpty { CarteCharge(c: r.charge) }
                if !r.energie.nul { CarteEnergie(e: r.energie) }
            }
            TitreGroupe("Cette semaine")
            CarteFaits(l: r.faits.l)
            TitreGroupe("Vos habitudes et vos mesures")
            Text("Des liens observés dans vos données des neuf derniers mois. Ils montrent ce qui va ensemble, pas forcément ce qui cause quoi.").foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            if r.liens.l.isEmpty {
                Carte { Label("Aucun lien assez net pour l'instant. Il faut au moins 40 jours avec les deux mesures, et un lien qui ne puisse pas être dû au hasard.", systemImage: "point.3.connected.trianglepath.dotted").foregroundStyle(.secondary) }
            } else { Grille(mini: 380) { ForEach(r.liens.l, id: \.titre.t) { CarteLien(l: $0) } } }
            if !r.habitudes.l.isEmpty {
                TitreGroupe("Votre semaine type")
                Grille(mini: 300) { ForEach(r.habitudes.l, id: \.cle.t) { CarteSemaine(h: $0) } }
            }
            Text("Calculé sur ce Mac, à partir de vos seules données. Ces repères aident à suivre des habitudes ; ils ne remplacent pas un avis médical.").font(.caption).foregroundStyle(.secondary).padding(.top, 6)
        }
    }
}

/// Un score, comparé à l'habitude de la personne.
struct Bilan: Identifiable {
    let id, nom, symbole: String
    let couleur: Color
    let d: J
    static func lit(_ r: J) -> [Bilan] {
        [Bilan(id: "recuperation", nom: "Récupération", symbole: "bolt.heart.fill", couleur: Famille.de("coeur").couleur, d: r.recuperation),
         Bilan(id: "sommeil", nom: "Sommeil", symbole: "bed.double.fill", couleur: Famille.de("sommeil").couleur, d: r.sommeil),
         Bilan(id: "charge", nom: "Charge d'entraînement", symbole: "figure.run", couleur: Teinte.page(.sport), d: r.charge)].filter { !$0.d.nul }
    }
    var teinte: Color { [Teinte.mal, Teinte.attention, Teinte.bien][max(0, min(2, d.teinte.i))] }
    var signe: String { ["exclamationmark.triangle.fill", "minus.circle.fill", "checkmark.circle.fill"][max(0, min(2, d.teinte.i))] }
}

/// Anneau d'un score sur 100 ; la charge est en pourcentage de l'habitude (100 % au milieu).
struct Jauge: View {
    let b: Bilan
    var taille: CGFloat = 84
    var body: some View {
        let v = b.d.score.d
        let part = (v ?? 0) / (b.id == "charge" ? 200 : 100)
        ZStack {
            Circle().trim(from: 0, to: 0.75).stroke(b.teinte.opacity(0.18), style: StrokeStyle(lineWidth: taille / 9, lineCap: .round)).rotationEffect(.degrees(135))
            if v != nil { Circle().trim(from: 0, to: 0.75 * min(1, max(0.01, part))).stroke(b.teinte, style: StrokeStyle(lineWidth: taille / 9, lineCap: .round)).rotationEffect(.degrees(135)) }
            Text(v.map { nombre($0) + (b.id == "charge" ? " %" : "") } ?? "–").font(.system(size: taille * (b.id == "charge" ? 0.23 : 0.33), weight: .semibold, design: .rounded)).monospacedDigit()
        }.frame(width: taille, height: taille).padding(taille / 18).accessibilityHidden(true)
    }
}

struct CarteBilan: View {
    let b: Bilan
    var body: some View {
        Carte(titre: b.nom, symbole: b.symbole, couleur: b.couleur) {
            HStack(spacing: 16) {
                Jauge(b: b)
                VStack(alignment: .leading, spacing: 4) {
                    Label { Text(b.d.mot.t) } icon: { Image(systemName: b.signe).foregroundStyle(b.teinte) }.font(.title3.weight(.semibold))
                    Text(b.d.conseil.t).font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                }
                Spacer(minLength: 0)
            }
            Divider()
            VStack(spacing: 7) {
                ForEach(b.d.facteurs.l, id: \.nom.t) { f in
                    HStack(spacing: 7) {
                        Image(systemName: f.effet.i > 0 ? "plus.circle.fill" : f.effet.i < 0 ? "minus.circle.fill" : "circle.fill").foregroundStyle(f.effet.i > 0 ? Teinte.bien : f.effet.i < 0 ? Teinte.mal : Color.secondary.opacity(0.4)).imageScale(.small)
                            .help(f.effet.i > 0 ? "Joue en votre faveur" : f.effet.i < 0 ? "Joue en votre défaveur" : "Comme d'habitude")
                        Text(f.nom.t).foregroundStyle(.secondary).lineLimit(1)
                        Spacer(minLength: 8)
                        Text(f.texte.t).fontWeight(.medium).monospacedDigit()
                        if let h = f.habitude.s { Text("hab. \(h)").font(.caption).foregroundStyle(.secondary).monospacedDigit() }
                    }.font(.callout).lineLimit(1)
                }
            }
        }
    }
}

/// Charge des 7 derniers jours contre la semaine habituelle, sur 3 mois.
struct CarteCharge: View {
    let c: J
    @State private var vu: Date?
    var body: some View {
        let l = c.serie.l
        let survole = vu.flatMap { v in l.first { $0.date.dt.map { Jour.cal.isDate($0, inSameDayAs: v) } ?? false } }
        Carte(titre: "Charge sur 3 mois", symbole: "chart.line.uptrend.xyaxis", couleur: Teinte.page(.sport), note: "durée × intensité au pouls") {
            Chart {
                ForEach(Array(l.enumerated()), id: \.offset) { _, x in
                    AreaMark(x: .value("Jour", x.date.dt ?? .now), yStart: .value("Bas", x.habitude.n * 0.8), yEnd: .value("Haut", x.habitude.n * 1.3)).foregroundStyle(by: .value("Série", "Zone équilibrée"))
                }
                ForEach(Array(l.enumerated()), id: \.offset) { _, x in
                    LineMark(x: .value("Jour", x.date.dt ?? .now), y: .value("Charge", x.semaine.n)).foregroundStyle(by: .value("Série", "7 derniers jours")).lineStyle(StrokeStyle(lineWidth: 2)).interpolationMethod(.monotone)
                }
                if let s = survole {
                    RuleMark(x: .value("Jour", s.date.dt ?? .now)).foregroundStyle(Color.secondary.opacity(0.4)).annotation(position: .top, overflowResolution: .init(x: .fit(to: .chart), y: .fit(to: .chart))) {
                        Bulle(titre: Jour.ecrit(s.date.dt ?? .now, "EEEE d MMMM").maj, lignes: ["7 jours : \(nombre(s.semaine.n))", "Équilibre : \(nombre(s.habitude.n * 0.8)) à \(nombre(s.habitude.n * 1.3))"])
                    }
                }
            }
            .chartForegroundStyleScale(["7 derniers jours": Teinte.page(.sport), "Zone équilibrée": Color.secondary.opacity(0.18)])
            .chartYAxis { AxisMarks(values: .automatic(desiredCount: 4)) { AxisGridLine().foregroundStyle(Teinte.trait); AxisValueLabel() } }
            .chartXAxis { AxisMarks(values: .stride(by: .month)) { AxisGridLine().foregroundStyle(Teinte.trait); AxisValueLabel(format: .dateTime.month(.abbreviated)) } }
            .modifier(Survol(date: $vu)).frame(height: 180)
        }
    }
}

struct CarteEnergie: View {
    let e: J
    private func signe(_ v: Double, _ d: Int = 0) -> String { (v > 0 ? "+" : v < 0 ? "−" : "") + nombre(abs(v), d) }
    var body: some View {
        Carte(titre: "Énergie et poids", symbole: "flame.fill", couleur: Teinte.page(.repas), note: "4 dernières semaines") {
            Grille(mini: 140) {
                if let a = e.apports.d { Chiffre(nom: "Mangé par jour", valeur: nombre(a), unite: "kcal") }
                if let d = e.depenses.d { Chiffre(nom: "Dépensé par jour", valeur: nombre(d), unite: "kcal") }
                if let s = e.solde.d { Chiffre(nom: "Solde", valeur: signe(s), unite: "kcal/jour") }
                if let p = e.poidsSemaine.d { Chiffre(nom: "Poids", valeur: signe(p, 2), unite: "kg/semaine") }
                if let p = e.proteinesKg.d { Chiffre(nom: "Protéines", valeur: nombre(p, 1), unite: "g/kg") }
            }
            if let t = e.texte.s { Text(t).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true) }
            else { Text("Notez vos repas au moins 7 jours, dans NutriFood ou dans une appli reliée à Santé, pour comparer ce que vous mangez à ce que vous dépensez.").foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true) }
        }
    }
}

struct Chiffre: View {
    let nom, valeur: String
    var unite = ""
    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(nom).font(.callout).foregroundStyle(.secondary).lineLimit(1)
            HStack(alignment: .firstTextBaseline, spacing: 4) { Text(valeur).font(.chiffre).monospacedDigit(); Text(unite).font(.callout).foregroundStyle(.secondary) }.lineLimit(1).minimumScaleFactor(0.7)
        }.accessibilityElement(children: .combine)
    }
}

/// Ce qui sort de l'ordinaire cette semaine ; un clic ouvre la mesure.
struct CarteFaits: View {
    let l: [J]
    var max = 6
    var body: some View {
        Carte {
            if l.isEmpty { Label("Rien d'inhabituel : cette semaine ressemble aux précédentes.", systemImage: "checkmark.circle").foregroundStyle(.secondary) }
            VStack(spacing: 0) {
                ForEach(Array(l.prefix(max).enumerated()), id: \.offset) { i, f in
                    let fam = Famille.de(f.famille.t)
                    if i > 0 { Divider().padding(.leading, 42) }
                    Button { Modele.ici.mesureVoulue = f.cle.t; Modele.ici.page = .sante } label: {
                        HStack(spacing: 12) {
                            Image(systemName: fam.symbole).foregroundStyle(fam.couleur).frame(width: 30, height: 30).background(fam.couleur.opacity(0.13), in: .circle)
                            VStack(alignment: .leading, spacing: 1) { Text(f.nom.t).fontWeight(.medium); Text(f.texte.t).font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true) }
                            Spacer(minLength: 8)
                            Evolution(v: f.evolution.d ?? 0, sens: f.bien.nul ? 0 : f.bien.b == f.hausse.b ? 1 : -1)
                            Image(systemName: "chevron.right").foregroundStyle(.tertiary).imageScale(.small)
                        }.padding(.vertical, 9).contentShape(Rectangle())
                    }.buttonStyle(.plain)
                }
            }
        }
    }
}

struct CarteLien: View {
    let l: J
    @State private var ouvert = false
    var body: some View {
        let f = Famille.de(l.famille.t)
        Carte {
            Label { Text(l.titre.t).font(.headline).fixedSize(horizontal: false, vertical: true) } icon: { Image(systemName: f.symbole).foregroundStyle(f.couleur) }
            Text(l.texte.t).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            HStack(spacing: 6) {
                let force = abs(l.force.n)
                HStack(spacing: 2) { ForEach(0..<3, id: \.self) { i in Capsule().fill(i < (force >= 0.45 ? 3 : force >= 0.28 ? 2 : 1) ? f.couleur : Teinte.piste).frame(width: 14, height: 5) } }.accessibilityHidden(true)
                Text(force >= 0.45 ? "Lien fort" : force >= 0.28 ? "Lien net" : "Lien léger")
                Text("· \(l.jours.i) jours comparés")
                Spacer(minLength: 8)
                Button(ouvert ? "Masquer" : "Voir les jours") { withAnimation(.snappy) { ouvert.toggle() } }.buttonStyle(.link)
            }.font(.caption).foregroundStyle(.secondary)
            if ouvert {
                let p = l.points.l
                Chart(Array(p.enumerated()), id: \.offset) { _, x in
                    PointMark(x: .value(l.nomA.t, x[0].n), y: .value(l.nomB.t, x[1].n)).foregroundStyle(f.couleur.opacity(0.45)).symbolSize(28)
                }
                .chartXScale(domain: .automatic(includesZero: false)).chartYScale(domain: .automatic(includesZero: false))
                .chartXAxis { AxisMarks(values: .automatic(desiredCount: 5)) { v in AxisGridLine().foregroundStyle(Teinte.trait); AxisValueLabel { if let d = v.as(Double.self) { Text(etiquette(d)) } } } }
                .chartYAxis { AxisMarks(values: .automatic(desiredCount: 4)) { AxisGridLine().foregroundStyle(Teinte.trait); AxisValueLabel() } }
                .chartXAxisLabel(l.nomA.t).chartYAxisLabel(l.nomB.t).frame(height: 200)
            }
        }
    }
    private func etiquette(_ d: Double) -> String {
        guard ["coucher", "diner"].contains(l.a.t) else { return nombre(d, d.rounded() == d ? 0 : 1) }
        let t = ((Int(d) % 1440) + 1440) % 1440
        return "\(t / 60) h \(String(format: "%02d", t % 60))"
    }
}

struct CarteSemaine: View {
    let h: J
    @State private var vu: String?
    private static let jours = ["lun.", "mar.", "mer.", "jeu.", "ven.", "sam.", "dim."]
    var body: some View {
        let f = Famille.de(h.famille.t), v = h.valeurs.l.map(\.n), haut = v.max() ?? 1
        Carte(titre: h.nom.t, symbole: f.symbole, couleur: f.couleur, note: "moyenne sur 12 semaines") {
            Chart(Array(v.enumerated()), id: \.offset) { i, x in
                BarMark(x: .value("Jour", Self.jours[i]), y: .value(h.nom.t, x), width: .ratio(0.62)).foregroundStyle(x == haut ? f.couleur : f.couleur.opacity(0.45)).cornerRadius(4)
                    .annotation(position: .top, spacing: 2) { if vu == Self.jours[i] { Text(h.textes[i]).font(.caption2.weight(.semibold)).fixedSize() } }
            }
            .chartXScale(domain: Self.jours).chartYScale(domain: 0...(haut * 1.15)).chartYAxis(.hidden).chartXSelection(value: $vu).frame(height: 120)
            .chartOverlay { p in GeometryReader { g in Rectangle().fill(.clear).contentShape(Rectangle()).onContinuousHover { e in if case .active(let o) = e, let q = p.plotFrame { vu = p.value(atX: o.x - g[q].origin.x) } else { vu = nil } } } }
            Text(h.texte.t).font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
        }
    }
}

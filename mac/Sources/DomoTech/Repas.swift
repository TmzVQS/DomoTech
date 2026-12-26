import Charts
import SwiftUI

/// Repas : ceux de Santé (MyFitnessPal, Bevel, Yazio… envoyés par l'iPhone) ou ceux de NutriFood.
struct Repas: View {
    @Bindable var m = Modele.ici
    @AppStorage("sourceRepas") private var choix = ""

    private var dansSante: Bool { m.etat.sante.repas.b }
    private var dansNutri: Bool { !m.etat.sources.nutrifood.nul }
    private var source: String { dansSante && dansNutri ? (choix.isEmpty ? "sante" : choix) : dansSante ? "sante" : "nutrifood" }

    var body: some View {
        Group {
            if !dansSante && !dansNutri {
                Vide(symbole: "fork.knife", titre: "Pas encore de repas", texte: "Deux façons de les voir ici : une appli de l'iPhone qui écrit vos repas dans Santé (MyFitnessPal, Bevel, Yazio…), envoyés ensuite par Moni-vie, ou les sauvegardes de NutriFood.") {
                    Button("Relier un téléphone") { m.page = .relier }.buttonStyle(.borderedProminent)
                    Button("Choisir un fichier NutriFood…") { Fenetre.choisitFichiers() }
                }.navigationTitle("Repas")
            } else if source == "sante" { RepasSante() }
            else { Rapport(source: "nutrifood", appli: "NutriFood") }
        }
        .toolbar {
            if dansSante && dansNutri {
                ToolbarItem(placement: .automatic) {
                    Picker("D'où viennent les repas", selection: Binding(get: { source }, set: { choix = $0 })) { Text("NutriFood").tag("nutrifood"); Text("Santé").tag("sante") }.pickerStyle(.menu).help("D'où viennent les repas affichés")
                }
            }
        }
    }
}

struct RepasSante: View {
    @Bindable var m = Modele.ici
    @AppStorage("periodeRepas") private var periode = "week"
    @State private var jour = Jour.aujourdhui
    @State private var r = J()

    var body: some View {
        Group { if r.nul { ProgressView().frame(maxWidth: .infinity, maxHeight: .infinity) } else { page } }
            .navigationTitle("Repas")
            .toolbar { ChoixPeriode(periode: $periode, jour: true) }
            .task(id: "\(periode) \(Jour.texte(jour)) \(m.vSante)") {
                #if DEBUG
                if r.nul, let p = Essai.lit("PERIODE") { periode = p }
                #endif
                if let x = try? await Moteur.appel("repas.sante", ["periode": periode, "date": Jour.texte(jour)]), !Task.isCancelled { r = x }
            }
    }

    private var page: some View {
        let x = r.moyenne, a = r.avant
        return Defile {
            Fraicheur()
            Navigation(titre: r.titre.t, dernier: r.dernier.b, bouge: { d in jour = min(Jour.aujourdhui, Jour.plus(jour, d, ["day": .day, "week": .weekOfYear, "month": .month][periode] ?? .year)) }, aujourdhui: { jour = Jour.aujourdhui })
            if r.jours.i == 0 {
                Carte { Label("Aucun repas noté sur cette période.", systemImage: "fork.knife").foregroundStyle(.secondary) }
            } else {
                if periode != "day" { Text("Moyenne par jour, sur \(r.jours.i) jour\(r.jours.i > 1 ? "s" : "") noté\(r.jours.i > 1 ? "s" : "")").foregroundStyle(.secondary) }
                Grille(mini: 165) {
                    kpi("Énergie", x.kcal.n, a.kcal.d, "kcal", 0)
                    kpi("Protéines", x.proteines.n, a.proteines.d, "g", 1, r.proteinesKg.d.map { "\(nombre($0, 1)) g par kg de poids" })
                    kpi("Glucides", x.glucides.n, a.glucides.d, "g", 0)
                    kpi("Lipides", x.lipides.n, a.lipides.d, "g", 0)
                    if x.fibres.n > 0 { kpi("Fibres", x.fibres.n, a.fibres.d, "g", 1, x.fibres.n < 25 ? "25 g conseillés" : nil) }
                    if x.sucres.n > 0 { kpi("Sucres", x.sucres.n, a.sucres.d, "g", 0) }
                }
                Grille(mini: 380) {
                    BarresRepas(r: r, annee: periode == "year", choisi: periode == "day" ? jour : nil) { d in jour = min(d, Jour.aujourdhui); periode = periode == "year" ? "month" : "day" }
                    Repartition(x: x)
                }
            }
            if !r.repas.l.isEmpty {
                TitreGroupe(periode == "day" ? "Au menu" : "Par repas")
                if periode == "day" { Grille(mini: 340) { ForEach(r.repas.l, id: \.nom.t) { CarteMenu(x: $0) } } }
                else { Carte { ForEach(r.repas.l, id: \.nom.t) { ligne($0.nom.t, "\(nombre($0.total.kcal.n)) kcal en moyenne · \(nombre($0.part.n * 100)) %", $0.part.n) } } }
            } else if r.jours.i > 0 {
                Text("Votre appli n'envoie que des totaux à Santé : le détail des aliments n'est pas disponible.").font(.callout).foregroundStyle(.secondary)
            }
            if periode != "day", !r.aliments.l.isEmpty {
                TitreGroupe("Ce qui apporte le plus")
                let haut = r.aliments[0].kcal.n
                Carte { ForEach(r.aliments.l, id: \.nom.t) { ligne($0.nom.t, "\($0.fois.i) fois · \(nombre($0.kcal.n)) kcal", $0.kcal.n / max(1, haut)) } }
            }
            if !r.sources.l.isEmpty { Text("Repas notés dans \(r.sources.textes.joined(separator: ", ")), reçus par Santé.").font(.caption).foregroundStyle(.secondary) }
        }
    }

    private func ligne(_ nom: String, _ v: String, _ part: Double) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            HStack { Text(nom).lineLimit(1); Spacer(minLength: 12); Text(v).foregroundStyle(.secondary).monospacedDigit().lineLimit(1) }
            GeometryReader { g in ZStack(alignment: .leading) { Capsule().fill(Teinte.piste); Capsule().fill(Teinte.page(.repas)).frame(width: max(5, g.size.width * part)) } }.frame(height: 5)
        }.accessibilityElement(children: .combine)
    }

    private func kpi(_ nom: String, _ v: Double, _ avant: Double?, _ u: String, _ sens: Int, _ note: String? = nil) -> some View {
        Carte {
            VStack(alignment: .leading, spacing: 3) {
                Chiffre(nom: nom, valeur: nombre(v), unite: u)
                if let avant, avant > 0, !(periode == "day" && jour >= Jour.aujourdhui) { Evolution(v: v / avant - 1, sens: sens).help("Par rapport à \(r.precedent.t)") }
                if let note { Text(note).font(.caption).foregroundStyle(.secondary) }
            }
        }
    }
}

/// Ce qui est mangé chaque jour ; un trait montre la dépense du même jour.
private struct BarresRepas: View {
    let r: J
    let annee: Bool
    let choisi: Date?
    let ouvre: (Date) -> Void
    @State private var vu: Date?
    var body: some View {
        let u: Calendar.Component = annee ? .month : .day
        let l = r.barres.l
        let survole = vu.flatMap { v in l.first { Jour.cal.dateInterval(of: u, for: $0.date.dt ?? .distantPast)?.contains(v) ?? false } }
        Carte(titre: annee ? "Énergie par jour, chaque mois" : "Énergie par jour", symbole: "flame.fill", couleur: Teinte.page(.repas)) {
            Chart {
                ForEach(Array(l.enumerated()), id: \.offset) { _, b in
                    let d = b.date.dt ?? .now
                    if let k = b.total.kcal.d { BarMark(x: .value("Date", d, unit: u), y: .value("kcal", k), width: .ratio(0.66)).foregroundStyle(by: .value("Série", "Mangé")).cornerRadius(4).opacity(choisi == nil || Jour.cal.isDate(d, inSameDayAs: choisi!) ? 1 : 0.45) }
                }
                ForEach(Array(l.enumerated()), id: \.offset) { _, b in
                    if let k = b.depense.d, b.total.kcal.d != nil { RectangleMark(x: .value("Date", b.date.dt ?? .now, unit: u), y: .value("kcal", k), width: .ratio(0.86), height: .fixed(3)).foregroundStyle(by: .value("Série", "Dépensé")).cornerRadius(1.5) }
                }
                if let s = survole, let k = s.total.kcal.d {
                    RuleMark(x: .value("Date", s.date.dt ?? .now, unit: u)).foregroundStyle(Color.secondary.opacity(0.35)).annotation(position: .top, overflowResolution: .init(x: .fit(to: .chart), y: .fit(to: .chart))) {
                        Bulle(titre: Jour.ecrit(s.date.dt ?? .now, annee ? "MMMM yyyy" : "EEEE d MMMM").maj, lignes: ["Mangé : \(nombre(k)) kcal"] + (s.depense.d.map { ["Dépensé : \(nombre($0)) kcal"] } ?? []))
                    }
                }
            }
            .chartForegroundStyleScale(["Mangé": Teinte.page(.repas), "Dépensé": Color.primary.opacity(0.65)])
            .chartLegend(l.contains { !$0.depense.nul } ? .visible : .hidden)
            .chartYAxis { AxisMarks(values: .automatic(desiredCount: 4)) { AxisGridLine().foregroundStyle(Teinte.trait); AxisValueLabel() } }
            .chartXAxis {
                if annee { AxisMarks(values: .stride(by: .month)) { AxisValueLabel(format: .dateTime.month(.narrow), centered: true) } }
                else if l.count <= 7 { AxisMarks(values: .stride(by: .day)) { AxisValueLabel(format: .dateTime.weekday(.abbreviated), centered: true) } }
                else { AxisMarks(values: .stride(by: .day, count: 5)) { AxisValueLabel(format: .dateTime.day()) } }
            }
            .modifier(Survol(date: $vu)).onTapGesture { if let d = survole?.date.dt { ouvre(d) } }.frame(height: 210)
        }
    }
}

/// Part de l'énergie venue des protéines, glucides et lipides.
private struct Repartition: View {
    let x: J
    var body: some View {
        // kcal par gramme : 4, 4 et 9
        let l: [(String, Double, Double, Color)] = [("Protéines", x.proteines.n, 4, Teinte.serie(0)), ("Glucides", x.glucides.n, 4, Teinte.serie(3)), ("Lipides", x.lipides.n, 9, Teinte.serie(6))]
        let total = l.reduce(0) { $0 + $1.1 * $1.2 }
        Carte(titre: "D'où vient l'énergie", symbole: "chart.pie.fill", couleur: Teinte.page(.repas)) {
            if total <= 0 { Text("Votre appli n'indique pas les protéines, glucides et lipides.").foregroundStyle(.secondary) }
            else {
                HStack(spacing: 22) {
                    Chart(l, id: \.0) { n, g, k, c in SectorMark(angle: .value(n, g * k), innerRadius: .ratio(0.64), angularInset: 1.5).foregroundStyle(c).cornerRadius(3) }
                        .frame(width: 150, height: 150).accessibilityHidden(true)
                    VStack(alignment: .leading, spacing: 12) {
                        ForEach(l, id: \.0) { n, g, k, c in
                            VStack(alignment: .leading, spacing: 1) {
                                HStack(spacing: 6) { Circle().fill(c).frame(width: 9, height: 9); Text(n).font(.callout).foregroundStyle(.secondary) }
                                Text("\(nombre(g * k / total * 100)) %").font(.chiffre).monospacedDigit() + Text("  \(nombre(g)) g").font(.callout).foregroundStyle(.secondary)
                            }.accessibilityElement(children: .combine)
                        }
                    }
                    Spacer(minLength: 0)
                }.frame(maxHeight: .infinity)
            }
        }
    }
}

private struct CarteMenu: View {
    let x: J
    var body: some View {
        Carte(titre: x.nom.t, symbole: ["Petit déjeuner": "sunrise.fill", "Déjeuner": "sun.max.fill", "Dîner": "moon.stars.fill"][x.nom.t] ?? "takeoutbag.and.cup.and.straw.fill", couleur: Teinte.page(.repas), note: "\(nombre(x.total.kcal.n)) kcal") {
            VStack(spacing: 8) {
                ForEach(Array(x.aliments.l.enumerated()), id: \.offset) { _, a in
                    HStack(alignment: .firstTextBaseline) {
                        VStack(alignment: .leading, spacing: 1) {
                            Text(a.nom.t.isEmpty ? "Sans nom" : a.nom.t).lineLimit(2)
                            Text(["\(a.minute.i / 60) h \(String(format: "%02d", a.minute.i % 60))", a.total.proteines.n > 0 ? "P \(nombre(a.total.proteines.n)) g" : nil, a.total.glucides.n > 0 ? "G \(nombre(a.total.glucides.n)) g" : nil, a.total.lipides.n > 0 ? "L \(nombre(a.total.lipides.n)) g" : nil].compactMap { $0 }.joined(separator: " · ")).font(.caption).foregroundStyle(.secondary)
                        }
                        Spacer(minLength: 12)
                        Text("\(nombre(a.total.kcal.n)) kcal").monospacedDigit().foregroundStyle(.secondary)
                    }
                }
            }
        }
    }
}

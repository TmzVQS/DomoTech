import Charts
import SwiftUI

/// Statistiques NutriFood ou MéloDyx, calculées par le moteur (mêmes chiffres que l'appli Rust).
struct Rapport: View {
    let source, appli: String
    @Bindable var m = Modele.ici
    @State private var periode = "week"
    @State private var jour = Jour.aujourdhui
    @State private var incompletes = false
    @State private var r = J()
    @State private var tous = false

    var body: some View {
        Group {
            switch r.etat.t {
            case "pret": page
            case "vide": Vide(symbole: source == "nutrifood" ? "fork.knife" : "music.note", titre: "Aucune sauvegarde de \(appli)", texte: "Reliez le téléphone où se trouve \(appli) : ses sauvegardes arriveront toutes seules. Vous pouvez aussi glisser un fichier de sauvegarde ici.") {
                Button("Relier un téléphone") { m.page = .relier }.buttonStyle(.borderedProminent)
                Button("Choisir un fichier…") { Fenetre.choisitFichiers() }
            }
            case "erreur": Vide(symbole: "exclamationmark.triangle", titre: "Sauvegarde illisible", texte: r.erreur.t) { EmptyView() }
            default: ProgressView().frame(maxWidth: .infinity, maxHeight: .infinity)
            }
        }
        .navigationTitle(source == "nutrifood" ? "Repas" : "Musique")
        .task(id: "\(periode) \(Jour.texte(jour)) \(incompletes) \(m.vEtat)") {
            #if DEBUG
            if r.nul, let p = Essai.lit("PERIODE") { periode = p }
            #endif
            let x = try? await Moteur.appel("rapport", ["source": source, "periode": periode, "date": Jour.texte(jour), "incompletes": incompletes])
            if !Task.isCancelled { r = x ?? J(["etat": "erreur", "erreur": "Le moteur n'a pas répondu."]) }
        }
    }

    private var page: some View {
        let x = r.rapport
        let graphes = x.charts.l
        return Defile {
            HStack(spacing: 12) {
                Picker("Période", selection: $periode) { Text("Jour").tag("day"); Text("Semaine").tag("week"); Text("Mois").tag("month"); Text("Année").tag("year") }.pickerStyle(.segmented).labelsHidden().fixedSize()
                if source == "nutrifood" { Toggle("Compter les journées incomplètes", isOn: $incompletes).toggleStyle(.checkbox) }
                Spacer()
            }
            Navigation(titre: r.titre.t, dernier: r.dernier.b, bouge: { d in jour = min(Jour.aujourdhui, Jour.plus(jour, d, ["day": .day, "week": .weekOfYear, "month": .month][periode] ?? .year)) }, aujourdhui: { jour = Jour.aujourdhui })
            if !x.recap.l.isEmpty {
                Carte(titre: "Récapitulatif") {
                    ForEach(x.recap.textes, id: \.self) { t in HStack(alignment: .firstTextBaseline, spacing: 8) { Circle().fill(.tint).frame(width: 5, height: 5).offset(y: -3); Text(t).fixedSize(horizontal: false, vertical: true).textSelection(.enabled) } }
                }
            }
            Grille(mini: 165) {
                ForEach(x.kpis.l, id: \.label.t) { k in
                    Carte {
                        VStack(alignment: .leading, spacing: 3) {
                            Text(k.label.t).font(.callout).foregroundStyle(.secondary).lineLimit(2)
                            HStack(alignment: .firstTextBaseline, spacing: 4) { Text(k.value.t).font(.title2.weight(.semibold)).monospacedDigit(); Text(k.unit.t).foregroundStyle(.secondary) }.lineLimit(1).minimumScaleFactor(0.7)
                            if let d = k.delta.d { Evolution(v: d, sens: k.better.i).help("Par rapport à \(r.precedent.t)") }
                        }
                    }
                }
            }
            Grille(mini: 380) {
                ForEach(graphes.prefix(tous ? graphes.count : 4), id: \.title.t) { g in
                    Graphe(g: g) { d in jour = min(d, Jour.aujourdhui); periode = periode == "year" ? "month" : "day" }
                }
            }
            if graphes.count > 4 { Button(tous ? "Afficher moins de graphiques" : "Afficher les \(graphes.count - 4) autres graphiques") { tous.toggle() }.buttonStyle(.link) }
            Grille(mini: 380) { ForEach(x.sections.l, id: \.title.t) { Liste(s: $0) } }
            Text("D'après \(r.fichier.t)").font(.caption).foregroundStyle(.secondary)
        }
    }
}

struct Graphe: View {
    let g: J
    let ouvre: (Date) -> Void
    @State private var genre: String?
    @State private var vu: Int?
    private static let noms = ["bars": ("Barres", "chart.bar.fill"), "line": ("Ligne", "chart.line.flattrend.xyaxis"), "curve": ("Courbe", "point.topleft.down.to.point.bottomright.curvepath"), "area": ("Aire", "chart.line.uptrend.xyaxis"), "pie": ("Camembert", "chart.pie.fill")]

    var body: some View {
        let k = genre ?? g.kind.t
        let b = g.bars.l
        Carte {
            HStack {
                Text(g.title.t).font(.headline).lineLimit(1).help(g.title.t)
                Spacer()
                if g.kinds.l.count > 1 {
                    Menu { ForEach(g.kinds.textes, id: \.self) { x in Button { genre = x } label: { Label(Self.noms[x]?.0 ?? x, systemImage: Self.noms[x]?.1 ?? "chart.bar") } } } label: { Image(systemName: Self.noms[k]?.1 ?? "chart.bar") }.menuStyle(.borderlessButton).fixedSize().help("Changer de dessin").accessibilityLabel("Dessin du graphique")
                }
            }
            Text(vu.flatMap { b.indices.contains($0) ? b[$0].tooltip.s : nil } ?? resume).font(.caption).foregroundStyle(.secondary).lineLimit(1)
            if k == "pie" { camembert(b) } else { dessin(b, k).frame(height: 200) }
        }
    }

    private var resume: String {
        [g.average.d.map { "Moyenne \(nombre($0, g.decimals.i)) \(g.unit.t)" }, g.goal.d.map { "objectif \(nombre($0, g.decimals.i)) \(g.unit.t)" }].compactMap { $0 }.joined(separator: " · ")
    }

    private func dessin(_ b: [J], _ k: String) -> some View {
        let c = Teinte.serie(g.color.i)
        let pleins = b.filter { !$0.empty.b }.map(\.value.n)
        let ligne = (k == "line" || k == "curve") && g.goal.nul
        let (bas, haut) = (pleins.min() ?? 0, max(pleins.max() ?? 1, g.goal.d ?? 0, 0.001))
        let marge = max((haut - bas) * 0.15, haut * 0.01)
        // Étiquettes : celles que le moteur a choisies, sinon une sur cinq
        let nommees = b.indices.filter { !b[$0].label.t.isEmpty }
        let axe = nommees.count > 16 ? nommees.filter { $0 % 5 == 0 && $0 < 30 } : nommees
        return Chart {
            ForEach(Array(b.enumerated()), id: \.offset) { i, x in marque(i, x, k, c, pleins.count < 14) }
            if let m = g.average.d { RuleMark(y: .value("Moyenne", m)).foregroundStyle(Color.secondary.opacity(0.6)).lineStyle(StrokeStyle(lineWidth: 1)) }
            if let o = g.goal.d { RuleMark(y: .value("Objectif", o)).foregroundStyle(Color.secondary).lineStyle(StrokeStyle(lineWidth: 1.5, dash: [5, 4])) }
        }
        .chartXScale(domain: -0.6...(Double(max(1, b.count)) - 0.4))
        .chartYScale(domain: ligne ? (bas - marge)...(haut + marge) : 0...(haut * 1.06))
        .chartXAxis { AxisMarks(values: axe) { v in AxisValueLabel(anchor: .top) { if let i = v.as(Int.self), b.indices.contains(i) { Text(b[i].label.t).font(.caption2).lineLimit(1) } } } }
        .chartYAxis { AxisMarks(values: .automatic(desiredCount: 4)) { AxisGridLine().foregroundStyle(Teinte.trait); AxisValueLabel() } }
        .chartOverlay { p in
            GeometryReader { q in
                Rectangle().fill(.clear).contentShape(Rectangle())
                    .onContinuousHover { e in
                        if case .active(let ou) = e, let f = p.plotFrame, let x: Double = p.value(atX: ou.x - q[f].origin.x) { let i = Int(x.rounded()); vu = b.indices.contains(i) ? i : nil } else { vu = nil }
                    }
                    .onTapGesture { if let vu, let d = b[vu].date.dt { ouvre(d) } }
            }
        }
        .accessibilityLabel(g.title.t).accessibilityValue(b.filter { !$0.empty.b }.map(\.tooltip.t).joined(separator: ", "))
    }

    @ChartContentBuilder private func marque(_ i: Int, _ x: J, _ k: String, _ c: Color, _ points: Bool) -> some ChartContent {
        let r = Double(i), v = x.value.n
        if k == "bars" {
            if v > 0 { RectangleMark(xStart: .value("Rang", r - 0.35), xEnd: .value("Rang", r + 0.35), yStart: .value("Bas", 0.0), yEnd: .value("Valeur", v)).foregroundStyle(vu == nil || vu == i ? c : c.opacity(0.5)).cornerRadius(4) }
        } else if !x.empty.b {
            if k == "area" { AreaMark(x: .value("Rang", r), y: .value("Valeur", v)).foregroundStyle(c.opacity(0.18)) }
            LineMark(x: .value("Rang", r), y: .value("Valeur", v)).foregroundStyle(c).lineStyle(StrokeStyle(lineWidth: 2)).interpolationMethod(k == "curve" ? .monotone : .linear)
            if points || vu == i { PointMark(x: .value("Rang", r), y: .value("Valeur", v)).foregroundStyle(c).symbolSize(vu == i ? 80 : 36) }
        }
    }

    /// Parts d'un tout : 6 au plus, le reste en « Autres », chacune nommée à côté.
    private func camembert(_ b: [J]) -> some View {
        let l = b.enumerated().filter { $0.element.value.n > 0 }.sorted { $0.element.value.n > $1.element.value.n }
        let total = max(0.0001, l.reduce(0) { $0 + $1.element.value.n })
        let autres = l.dropFirst(6).reduce(0) { $0 + $1.element.value.n }
        let parts = l.prefix(6).enumerated().map { ($0.element.element.label.t, $0.element.element.value.n, Teinte.serie($0.offset)) } + (autres > 0 ? [("Autres", autres, Teinte.serie(99))] : [])
        return HStack(spacing: 18) {
            Camembert(parts: parts.map { ($0.1, $0.2) }).frame(width: 150, height: 150)
            VStack(alignment: .leading, spacing: 5) {
                ForEach(parts, id: \.0) { p in HStack(spacing: 6) { RoundedRectangle(cornerRadius: 3).fill(p.2).frame(width: 10, height: 10); Text(p.0).lineLimit(1); Spacer(minLength: 6); Text("\(nombre(p.1, g.decimals.i)) \(g.unit.t)").foregroundStyle(.secondary); Text("\(nombre(p.1 / total * 100)) %").monospacedDigit().frame(width: 42, alignment: .trailing) }.font(.callout) }
            }
        }.frame(minHeight: 200)
    }
}

struct Camembert: View {
    let parts: [(Double, Color)]
    var body: some View {
        Chart(Array(parts.enumerated()), id: \.offset) { _, p in SectorMark(angle: .value("Part", p.0), innerRadius: .ratio(0.6), angularInset: 1).foregroundStyle(p.1).cornerRadius(3) }.accessibilityHidden(true)
    }
}

/// Liste (titres écoutés, aliments…), avec camembert si ce sont les parts d'un tout.
struct Liste: View {
    let s: J
    @State private var tout = false
    var body: some View {
        let l = s.rows.l
        let vus = Array(l.prefix(tout ? l.count : 8).enumerated())
        let pie = s.pie.b && l.count <= 8
        Carte(titre: s.title.t, note: s.subtitle.s) {
            if pie {
                Camembert(parts: l.enumerated().map { ($0.element.amount.n, Teinte.serie($0.offset)) } + (s.other.d.map { [($0, Teinte.serie(99))] } ?? [])).frame(height: 140)
            }
            ForEach(vus, id: \.offset) { i, x in
                VStack(alignment: .leading, spacing: 3) {
                    HStack(alignment: .firstTextBaseline, spacing: 8) {
                        if pie { RoundedRectangle(cornerRadius: 3).fill(Teinte.serie(i)).frame(width: 10, height: 10) }
                        VStack(alignment: .leading, spacing: 0) { Text(x.label.t).lineLimit(2); if let n = x.note.s { Text(n).font(.caption).foregroundStyle(.secondary).lineLimit(2) } }
                        Spacer(minLength: 10)
                        Text(x.value.t).monospacedDigit().foregroundStyle(.secondary)
                    }
                    if let p = x.share.d, !pie { GeometryReader { g in ZStack(alignment: .leading) { Capsule().fill(Teinte.piste); Capsule().fill(Teinte.serie(s.color.i)).frame(width: max(4, g.size.width * min(1, p))) } }.frame(height: 4) }
                }
            }
            if l.count > 8 { Button(tout ? "Réduire" : "Tout afficher (\(l.count))") { tout.toggle() }.buttonStyle(.link) }
        }
    }
}

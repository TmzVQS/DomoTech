import Charts
import SwiftUI

/// Onglet Santé, organisé comme l'app Santé : résumé (épinglés, sommeil, tendances), puis catégories, puis une mesure.
struct Sante: View {
    @Bindable var m = Modele.ici
    @State private var r = J()
    @State private var suite = J()
    @State private var chemin: [Lieu] = []
    @State private var choisit = false
    @AppStorage("epingles") private var epingles = "steps,distance,sleep_total,hr_resting,weight,hrv_sdnn,active_kcal,vo2max"

    enum Lieu: Hashable { case famille(String), mesure(String), nuit }

    private var toutes: [J] { r.mesures.l }

    var body: some View {
        NavigationStack(path: $chemin) {
            Group {
                if r.nul && m.etat.sante.ouvert.b { ProgressView().frame(maxWidth: .infinity, maxHeight: .infinity) }
                else if toutes.isEmpty { SansSante(quoi: "vos données de santé") }
                else { resume }
            }
            .navigationTitle("Santé")
            .navigationDestination(for: Lieu.self) { l in
                switch l {
                case .famille(let f): PageFamille(famille: .de(f), mesures: toutes.filter { $0.famille.t == f }, nuit: r.nuit)
                case .mesure(let c): PageMesure(cle: c, mesure: toutes.first { $0.cle.t == c } ?? J(), epingles: $epingles)
                case .nuit: PageNuit()
                }
            }
        }
        .task(id: m.vSante) {
            #if DEBUG
            if let c = Essai.lit("MESURE"), chemin.isEmpty { chemin = [c == "nuit" ? .nuit : c.hasPrefix("f:") ? .famille(String(c.dropFirst(2))) : .mesure(c)] }
            #endif
            guard let x = try? await Moteur.appel("sante.mesures") else { r = J([String: Any]()); return }
            r = x
            suite = (try? await Moteur.appel("sante.tendances")) ?? J()
        }
        .onChange(of: m.mesureVoulue, initial: true) { _, c in if let c { chemin = [.mesure(c)]; m.mesureVoulue = nil } }
    }

    private var resume: some View {
        Defile {
            if r.anneaux.donnees.b || !r.nuit.nul {
                Grille(mini: 360) {
                    if r.anneaux.donnees.b { CarteAnneaux(a: r.anneaux) }
                    if !r.nuit.nul { NavigationLink(value: Lieu.nuit) { CarteNuit(nuit: r.nuit) }.buttonStyle(.plain) }
                }
            }
            HStack(alignment: .firstTextBaseline) {
                TitreGroupe("Épinglés")
                Spacer()
                Button("Modifier") { choisit = true }.buttonStyle(.link)
                    .popover(isPresented: $choisit, arrowEdge: .bottom) { ChoixEpingles(mesures: toutes, epingles: $epingles) }
            }
            let l = epingles.split(separator: ",").compactMap { c in toutes.first { $0.cle.t == c } }
            if l.isEmpty { Text("Cliquez sur « Modifier » pour choisir les mesures à garder sous les yeux.").foregroundStyle(.secondary) }
            else { Grille { ForEach(l, id: \.cle.t) { x in NavigationLink(value: Lieu.mesure(x.cle.t)) { CarteMesure(x: x) }.buttonStyle(.plain) } } }

            if !suite.signes.l.isEmpty {
                TitreGroupe("Signes de la dernière nuit")
                CarteSignes(l: suite.signes.l)
            }
            if !suite.tendances.l.isEmpty {
                TitreGroupe("Tendances")
                Grille(mini: 320) { ForEach(suite.tendances.l, id: \.cle.t) { x in NavigationLink(value: Lieu.mesure(x.cle.t)) { CarteTendance(x: x) }.buttonStyle(.plain) } }
            }
            TitreGroupe("Toutes les catégories")
            Grille(mini: 240) {
                ForEach(Famille.toutes) { f in
                    let n = toutes.filter { $0.famille.t == f.id }.count
                    if n > 0 {
                        NavigationLink(value: Lieu.famille(f.id)) {
                            Carte { HStack { Image(systemName: f.symbole).foregroundStyle(f.couleur).frame(width: 24); Text(f.nom).fontWeight(.medium); Spacer(); Text("\(n)").foregroundStyle(.secondary); Image(systemName: "chevron.right").foregroundStyle(.tertiary) } }
                        }.buttonStyle(.plain)
                    }
                }
            }
            Text(pied).font(.caption).foregroundStyle(.secondary).padding(.top, 6)
        }
    }

    private var pied: String {
        let quand = m.etat.sante.recu.dt.map { "Reçu de l'iPhone \(Jour.court($0)) à \(Jour.ecrit($0, "HH:mm")). " } ?? ""
        return quand + "Ces données restent chiffrées sur ce Mac. Elles aident à suivre des habitudes, elles ne remplacent pas un avis médical."
    }
}

/// Santé ou Sport sans données : dit quoi faire.
struct SansSante: View {
    let quoi: String
    @Bindable var m = Modele.ici
    var body: some View {
        if let e = m.etat.sante.erreur.s, !m.etat.sante.ouvert.b {
            Vide(symbole: "lock.trianglebadge.exclamationmark", titre: "Santé fermée", texte: e) { EmptyView() }
        } else {
            Vide(symbole: "heart.text.square", titre: "Rien reçu pour l'instant", texte: m.etat.sante.iphone.nul
                ? "Reliez votre iPhone avec l'app Moni-vie pour voir ici \(quoi)." : "Sur l'iPhone, ouvrez Moni-vie et touchez « Envoyer » : \(quoi) arriveront ici.") {
                Button(m.etat.sante.iphone.nul ? "Relier l'iPhone" : "Voir comment faire") { m.page = .relier }.buttonStyle(.borderedProminent)
            }
        }
    }
}

struct CarteMesure: View {
    let x: J
    var body: some View {
        let f = Famille.de(x.famille.t)
        VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 5) {
                Image(systemName: f.symbole).imageScale(.small)
                Text(x.court.t).lineLimit(1)
                Spacer(minLength: 4)
                Text(x.jour.dt.map(Jour.court) ?? "").foregroundStyle(Color.secondary).fontWeight(.regular)
            }.font(.callout.weight(.semibold)).foregroundStyle(f.couleur)
            HStack(alignment: .bottom) {
                VStack(alignment: .leading, spacing: 2) {
                    Text(x.texte.t).font(.title2.weight(.semibold)).monospacedDigit().lineLimit(1).minimumScaleFactor(0.7)
                    if let e = x.evolution.d { Evolution(v: e, sens: x.sens.i, contre: "sur 7 jours") } else { Text(" ").font(.caption) }
                }
                Spacer(minLength: 8)
                Etincelle(v: x.sparkline.l.map(\.d), barres: x.cumul.b, couleur: f.couleur).frame(width: 74, height: 34)
            }
        }
        .padding(14).frame(maxWidth: .infinity, alignment: .leading).background(Teinte.carte, in: .rect(cornerRadius: 14)).overlay { RoundedRectangle(cornerRadius: 14).strokeBorder(Teinte.trait, lineWidth: 0.5) }
        .contentShape(Rectangle()).help(x.info.t).accessibilityElement(children: .combine)
    }
}

/// 7 derniers jours, sans axe.
struct Etincelle: View {
    let v: [Double?]
    let barres: Bool
    let couleur: Color
    var body: some View {
        Canvas { c, t in
            let l = v.compactMap { $0 }
            guard let haut = l.max(), let bas = l.min(), v.count > 1 else { return }
            let pas = t.width / CGFloat(v.count)
            if barres {
                for (i, x) in v.enumerated() {
                    guard let x, haut > 0 else { continue }
                    let h = max(2, t.height * x / haut)
                    c.fill(Path(roundedRect: CGRect(x: CGFloat(i) * pas + 1.5, y: t.height - h, width: pas - 3, height: h), cornerRadius: 2), with: .color(i == v.count - 1 ? couleur : couleur.opacity(0.4)))
                }
            } else {
                let y = { (x: Double) in haut == bas ? t.height / 2 : 4 + (t.height - 8) * (1 - (x - bas) / (haut - bas)) }
                var p = Path(), dernier: CGPoint?
                for (i, x) in v.enumerated() {
                    guard let x else { continue }
                    let q = CGPoint(x: (CGFloat(i) + 0.5) * pas, y: y(x))
                    if dernier == nil { p.move(to: q) } else { p.addLine(to: q) }
                    dernier = q
                }
                c.stroke(p, with: .color(couleur.opacity(0.55)), style: StrokeStyle(lineWidth: 2, lineCap: .round, lineJoin: .round))
                if let d = dernier { c.fill(Path(ellipseIn: CGRect(x: d.x - 3.5, y: d.y - 3.5, width: 7, height: 7)), with: .color(couleur)) }
            }
        }.accessibilityHidden(true)
    }
}

struct Anneaux: View {
    let a: J
    var trait: CGFloat = 15
    var body: some View {
        let l: [(Double, Color)] = [(a.bouger.n / max(1, a.butBouger.n), Teinte.bouger), (a.exercice.n / max(1, a.butExercice.n), Teinte.exercice), (a.debout.n / max(1, a.butDebout.n), Teinte.debout)]
        ZStack {
            ForEach(0..<3, id: \.self) { i in
                let (v, c) = l[i]
                ZStack {
                    Circle().stroke(c.opacity(0.2), lineWidth: trait)
                    Circle().trim(from: 0, to: min(1, max(0.003, v))).stroke(c, style: StrokeStyle(lineWidth: trait, lineCap: .round)).rotationEffect(.degrees(-90))
                    // Deuxième tour : l'objectif est dépassé
                    if v > 1 {
                        Circle().trim(from: 0, to: min(1, v - 1)).stroke(c, style: StrokeStyle(lineWidth: trait, lineCap: .round)).rotationEffect(.degrees(-90)).shadow(color: .black.opacity(0.35), radius: 2)
                    }
                }.padding(CGFloat(i) * (trait + 2) + trait / 2)
            }
        }.accessibilityHidden(true)
    }
}

struct CarteAnneaux: View {
    let a: J
    var body: some View {
        Carte(titre: "Activité", symbole: "flame.fill", couleur: Teinte.bouger, note: "aujourd'hui") {
            HStack(spacing: 22) {
                Anneaux(a: a).frame(width: 128, height: 128)
                VStack(alignment: .leading, spacing: 10) {
                    ligne("Bouger", a.bouger.n, a.butBouger.n, "kcal", Teinte.bouger)
                    ligne("M'entraîner", a.exercice.n, a.butExercice.n, "min", Teinte.exercice)
                    ligne("Me lever", a.debout.n, a.butDebout.n, "h", Teinte.debout)
                }
                Spacer(minLength: 0)
            }
            if !a.connus.b { Text("Objectifs habituels d'Apple : les vôtres arriveront avec l'Apple Watch.").font(.caption).foregroundStyle(.secondary) }
        }
    }
    private func ligne(_ nom: String, _ v: Double, _ but: Double, _ u: String, _ c: Color) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: 5) { Circle().fill(c).frame(width: 8, height: 8); Text(nom).font(.callout) }
            Text("\(nombre(v)) / \(nombre(but)) \(u)").font(.title3.weight(.semibold)).monospacedDigit()
        }.accessibilityElement(children: .combine)
    }
}

// ---------- Sommeil ----------

enum Phase: Int, CaseIterable {
    case profond, paradoxal, leger, endormi, eveil, auLit
    var nom: String { ["Profond", "Paradoxal", "Léger", "Endormi", "Éveillé", "Au lit"][rawValue] }
    var couleur: Color { [Teinte.profond, Teinte.paradoxal, Teinte.leger, Teinte.leger, Teinte.eveil, Color.gray.opacity(0.4)][rawValue] }
}

struct BoutNuit: Identifiable {
    let id: Int
    let du, au: Date
    let phase: Phase
    static func lit(_ n: J) -> [BoutNuit] {
        n.phases.l.enumerated().compactMap { i, p in Phase(rawValue: p.phase.i).map { BoutNuit(id: i, du: Date(timeIntervalSince1970: p.du.n), au: Date(timeIntervalSince1970: p.au.n), phase: $0) } }
    }
    var minutes: Double { au.timeIntervalSince(du) / 60 }
}

struct Hypnogramme: View {
    let bouts: [BoutNuit]
    var axes = true
    var body: some View {
        // « Au lit » n'est montré que si on n'a rien de plus précis
        let precis = bouts.contains { $0.phase != .auLit }
        let l = bouts.filter { !precis || $0.phase != .auLit }
        let lignes = [Phase.eveil, .paradoxal, .leger, .endormi, .profond, .auLit].filter { p in l.contains { $0.phase == p } }
        Chart(l) { b in
            BarMark(xStart: .value("Début", b.du), xEnd: .value("Fin", b.au), y: .value("Phase", b.phase.nom), height: .fixed(axes ? 16 : 12)).foregroundStyle(b.phase.couleur).cornerRadius(3)
        }
        .chartYScale(domain: lignes.map(\.nom))
        .chartXAxis { if axes { AxisMarks(values: .stride(by: .hour, count: 2)) { AxisGridLine(); AxisValueLabel(format: .dateTime.hour()) } } }
        .chartXScale(domain: (l.map(\.du).min() ?? .now)...(l.map(\.au).max() ?? .now))
        .chartYAxis { AxisMarks(preset: .extended, position: .leading) { AxisValueLabel() } }
    }
}

struct CarteNuit: View {
    let nuit: J
    var body: some View {
        let b = BoutNuit.lit(nuit)
        let dort = b.filter { ![.eveil, .auLit].contains($0.phase) }.reduce(0) { $0 + $1.minutes }
        Carte(titre: "Sommeil", symbole: "bed.double.fill", couleur: Famille.de("sommeil").couleur, note: nuit.jour.dt.map { "nuit du \(Jour.ecrit(Jour.plus($0, -1), "d")) au \(Jour.ecrit($0, "d MMMM"))" }) {
            HStack(alignment: .firstTextBaseline) {
                Text(duree(minutes: dort > 0 ? dort : b.reduce(0) { $0 + $1.minutes })).font(.title2.weight(.semibold))
                if let a = b.first?.du, let z = b.last?.au { Text("de \(Jour.ecrit(a, "HH:mm")) à \(Jour.ecrit(z, "HH:mm"))").foregroundStyle(.secondary) }
            }
            Hypnogramme(bouts: b).frame(height: 104)
        }.contentShape(Rectangle())
    }
}

struct PageNuit: View {
    @State private var jour: Date?
    @State private var n = J()
    @State private var mois = J()

    var body: some View {
        Defile(retour: true) {
            Navigation(titre: titre, dernier: (jour ?? Jour.aujourdhui) >= Jour.aujourdhui, bouge: { d in jour = Jour.plus(jour ?? Jour.aujourdhui, d) }, aujourdhui: { jour = Jour.aujourdhui })
            let b = BoutNuit.lit(n)
            if b.isEmpty { Carte { Text("Pas de phases de sommeil pour cette nuit.").foregroundStyle(.secondary) } }
            else {
                Carte { Hypnogramme(bouts: b).frame(height: 200) }
                Grille(mini: 170) {
                    ForEach([Phase.eveil, .paradoxal, .leger, .endormi, .profond], id: \.self) { p in
                        let t = b.filter { $0.phase == p }.reduce(0) { $0 + $1.minutes }
                        let total = b.filter { $0.phase != .auLit }.reduce(0) { $0 + $1.minutes }
                        if t > 0 {
                            Carte {
                                HStack(spacing: 6) { Circle().fill(p.couleur).frame(width: 9, height: 9); Text(p.nom) }
                                Text(duree(minutes: t)).font(.title2.weight(.semibold))
                                Text("\(nombre(t / max(1, total) * 100)) % de la nuit").font(.caption).foregroundStyle(.secondary)
                            }
                        }
                    }
                }
            }
            if mois.series.l.contains(where: { !$0.points.l.isEmpty }) {
                Carte(titre: "Le mois : \(mois.titre.t.lowercased())") { BarresSommeil(r: mois).frame(height: 230) }
            }
        }
        .navigationTitle("Sommeil")
        .task(id: "\(jour.map(Jour.texte) ?? "") \(Modele.ici.vSante)") {
            var a: [String: Any] = [:]
            if let jour { a["date"] = Jour.texte(jour) }
            n = (try? await Moteur.appel("sante.nuit", a)) ?? J()
            if jour == nil { jour = n.jour.dt }
            mois = (try? await Moteur.appel("sante.courbe", ["cles": ["sleep_deep", "sleep_rem", "sleep_light", "sleep_awake"], "periode": "mois", "date": Jour.texte(jour ?? Jour.aujourdhui)])) ?? J()
        }
    }
    private var titre: String { jour.map { "Nuit du \(Jour.ecrit(Jour.plus($0, -1), "EEEE d")) au \(Jour.ecrit($0, "EEEE d MMMM"))" } ?? "Dernière nuit" }
}

struct BarresSommeil: View {
    let r: J
    @State private var vu: Date?
    private let ordre: [(String, String, Color)] = [("sleep_deep", "Profond", Teinte.profond), ("sleep_rem", "Paradoxal", Teinte.paradoxal), ("sleep_light", "Léger", Teinte.leger), ("sleep_awake", "Éveillé", Teinte.eveil)]
    /// Tout en heures (les éveils arrivent en minutes).
    private func h(_ cle: String, _ v: Double) -> Double { cle == "sleep_awake" ? v / 60 : v }
    private func points(_ cle: String) -> [J] { r.series.l.first { $0.cle.t == cle }?.points.l ?? [] }
    private func lignes(_ d: Date) -> [String] {
        ordre.compactMap { cle, nom, _ -> String? in
            let p = points(cle).first { p in p.date.dt.map { Jour.cal.isDate($0, inSameDayAs: d) } ?? false }
            return p.map { "\(nom) : \(duree(minutes: h(cle, $0.v.n) * 60))" }
        }
    }
    var body: some View {
        Chart {
            ForEach(ordre, id: \.0) { cle, nom, _ in
                ForEach(Array(points(cle).enumerated()), id: \.offset) { _, p in
                    BarMark(x: .value("Nuit", p.date.dt ?? .now, unit: .day), y: .value("Heures", h(cle, p.v.n)), width: .ratio(0.7)).foregroundStyle(by: .value("Phase", nom))
                }
            }
            if let vu {
                RuleMark(x: .value("Nuit", vu, unit: .day)).foregroundStyle(Color.secondary.opacity(0.4)).annotation(position: .top, overflowResolution: .init(x: .fit(to: .chart), y: .disabled)) {
                    Bulle(titre: Jour.ecrit(vu, "EEEE d MMMM"), lignes: lignes(vu))
                }
            }
        }
        .chartForegroundStyleScale(domain: ordre.map(\.1), range: ordre.map(\.2))
        .chartYAxisLabel("heures")
        .chartXScale(domain: (r.du.dt ?? .now)...Jour.plus(r.au.dt ?? .now, 1))
        .modifier(Survol(date: $vu))
    }
}

// ---------- Signes, tendances ----------

struct CarteSignes: View {
    let l: [J]
    var body: some View {
        let hors = l.filter { $0.etat.i != 0 }.count
        Carte {
            Label(hors == 0 ? "Tout est dans vos valeurs habituelles." : hors == 1 ? "Une valeur sort de vos habitudes." : "\(hors) valeurs sortent de vos habitudes.", systemImage: hors == 0 ? "checkmark.circle.fill" : "exclamationmark.circle.fill")
                .foregroundStyle(hors == 0 ? Teinte.bien : Teinte.attention).font(.headline)
            Grille(mini: 150) {
                ForEach(l, id: \.cle.t) { x in
                    HStack(spacing: 12) {
                        // La bande = la fourchette habituelle ; le point = cette nuit
                        ZStack {
                            Capsule().fill(Teinte.piste).frame(width: 10, height: 64)
                            Capsule().fill(Famille.de("vitaux").couleur.opacity(0.25)).frame(width: 10, height: 32)
                            Circle().fill(x.etat.i == 0 ? Famille.de("vitaux").couleur : Teinte.attention).frame(width: 12, height: 12).overlay { Circle().strokeBorder(Teinte.carte, lineWidth: 2) }.offset(y: -x.position.n * 16)
                        }.frame(width: 14)
                        VStack(alignment: .leading, spacing: 2) {
                            Text(x.court.t).font(.caption).foregroundStyle(.secondary)
                            Text(x.texte.t).font(.headline).monospacedDigit()
                            Text(x.etat.i == 0 ? "habituel" : x.etat.i > 0 ? "plus haut" : "plus bas").font(.caption).foregroundStyle(x.etat.i == 0 ? Color.secondary : Teinte.attention)
                        }
                        Spacer(minLength: 0)
                    }.help("D'habitude : \(x.fourchette.t)").accessibilityElement(children: .combine)
                }
            }
        }
    }
}

struct CarteTendance: View {
    let x: J
    var body: some View {
        let f = Famille.de(x.famille.t)
        Carte(titre: x.nom.t, symbole: x.hausse.b ? "arrow.up.circle.fill" : "arrow.down.circle.fill", couleur: x.bien.nul ? .secondary : x.bien.b ? Teinte.bien : Teinte.attention) {
            Text(x.texte.t).font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            // Deux barres sur la même échelle, avec leur valeur
            let haut = max(x.recent.n, x.avant.n, 0.0001)
            barre("3 mois d'avant", x.avant.n / haut, x.avantTexte.t, f.couleur.opacity(0.4))
            barre("4 semaines", x.recent.n / haut, x.recentTexte.t, f.couleur)
        }.contentShape(Rectangle())
    }
    private func barre(_ nom: String, _ v: Double, _ t: String, _ c: Color) -> some View {
        VStack(alignment: .leading, spacing: 3) {
            HStack { Text(nom).foregroundStyle(.secondary); Spacer(); Text(t).monospacedDigit() }.font(.caption)
            GeometryReader { g in ZStack(alignment: .leading) { Capsule().fill(Teinte.piste); Capsule().fill(c).frame(width: max(6, g.size.width * v)) } }.frame(height: 6)
        }
    }
}

struct ChoixEpingles: View {
    let mesures: [J]
    @Binding var epingles: String
    var body: some View {
        List {
            ForEach(Famille.toutes) { f in
                let l = mesures.filter { $0.famille.t == f.id }
                if !l.isEmpty {
                    Section(f.nom) { ForEach(l, id: \.cle.t) { x in Toggle(x.nom.t, isOn: lien(x.cle.t)) } }
                }
            }
        }.frame(width: 320, height: 420)
    }
    private func lien(_ c: String) -> Binding<Bool> { .epingle($epingles, c) }
}

extension Binding where Value == Bool {
    static func epingle(_ e: Binding<String>, _ c: String) -> Binding<Bool> {
        Binding(get: { e.wrappedValue.split(separator: ",").contains(Substring(c)) }, set: { oui in
            var l = e.wrappedValue.split(separator: ",").map(String.init).filter { $0 != c }
            if oui { l.append(c) }
            e.wrappedValue = l.joined(separator: ",")
        })
    }
}

struct PageFamille: View {
    let famille: Famille
    let mesures: [J]
    let nuit: J
    var body: some View {
        Defile(retour: true) {
            if famille.id == "sommeil", !nuit.nul { NavigationLink(value: Sante.Lieu.nuit) { CarteNuit(nuit: nuit) }.buttonStyle(.plain) }
            Grille { ForEach(mesures, id: \.cle.t) { x in NavigationLink(value: Sante.Lieu.mesure(x.cle.t)) { CarteMesure(x: x) }.buttonStyle(.plain) } }
        }.navigationTitle(famille.nom)
    }
}

// ---------- Une mesure ----------

struct PageMesure: View {
    let cle: String
    let mesure: J
    @Binding var epingles: String
    @AppStorage("periodeSante") private var periode = "semaine"
    @State private var jour = Jour.aujourdhui
    @State private var r = J()
    @State private var tableau = false

    /// La tension se lit à deux.
    private var cles: [String] { ["systolic", "diastolic"].contains(cle) ? ["systolic", "diastolic"] : [cle] }
    private static let periodes = [("jour", "J"), ("semaine", "S"), ("mois", "M"), ("6mois", "6 M"), ("annee", "A")]

    var body: some View {
        let f = Famille.de(mesure.famille.t)
        let s = r.series.l
        Defile(retour: true) {
            Picker("Période", selection: $periode) { ForEach(Self.periodes, id: \.0) { Text($0.1).tag($0.0) } }.pickerStyle(.segmented).labelsHidden().frame(maxWidth: 380)
            Navigation(titre: r.titre.t, dernier: r.dernier.b, bouge: { d in
                let (u, n): (Calendar.Component, Int) = ["jour": (.day, 1), "semaine": (.day, 7), "mois": (.month, 1), "6mois": (.day, 182)][periode] ?? (.year, 1)
                jour = min(Jour.aujourdhui, Jour.plus(jour, d * n, u))
            }, aujourdhui: { jour = Jour.aujourdhui })
            Carte {
                HStack(alignment: .firstTextBaseline, spacing: 18) {
                    ForEach(s, id: \.cle.t) { x in
                        VStack(alignment: .leading, spacing: 1) {
                            Text(periode == "jour" && x.cumul.b ? "Total" : s.count > 1 ? x.court.t : "Moyenne").font(.caption).foregroundStyle(.secondary)
                            Text(x.moyenne.s ?? "Aucune donnée").font(.title.weight(.semibold)).monospacedDigit()
                        }
                    }
                    if s.count == 1, let e = s[0].evolution.d { Evolution(v: e, sens: s[0].sens.i, contre: "par rapport à avant") }
                    Spacer()
                }
                Courbe(r: r, periode: periode, couleur: f.couleur).frame(height: 300)
            }
            Grille(mini: 260) {
                if let x = s.first, x.jours.i > 0, periode != "jour" {
                    Carte(titre: "Sur la période") {
                        if x.cumul.b, let t = x.total.s { LignePaire(nom: "Total", valeur: t) }
                        LignePaire(nom: "Plus haut", valeur: x.max.t)
                        LignePaire(nom: "Plus bas", valeur: x.min.t)
                        LignePaire(nom: "Jours mesurés", valeur: "\(x.jours.i)")
                    }
                }
                Carte(titre: mesure.info.t.isEmpty ? mesure.nom.t : "À propos") {
                    if !mesure.info.t.isEmpty { Text(mesure.info.t).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true) }
                    Toggle("Épinglé dans le résumé", isOn: .epingle($epingles, cle))
                }
            }
            if !(s.first?.points.l.isEmpty ?? true) {
                DisclosureGroup("Voir les valeurs", isExpanded: $tableau) {
                    ForEach(Array(s.enumerated()), id: \.offset) { _, x in
                        VStack(spacing: 6) { ForEach(Array(x.points.l.enumerated()), id: \.offset) { _, p in LignePaire(nom: (s.count > 1 ? x.court.t + " · " : "") + Courbe.titre(p, periode), valeur: p.texte.s ?? "\(nombre(p.v.n, x.decimales.i)) \(x.unite.t)") } }.padding(.top, 8)
                    }
                }
            }
        }
        .navigationTitle(mesure.nom.s ?? "Mesure")
        .task(id: "\(periode) \(Jour.texte(jour)) \(Modele.ici.vSante)") {
            #if DEBUG
            if let p = Essai.lit("PERIODE") { periode = p }
            #endif
            if let x = try? await Moteur.appel("sante.courbe", ["cles": cles, "periode": periode, "date": Jour.texte(jour)]), !Task.isCancelled { r = x }
        }
    }
}

/// Barres pour les cumuls, fourchettes pour le pouls, ligne pour le reste.
struct Courbe: View {
    let r: J
    let periode: String
    let couleur: Color
    @State private var vu: Date?

    private var unite: Calendar.Component { ["jour": .hour, "6mois": .weekOfYear, "annee": .month][periode] ?? .day }
    private static func date(_ p: J) -> Date { let d = p.date.dt ?? .now; return p.heure.nul ? d : Jour.plus(d, p.heure.i, .hour) }

    static func titre(_ p: J, _ periode: String) -> String {
        let d = date(p)
        switch periode {
        case "jour": return p.heure.nul ? "Journée" : "\(p.heure.i) h – \(p.heure.i + 1) h"
        case "6mois": return "Semaine du \(Jour.ecrit(d, "d MMMM")), en moyenne"
        case "annee": return Jour.ecrit(d, "MMMM yyyy").maj + ", en moyenne"
        default: return Jour.ecrit(d, "EEEE d MMMM").maj
        }
    }

    var body: some View {
        let s = r.series.l
        let cumul = s.first?.cumul.b ?? true
        let plage = s.first?.cle.t == "hr_avg"
        let valeurs = s.flatMap { $0.points.l.flatMap { plage ? [$0.min.d ?? $0.v.n, $0.max.d ?? $0.v.n] : [$0.v.n] } }
        let (bas, haut) = (valeurs.min() ?? 0, valeurs.max() ?? 1)
        let marge = max((haut - bas) * 0.15, abs(haut) * 0.01, 0.5)
        Chart {
            ForEach(Array(s.enumerated()), id: \.offset) { i, x in
                let c = i == 0 ? couleur : Teinte.serie(0)
                ForEach(Array(x.points.l.enumerated()), id: \.offset) { _, p in marque(x, p, c, cumul, plage) }
                if s.count == 1, periode != "jour", let m = x.moyenneValeur.d, x.points.l.count > 1 {
                    RuleMark(y: .value("Moyenne", m)).foregroundStyle(Color.secondary.opacity(0.7)).lineStyle(StrokeStyle(lineWidth: 1, dash: [4, 4]))
                }
            }
            if let vu, let p = proche(vu) {
                RuleMark(x: .value("Date", Self.date(p), unit: unite)).foregroundStyle(Color.secondary.opacity(0.4)).annotation(position: .top, spacing: 0, overflowResolution: .init(x: .fit(to: .chart), y: .fit(to: .chart))) {
                    Bulle(titre: Self.titre(p, periode), lignes: lignes(p, plage))
                }
            }
        }
        .chartXScale(domain: debut...fin)
        .chartYScale(domain: cumul ? 0...max(haut * 1.08, 0.001) : (bas - marge)...(haut + marge))
        .chartYAxis { AxisMarks { v in AxisGridLine().foregroundStyle(Teinte.trait); AxisValueLabel { if let d = v.as(Double.self) { Text(nombre(d, haut - bas < 5 && haut < 1000 ? 1 : 0)) } } } }
        .chartXAxis { axe }
        .chartLegend(.hidden)
        .overlay(alignment: .topLeading) {
            if s.count > 1 { HStack(spacing: 12) { ForEach(Array(s.enumerated()), id: \.offset) { i, x in HStack(spacing: 4) { Circle().fill(i == 0 ? couleur : Teinte.serie(0)).frame(width: 8, height: 8); Text(x.court.t).font(.caption) } } } }
        }
        .overlay { if valeurs.isEmpty { Text("Aucune donnée sur cette période").foregroundStyle(.secondary) } }
        .modifier(Survol(date: $vu))
    }

    @ChartContentBuilder private func marque(_ x: J, _ p: J, _ c: Color, _ cumul: Bool, _ plage: Bool) -> some ChartContent {
        let d = Self.date(p)
        if cumul {
            BarMark(x: .value("Date", d, unit: unite), y: .value(x.nom.t, p.v.n), width: .ratio(0.7)).foregroundStyle(c).cornerRadius(4)
        } else if plage, let a = p.min.d, let b = p.max.d {
            BarMark(x: .value("Date", d, unit: unite), yStart: .value("Plus bas", a), yEnd: .value("Plus haut", b), width: .ratio(0.35)).foregroundStyle(c.opacity(0.35)).cornerRadius(4)
            PointMark(x: .value("Date", d, unit: unite), y: .value(x.nom.t, p.v.n)).foregroundStyle(c).symbolSize(36)
        } else {
            LineMark(x: .value("Date", d, unit: unite), y: .value("Valeur", p.v.n), series: .value("Mesure", x.court.t)).foregroundStyle(c).lineStyle(StrokeStyle(lineWidth: 2)).interpolationMethod(.monotone)
            PointMark(x: .value("Date", d, unit: unite), y: .value("Valeur", p.v.n)).foregroundStyle(c).symbolSize(x.points.l.count > 20 ? 18 : 50)
        }
    }

    private func lignes(_ p: J, _ plage: Bool) -> [String] {
        let s = r.series.l
        return s.compactMap { x -> String? in
            guard let q = x.points.l.first(where: { Self.date($0) == Self.date(p) }) else { return nil }
            let v = q.texte.s ?? "\(nombre(q.v.n, x.decimales.i)) \(x.unite.t)"
            if plage && q.min.d != nil { return "\(v) (de \(nombre(q.min.n)) à \(nombre(q.max.n)))" }
            return s.count > 1 ? "\(x.court.t) : \(v)" : v
        }
    }

    private var debut: Date { r.du.dt ?? Jour.aujourdhui }
    private var fin: Date { Jour.plus(r.au.dt ?? Jour.aujourdhui, 1) }

    private func proche(_ d: Date) -> J? {
        r.series.l.flatMap(\.points.l).first { p in Jour.cal.dateInterval(of: unite, for: Self.date(p))?.contains(d) ?? false }
    }

    @AxisContentBuilder private var axe: some AxisContent {
        switch periode {
        case "jour": AxisMarks(values: .stride(by: .hour, count: 6)) { AxisGridLine().foregroundStyle(Teinte.trait); AxisValueLabel(format: .dateTime.hour()) }
        case "semaine": AxisMarks(values: .stride(by: .day)) { AxisValueLabel(format: .dateTime.weekday(.abbreviated), centered: true) }
        case "mois": AxisMarks(values: .stride(by: .day, count: 7)) { AxisGridLine().foregroundStyle(Teinte.trait); AxisValueLabel(format: .dateTime.day()) }
        case "6mois": AxisMarks(values: .stride(by: .month)) { AxisGridLine().foregroundStyle(Teinte.trait); AxisValueLabel(format: .dateTime.month(.abbreviated)) }
        default: AxisMarks(values: .stride(by: .month)) { AxisValueLabel(format: .dateTime.month(.narrow), centered: true) }
        }
    }
}

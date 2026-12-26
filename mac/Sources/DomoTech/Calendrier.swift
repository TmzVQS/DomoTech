import SwiftUI

/// Calendrimoi : mois, semaine, jour, agenda, année ; ajout en une phrase ou par le formulaire.
struct Calendrier: View {
    @Bindable var m = Modele.ici
    @AppStorage("vueCalendrier") private var vue = "mois"
    @State private var etat = J()
    @State private var choisi = Jour.aujourdhui
    @State private var jours: [String: [J]] = [:]
    @State private var phrase = ""
    @State private var lu = J()
    @State private var habitude = true
    @State private var cherche = ""
    @State private var trouves: [J] = []
    @State private var detail: Choix?
    @State private var formulaire: Formulaire.Ouvert?
    @State private var version = 0
    @FocusState private var ecrit: Bool

    struct Choix: Identifiable { let o: J; var id: String { o.uid.t + o.debut.t } }

    private static let vues = [("mois", "Mois"), ("semaine", "Semaine"), ("jour", "Jour"), ("agenda", "Agenda"), ("annee", "Année")]

    var body: some View {
        Group {
            switch etat.etat.t {
            case "pret": page
            case "vide": Vide(symbole: "calendar", titre: "Aucun calendrier reçu", texte: "Reliez le téléphone où se trouve Calendrimoi, ou glissez ici une de ses sauvegardes.") { Button("Relier un téléphone") { m.page = .relier }.buttonStyle(.borderedProminent) }
            case "motdepasse": MotDePasse { version += 1 }
            case "erreur": Vide(symbole: "exclamationmark.triangle", titre: "Calendrier illisible", texte: etat.erreur.t) { EmptyView() }
            default: ProgressView().frame(maxWidth: .infinity, maxHeight: .infinity)
            }
        }
        .navigationTitle("Calendrier")
        .task(id: "\(m.vEtat) \(version)") {
            #if DEBUG
            if etat.nul {
                if let p = Essai.lit("CALENDRIER_MDP") { _ = try? await Moteur.appel("cal.motdepasse", ["mdp": p]) }
                if let v = Essai.lit("VUE_ESSAI") { vue = v }
                if let p = Essai.lit("PHRASE") { phrase = p; ecrit = true }
                if let c = Essai.lit("CHERCHE") { cherche = c }
            }
            #endif
            etat = (try? await Moteur.appel("cal.etat")) ?? J()
            await relit()
            #if DEBUG
            if Essai.lit("FORM") != nil, formulaire == nil { await ouvre("cal.nouveau", ["jour": Jour.texte(choisi)]) }
            if Essai.lit("DETAIL") != nil, detail == nil { detail = jours.values.flatMap { $0 }.first { !$0.lieu.t.isEmpty }.map { Choix(o: $0) } }
            #endif
        }
        .onChange(of: m.jourVoulu, initial: true) { _, d in if let d { choisi = d; m.jourVoulu = nil } }
        .task(id: "\(vue) \(Jour.texte(choisi))") { if etat.etat.t == "pret" { await relit() } }
        .task(id: "\(cherche) \(version)") {
            guard cherche.count > 1 else { trouves = []; return }
            try? await Task.sleep(for: .milliseconds(200))
            if !Task.isCancelled { trouves = (try? await Moteur.appel("cal.cherche", ["texte": cherche]).l) ?? [] }
        }
        .task(id: "\(phrase) \(habitude) \(Jour.texte(choisi)) \(version)") {
            try? await Task.sleep(for: .milliseconds(60))
            if !Task.isCancelled, let x = try? await Moteur.appel("cal.phrase", ["texte": phrase, "jour": Jour.texte(choisi), "habitude": habitude]), !Task.isCancelled { lu = x }
        }
        .sheet(item: $detail) { c in Detail(o: c.o, modifie: { e in detail = nil; formulaire = .init(e: e.objet) }, fait: { t in detail = nil; m.message = t; version += 1 }) }
        .sheet(item: $formulaire) { f in Formulaire(ouvert: f, etat: etat) { jour, t in formulaire = nil; if let jour { choisi = jour }; if let t { m.message = t }; version += 1 } }
    }

    private var plage: (Date, Date) {
        switch vue {
        case "mois": let d = Jour.debut(Jour.debut(choisi, .month), .weekOfYear); return (d, Jour.plus(d, 41))
        case "semaine": let d = Jour.debut(choisi, .weekOfYear); return (d, Jour.plus(d, 6))
        case "jour": return (choisi, choisi)
        case "agenda": return (choisi, Jour.plus(choisi, 60))
        default: let d = Jour.debut(choisi, .year); return (d, Jour.plus(Jour.plus(d, 1, .year), -1))
        }
    }

    private func relit() async {
        let (a, b) = plage
        guard let r = try? await Moteur.appel("cal.jours", ["du": Jour.texte(a), "au": Jour.texte(b)]), !Task.isCancelled else { return }
        jours = r.objet.mapValues { J($0).l }
    }

    private func ouvre(_ methode: String, _ a: [String: Any]) async { if let e = await m.fait(methode, a) { formulaire = .init(e: e.objet) } }

    private var page: some View {
        VStack(spacing: 12) {
            if etat.peutAjouter.b { saisie }
            // Assez large : tout sur une ligne ; sinon les vues passent dessous
            ViewThatFits(in: .horizontal) {
                HStack(spacing: 12) { navigation; Spacer(minLength: 8); choixVue.fixedSize(); options }
                VStack(alignment: .leading, spacing: 8) { HStack { navigation; Spacer(minLength: 0); options }; choixVue }
            }
            if !cherche.isEmpty { resultats }
            else {
                switch vue {
                case "mois": Mois(choisi: $choisi, jours: jours, ouvre: { detail = Choix(o: $0) }, nouveau: nouveau)
                case "semaine": Heures(debut: Jour.debut(choisi, .weekOfYear), nb: 7, choisi: $choisi, jours: jours, ouvre: { detail = Choix(o: $0) }, nouveau: nouveau).id("s")
                case "jour": Heures(debut: choisi, nb: 1, choisi: $choisi, jours: jours, ouvre: { detail = Choix(o: $0) }, nouveau: nouveau).id("j")
                case "agenda": agenda
                default: Annee(annee: choisi, jours: jours) { choisi = $0; vue = "mois" }
                }
            }
        }.padding(16)
    }

    private func nouveau(_ d: Date, _ h: Int?) {
        guard etat.peutAjouter.b else { return }
        var a: [String: Any] = ["jour": Jour.texte(d)]
        if let h { a["heure"] = h }
        Task { await ouvre("cal.nouveau", a) }
    }

    private var navigation: some View {
        Navigation(titre: titre, dernier: false, bouge: { n in choisi = Jour.plus(choisi, n * (vue == "agenda" ? 30 : 1), ["mois": .month, "semaine": .weekOfYear, "annee": .year][vue] ?? .day) }, aujourdhui: { choisi = Jour.aujourdhui })
    }
    private var choixVue: some View { Picker("Vue", selection: $vue) { ForEach(Self.vues, id: \.0) { Text($0.1).tag($0.0) } }.pickerStyle(.segmented).labelsHidden() }

    private var options: some View {
        HStack(spacing: 8) {
            TextField("Rechercher", text: $cherche).textFieldStyle(.roundedBorder).frame(width: 130)
            Menu {
                ForEach(etat.calendriers.l, id: \.id.i) { c in Toggle(c.nom.t, isOn: Binding(get: { c.visible.b }, set: { v in Task { await m.fait("cal.reglages", ["calendrier": c.id.i, "montre": v]); version += 1 } })) }
            } label: { Image(systemName: "line.3.horizontal.decrease.circle") }.menuStyle(.borderlessButton).fixedSize().help("Calendriers affichés").accessibilityLabel("Calendriers affichés")
            if etat.peutAjouter.b { Button { nouveau(choisi, nil) } label: { Image(systemName: "plus") }.help("Nouveau rendez-vous").accessibilityLabel("Nouveau rendez-vous") }
        }
    }

    private var titre: String {
        switch vue {
        case "mois": return Jour.ecrit(choisi, "MMMM yyyy").maj
        case "semaine": let (a, b) = plage; return "\(Jour.ecrit(a, Jour.cal.isDate(a, equalTo: b, toGranularity: .month) ? "d" : "d MMM")) – \(Jour.ecrit(b, "d MMM yyyy"))"
        case "jour": return Jour.ecrit(choisi, "EEEE d MMMM").maj
        case "agenda": return "À partir du \(Jour.ecrit(choisi, "d MMMM"))"
        default: return Jour.ecrit(choisi, "yyyy")
        }
    }

    // ---------- Ajout en une phrase ----------

    private var saisie: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack {
                Image(systemName: "sparkle.magnifyingglass").foregroundStyle(.secondary)
                TextField("Écrivez le rendez-vous : Dentiste de Lyon à Paris mardi de 8h à 10h", text: $phrase).textFieldStyle(.plain).font(.title3).focused($ecrit).onSubmit(ajoute)
                    .onExitCommand { phrase = "" }
                if !phrase.isEmpty { Button { phrase = "" } label: { Image(systemName: "xmark.circle.fill") }.buttonStyle(.plain).foregroundStyle(.secondary).accessibilityLabel("Effacer") }
            }
            if ecrit || !phrase.isEmpty {
                if !lu.idees.l.isEmpty {
                    ScrollView(.horizontal, showsIndicators: false) {
                        HStack(spacing: 6) {
                            Text(lu.genre.t).font(.caption).foregroundStyle(.secondary)
                            ForEach(lu.idees.l, id: \.nom.t) { i in Button { phrase = i.phrase.t; ecrit = true } label: { HStack(spacing: 4) { Text(i.nom.t); if !i.detail.t.isEmpty { Text(i.detail.t).foregroundStyle(.secondary) } }.font(.callout) }.buttonStyle(.bordered).buttonBorderShape(.capsule) }
                        }
                    }
                }
                if !phrase.isEmpty { compris }
            }
        }
        .padding(12).background(Teinte.carte, in: .rect(cornerRadius: 12)).overlay { RoundedRectangle(cornerRadius: 12).strokeBorder(Teinte.trait) }
    }

    private var compris: some View {
        VStack(alignment: .leading, spacing: 4) {
            if let t = lu.titre.s {
                Text(t).font(.headline)
                Text([lu.quand.s?.maj, lu.repetition.s, lu.rappels.textes.isEmpty ? nil : "rappel " + lu.rappels.textes.joined(separator: ", ")].compactMap { $0 }.joined(separator: " · "))
                if !lu.lieu.t.isEmpty { Label(lu.lieu.t, systemImage: "mappin"); if lu.lieuFini.b { Trajet(de: lu.depart.t, a: lu.lieu.t, mode: lu.mode.t, debut: lu.debut.s) } }
                if !lu.commeDHabitude.textes.isEmpty { Text("Comme d'habitude : " + lu.commeDHabitude.textes.joined(separator: " · ")).font(.caption).foregroundStyle(.secondary) }
            }
            if let x = lu.manque.s { Text(x).foregroundStyle(.secondary) }
            ForEach(lu.conseils.textes, id: \.self) { Text($0).foregroundStyle(Teinte.attention) }
            HStack {
                Button("Ajouter", action: ajoute).buttonStyle(.borderedProminent).disabled(lu.editeur.nul)
                Button("Plus d'options") { formulaire = .init(e: lu.editeur.objet); phrase = "" }.disabled(lu.editeur.nul)
                if let p = lu.prevu.s { Button(habitude ? "Pas comme d'habitude" : "Comme d'habitude : \(p)") { habitude.toggle() } }
            }.padding(.top, 2)
        }
    }

    private func ajoute() {
        guard !lu.editeur.nul else { return }
        let texte = phrase
        Task {
            // Relu juste avant : la dernière lettre tapée compte
            guard let x = try? await Moteur.appel("cal.phrase", ["texte": texte, "jour": Jour.texte(choisi), "habitude": habitude]), !x.editeur.nul else { return }
            if let r = await m.fait("cal.enregistre", ["editeur": x.editeur.objet]) { m.message = r.texte.t + " Il partira au téléphone à son prochain passage."; if let d = r.jour.dt { choisi = d }; phrase = ""; habitude = true; version += 1 }
        }
    }

    // ---------- Listes ----------

    private var agenda: some View {
        List {
            ForEach(jours.keys.sorted(), id: \.self) { k in
                Section(Jour.lit(k).map { Jour.ecrit($0, "EEEE d MMMM").maj } ?? k) { ForEach(jours[k]!.map { Choix(o: $0) }) { c in LigneRdv(o: c.o, date: false).onTapGesture { if !c.o.ferie.b { detail = c } } } }
            }
        }.clipShape(.rect(cornerRadius: 12)).overlay { if jours.isEmpty { Text("Rien de prévu").foregroundStyle(.secondary) } }
    }
    private var resultats: some View {
        List(trouves.map { Choix(o: $0) }) { c in LigneRdv(o: c.o, date: true).onTapGesture { detail = c } }.clipShape(.rect(cornerRadius: 12)).overlay { if trouves.isEmpty { Text("Aucun rendez-vous trouvé").foregroundStyle(.secondary) } }
    }
}

private struct LigneRdv: View {
    let o: J
    let date: Bool
    var body: some View {
        HStack(spacing: 10) {
            Capsule().fill(Teinte.argb(o.couleur.i)).frame(width: 4, height: 30)
            VStack(alignment: .leading, spacing: 1) { Text(o.titre.t).fontWeight(.medium); Text([date ? o.jourLong.t.maj : nil, o.ferie.b ? "jour férié" : o.quand.t, o.lieu.t.isEmpty ? nil : o.lieu.t].compactMap { $0 }.joined(separator: " · ")).font(.caption).foregroundStyle(.secondary).lineLimit(1) }
            Spacer()
            if o.attente.b { Image(systemName: "arrow.up.circle").foregroundStyle(Teinte.attention).help("En attente du téléphone") }
        }.contentShape(Rectangle()).padding(.vertical, 2)
    }
}

/// Pastille d'un rendez-vous ; la couleur du texte suit celle du fond.
private struct Pastille: View {
    let o: J
    var heure = true
    var body: some View {
        let c = Teinte.argb(o.couleur.i)
        HStack(spacing: 4) {
            if heure, !o.journee.b, let d = o.debut.dt { Text(Jour.ecrit(d, "HH:mm")).foregroundStyle(.secondary) }
            Text(o.titre.t).fontWeight(.medium)
            Spacer(minLength: 0)
        }
        .font(.caption).lineLimit(1).padding(.horizontal, 5).padding(.vertical, 2)
        .background(c.opacity(0.2), in: .rect(cornerRadius: 4)).overlay(alignment: .leading) { Rectangle().fill(c).frame(width: 3).clipShape(.rect(topLeadingRadius: 4, bottomLeadingRadius: 4)) }
        .contentShape(Rectangle()).help("\(o.titre.t) · \(o.quand.t)")
    }
}

private struct Mois: View {
    @Binding var choisi: Date
    let jours: [String: [J]]
    let ouvre: (J) -> Void
    let nouveau: (Date, Int?) -> Void

    var body: some View {
        let mois = Jour.debut(choisi, .month)
        let d0 = Jour.debut(mois, .weekOfYear)
        let nb = Jour.cal.dateComponents([.day], from: d0, to: Jour.plus(mois, 1, .month)).day ?? 42
        let semaines = Int((Double(nb) / 7).rounded(.up))
        GeometryReader { g in
            let h = max(58, (g.size.height - 24) / CGFloat(semaines))
            // Ce qui tient dans la case (hauteur d'une pastille : 20)
            let place = max(1, Int((h - 28) / 20))
            ScrollView {
                VStack(spacing: 0) {
                    HStack(spacing: 0) { ForEach(0..<7, id: \.self) { i in Text(Jour.ecrit(Jour.plus(d0, i), "EEE").uppercased()).font(.caption2.weight(.semibold)).foregroundStyle(.secondary).frame(maxWidth: .infinity) } }.frame(height: 24)
                    ForEach(0..<semaines, id: \.self) { s in
                        HStack(spacing: 0) { ForEach(0..<7, id: \.self) { i in caseJour(Jour.plus(d0, s * 7 + i), mois, place).frame(width: g.size.width / 7, height: h) } }
                    }
                }
            }.scrollBounceBehavior(.basedOnSize)
        }.background(Teinte.carte, in: .rect(cornerRadius: 12)).clipShape(.rect(cornerRadius: 12))
    }

    private func caseJour(_ d: Date, _ mois: Date, _ place: Int) -> some View {
        let l = jours[Jour.texte(d)] ?? []
        let ici = Jour.cal.isDate(d, equalTo: mois, toGranularity: .month)
        let auj = d == Jour.aujourdhui
        let montre = l.count > place ? max(0, place - 1) : l.count
        return VStack(alignment: .leading, spacing: 2) {
            Text("\(Jour.cal.component(.day, from: d))").font(.callout.weight(auj ? .bold : .regular)).foregroundStyle(auj ? Color.white : ici ? .primary : .secondary).frame(minWidth: 22, minHeight: 22).background { if auj { Circle().fill(Teinte.mal) } }
            ForEach(Array(l.prefix(montre).enumerated()), id: \.offset) { _, o in Pastille(o: o).onTapGesture { if !o.ferie.b { ouvre(o) } else { choisi = d } } }
            if l.count > montre { Text("+ \(l.count - montre)").font(.caption2).foregroundStyle(.secondary).padding(.leading, 4).help(l.dropFirst(montre).map(\.titre.t).joined(separator: "\n")) }
            Spacer(minLength: 0)
        }
        .padding(3).frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading).clipped()
        .background(Jour.cal.isDate(d, inSameDayAs: choisi) ? Color.accentColor.opacity(0.1) : .clear).overlay(alignment: .top) { Teinte.trait.frame(height: 1) }.overlay(alignment: .leading) { Teinte.trait.frame(width: 1) }
        .contentShape(Rectangle()).onTapGesture(count: 2) { nouveau(d, nil) }.simultaneousGesture(TapGesture().onEnded { choisi = d })
        .accessibilityElement(children: .contain).accessibilityLabel(Jour.ecrit(d, "EEEE d MMMM"))
    }
}

/// Jour ou semaine, heure par heure.
private struct Heures: View {
    let debut: Date
    let nb: Int
    @Binding var choisi: Date
    let jours: [String: [J]]
    let ouvre: (J) -> Void
    let nouveau: (Date, Int?) -> Void
    private let h: CGFloat = 46, marge: CGFloat = 46

    var body: some View {
        let dates = (0..<nb).map { Jour.plus(debut, $0) }
        VStack(spacing: 0) {
            HStack(alignment: .top, spacing: 0) {
                Color.clear.frame(width: marge, height: 1)
                ForEach(dates, id: \.self) { d in
                    VStack(spacing: 3) {
                        Text(Jour.ecrit(d, "EEE d").uppercased()).font(.caption.weight(d == Jour.aujourdhui ? .bold : .medium)).foregroundStyle(d == Jour.aujourdhui ? Teinte.mal : .secondary)
                        ForEach(Array((jours[Jour.texte(d)] ?? []).filter { longue($0) }.prefix(4).enumerated()), id: \.offset) { _, o in Pastille(o: o, heure: false).onTapGesture { if !o.ferie.b { ouvre(o) } } }
                    }.padding(3).frame(maxWidth: .infinity)
                }
            }.fixedSize(horizontal: false, vertical: true)
            Divider()
            ScrollViewReader { s in
                ScrollView {
                    ZStack(alignment: .topLeading) {
                        VStack(spacing: 0) { ForEach(0..<24, id: \.self) { i in
                            HStack(alignment: .top, spacing: 6) { Text(i == 0 ? "" : "\(i) h").font(.caption2).foregroundStyle(.secondary).frame(width: marge - 8, alignment: .trailing).offset(y: -6); VStack { Divider(); Spacer(minLength: 0) } }.frame(height: h).id(i)
                        } }
                        GeometryReader { g in
                            let l = (g.size.width - marge) / CGFloat(nb)
                            ForEach(Array(dates.enumerated()), id: \.offset) { i, d in
                                Color.clear.contentShape(Rectangle()).frame(width: l, height: h * 24).offset(x: marge + l * CGFloat(i)).onTapGesture(count: 2) { p in nouveau(d, Int(p.y / h)) }
                                ForEach(Array(colonnes(d).enumerated()), id: \.offset) { _, c in
                                    bloc(c.o).frame(width: max(8, l / CGFloat(c.sur) - 3), height: max(20, c.h - 2)).offset(x: marge + l * CGFloat(i) + l / CGFloat(c.sur) * CGFloat(c.col) + 1, y: c.y)
                                }
                                if i > 0 { Teinte.trait.frame(width: 1, height: h * 24).offset(x: marge + l * CGFloat(i)) }
                                if d == Jour.aujourdhui { TimelineView(.everyMinute) { t in let c = Jour.cal.dateComponents([.hour, .minute], from: t.date); Rectangle().fill(Teinte.mal).frame(width: l, height: 2).offset(x: marge + l * CGFloat(i), y: h * (CGFloat(c.hour!) + CGFloat(c.minute!) / 60)) }.allowsHitTesting(false) }
                            }
                        }
                    }.frame(height: h * 24).padding(.top, 8)
                }.onAppear { s.scrollTo(7, anchor: .top) }
            }
        }.background(Teinte.carte, in: .rect(cornerRadius: 12)).clipShape(.rect(cornerRadius: 12))
    }

    private func longue(_ o: J) -> Bool { o.journee.b || o.jour.t != o.dernier.t }

    private struct Place { let o: J; let y, h: CGFloat; var col = 0, sur = 1 }

    /// Rendez-vous en même temps : côte à côte.
    private func colonnes(_ d: Date) -> [Place] {
        var l = (jours[Jour.texte(d)] ?? []).filter { !longue($0) }.compactMap { o -> Place? in
            guard let a = o.debut.dt, let b = o.fin.dt else { return nil }
            let c = Jour.cal.dateComponents([.hour, .minute], from: a)
            return Place(o: o, y: h * (CGFloat(c.hour!) + CGFloat(c.minute!) / 60), h: h * b.timeIntervalSince(a) / 3600)
        }
        var i = 0
        while i < l.count {
            // Groupe de rendez-vous qui se chevauchent de proche en proche
            var j = i, bas: CGFloat = 0
            var fins: [CGFloat] = []
            while j < l.count, j == i || l[j].y < bas - 0.5 {
                let c = fins.firstIndex { $0 <= l[j].y + 0.5 } ?? fins.count
                let f = l[j].y + max(20, l[j].h)
                if c == fins.count { fins.append(f) } else { fins[c] = f }
                l[j].col = c
                bas = max(bas, f)
                j += 1
            }
            for k in i..<j { l[k].sur = fins.count }
            i = j
        }
        return l
    }

    private func bloc(_ o: J) -> some View {
        let c = Teinte.argb(o.couleur.i)
        return VStack(alignment: .leading, spacing: 0) {
            Text(o.titre.t).font(.caption.weight(.semibold)).lineLimit(2)
            Text(o.quand.t).font(.caption2).foregroundStyle(.secondary).lineLimit(1)
            if !o.lieu.t.isEmpty { Text(o.lieu.t).font(.caption2).foregroundStyle(.secondary).lineLimit(1) }
        }
        .padding(.leading, 7).padding(.vertical, 2).frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading).clipped()
        .background { RoundedRectangle(cornerRadius: 5).fill(Teinte.carte); RoundedRectangle(cornerRadius: 5).fill(c.opacity(0.22)) }.overlay(alignment: .leading) { Capsule().fill(c).frame(width: 3) }
        .contentShape(Rectangle()).onTapGesture { ouvre(o) }.help("\(o.titre.t) · \(o.quand.t)").accessibilityElement(children: .combine).accessibilityAddTraits(.isButton)
    }
}

private struct Annee: View {
    let annee: Date
    let jours: [String: [J]]
    let ouvre: (Date) -> Void
    var body: some View {
        let a = Jour.debut(annee, .year)
        ScrollView {
            LazyVGrid(columns: [GridItem(.adaptive(minimum: 200), spacing: 14)], spacing: 14) {
                ForEach(0..<12, id: \.self) { i in
                    let m = Jour.plus(a, i, .month)
                    let d0 = Jour.debut(m, .weekOfYear)
                    Button { ouvre(m) } label: {
                        VStack(alignment: .leading, spacing: 5) {
                            Text(Jour.ecrit(m, "MMMM").maj).font(.headline)
                            ForEach(0..<6, id: \.self) { s in HStack(spacing: 0) { ForEach(0..<7, id: \.self) { j in jour(Jour.plus(d0, s * 7 + j), m) } } }
                        }.padding(12).background(Teinte.carte, in: .rect(cornerRadius: 12)).contentShape(Rectangle())
                    }.buttonStyle(.plain)
                }
            }
        }
    }
    private func jour(_ d: Date, _ m: Date) -> some View {
        let ici = Jour.cal.isDate(d, equalTo: m, toGranularity: .month)
        let n = ici ? (jours[Jour.texte(d)] ?? []).filter { !$0.ferie.b }.count : 0
        let auj = ici && d == Jour.aujourdhui
        return Text(ici ? "\(Jour.cal.component(.day, from: d))" : " ").font(.caption2.weight(auj ? .bold : .regular)).monospacedDigit().foregroundStyle(auj ? .white : .primary)
            .frame(maxWidth: .infinity).frame(height: 19).background { if auj { Circle().fill(Teinte.mal) } else if n > 0 { RoundedRectangle(cornerRadius: 5).fill(Color.accentColor.opacity(min(0.5, 0.12 + 0.1 * Double(n)))).padding(1) } }
    }
}

private struct MotDePasse: View {
    let ouvert: () -> Void
    @State private var mdp = ""
    @State private var retenir = true
    var body: some View {
        VStack(spacing: 14) {
            Image(systemName: "lock.fill").font(.system(size: 34)).foregroundStyle(.secondary)
            Text("Mot de passe de Calendrimoi").font(.title2.bold())
            Text("Celui que vous avez choisi dans Calendrimoi pour ses sauvegardes.").foregroundStyle(.secondary)
            SecureField("Mot de passe", text: $mdp).textFieldStyle(.roundedBorder).frame(width: 280).onSubmit(essaie)
            Toggle("Retenir dans le trousseau de ce Mac", isOn: $retenir)
            Button("Ouvrir", action: essaie).buttonStyle(.borderedProminent).disabled(mdp.isEmpty)
        }.frame(maxWidth: .infinity, maxHeight: .infinity)
    }
    private func essaie() { Task { if await Modele.ici.fait("cal.motdepasse", ["mdp": mdp, "retenir": retenir]) != nil { ouvert() } } }
}

/// Temps de trajet, demandé une fois l'adresse stable.
struct Trajet: View {
    let de, a, mode: String
    let debut: String?
    @State private var r: J?
    @State private var erreur: String?
    var body: some View {
        HStack(spacing: 6) {
            Image(systemName: ["bike": "bicycle", "foot": "figure.walk"][mode] ?? "car.fill")
            if let r { Text([r.texte.t, r.depart.s].compactMap { $0 }.joined(separator: " · ")); if let u = URL(string: r.lien.t) { Link("Y aller", destination: u) } }
            else { Text(erreur ?? "Calcul du trajet…") }
        }
        .font(.callout).foregroundStyle(.secondary)
        .task(id: "\(de)|\(a)|\(mode)|\(debut ?? "")") {
            r = nil; erreur = nil
            try? await Task.sleep(for: .milliseconds(900))
            guard !Task.isCancelled else { return }
            var x: [String: Any] = ["de": de, "a": a, "mode": mode]
            if let debut { x["debut"] = debut }
            do { let v = try await Moteur.appel("cal.trajet", x); if !Task.isCancelled { r = v } } catch { erreur = error.localizedDescription }
        }
    }
}

private struct Detail: View {
    let o: J
    let modifie: (J) -> Void
    let fait: (String) -> Void
    @Environment(\.dismiss) private var ferme
    @State private var demande: String?

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(spacing: 8) { Circle().fill(Teinte.argb(o.couleur.i)).frame(width: 12, height: 12); Text(o.titre.t).font(.title2.bold()).textSelection(.enabled) }
            if let c = o.calendrier.s { Text(c).font(.caption).foregroundStyle(.secondary) }
            Text("\(o.jourLong.t.maj) · \(o.quand.t)")
            Text(o.relatif.t.maj).foregroundStyle(.tint)
            if let r = o.repetition.s { Label(r, systemImage: "repeat") }
            if !o.rappels.textes.isEmpty { Label(o.rappels.textes.joined(separator: ", "), systemImage: "bell") }
            if !o.lieu.t.isEmpty { Divider(); Label(o.lieu.t, systemImage: "mappin").textSelection(.enabled); Trajet(de: o.depart.t, a: o.lieu.t, mode: o.mode.t, debut: o.journee.b ? nil : o.debut.s) }
            if !o.notes.t.isEmpty { Divider(); ScrollView { Text(o.notes.t).textSelection(.enabled).frame(maxWidth: .infinity, alignment: .leading) }.frame(maxHeight: 140) }
            if o.attente.b { Label("En attente du téléphone", systemImage: "arrow.up.circle").font(.caption).foregroundStyle(Teinte.attention) }
            if !o.modifiable.b { Text("Calendrier en lecture seule.").font(.caption).foregroundStyle(.secondary) }
            Divider()
            HStack {
                if o.modifiable.b {
                    if o.serie.b { Menu("Modifier") { Button("Seulement cette date") { edite("cal.modifie", true) }; Button("Toute la série") { edite("cal.modifie", false) } }.fixedSize() }
                    else { Button("Modifier") { edite("cal.modifie", false) } }
                }
                Button(o.modifiable.b ? "Dupliquer" : "Copier chez moi") { edite("cal.copie", false) }
                if o.modifiable.b { Button("Supprimer…", role: .destructive) { demande = "" } }
                Spacer()
                Button("Fermer") { ferme() }.keyboardShortcut(.cancelAction)
            }
        }
        .padding(20).frame(width: 470)
        .confirmationDialog(o.serie.b ? "Ce rendez-vous se répète. Supprimer :" : "Supprimer « \(o.titre.t) » ?", isPresented: Binding(get: { demande != nil }, set: { if !$0 { demande = nil } })) {
            if o.serie.b { Button("Seulement cette date") { supprime("date", "Date retirée de la série.") }; Button("Cette date et les suivantes") { supprime("suite", "Série arrêtée avant cette date.") } }
            Button(o.serie.b ? "Toute la série" : "Supprimer", role: .destructive) { supprime("tout", "Supprimé : le téléphone le retirera à son prochain passage.") }
        }
    }
    private func edite(_ methode: String, _ date: Bool) {
        var a: [String: Any] = ["uid": o.uid.t, "debut": o.debut.t]
        if date { a["date"] = o.jour.t }
        Task { if let e = await Modele.ici.fait(methode, a) { modifie(e) } }
    }
    private func supprime(_ portee: String, _ t: String) { Task { if await Modele.ici.fait("cal.supprime", ["uid": o.uid.t, "portee": portee, "date": o.jour.t]) != nil { fait(t) } } }
}

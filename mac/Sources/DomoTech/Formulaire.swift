import SwiftUI

/// Formulaire d'un rendez-vous : les champs sont ceux du moteur (`calform::Editor`), renvoyés tels quels.
struct Formulaire: View {
    struct Ouvert: Identifiable { let id = UUID(); let e: [String: Any] }
    let ouvert: Ouvert
    let etat: J
    let ferme: (Date?, String?) -> Void

    @State private var e: [String: Any] = [:]
    @State private var idees: [String] = []
    @State private var champ = "location"
    @State private var erreur: String?
    @State private var abandon = false
    @State private var regle: String?

    private static let repetitions = [("none", "Jamais"), ("daily", "Tous les jours"), ("weekdays", "En semaine"), ("weekly", "Toutes les semaines"), ("biweekly", "Toutes les 2 semaines"), ("monthly", "Tous les mois"), ("yearly", "Tous les ans")]
    private static let semaine = [("Mon", "L"), ("Tue", "M"), ("Wed", "M"), ("Thu", "J"), ("Fri", "V"), ("Sat", "S"), ("Sun", "D")]

    private var j: J { J(e) }
    private var journee: Bool { j.allDay.b }
    private func texte(_ k: String) -> Binding<String> { Binding(get: { J(e)[k].t }, set: { e[k] = $0 }) }
    private func oui(_ k: String) -> Binding<Bool> { Binding(get: { J(e)[k].b }, set: { e[k] = $0 }) }

    /// Jour et heure gardés à part par le moteur ; ici un seul choix de date.
    private func moment(_ jour: String, _ heure: String) -> Binding<Date> {
        Binding(get: { Jour.lit("\(J(e)[jour].t)T\(J(e)[heure].t)") ?? Jour.lit(J(e)[jour].t) ?? .now }, set: { d in
            if jour == "date" {
                // La durée reste la même quand le début bouge
                let avant = moment("date", "start").wrappedValue, fin = moment("lastDay", "end").wrappedValue
                let f = fin.addingTimeInterval(d.timeIntervalSince(avant))
                e["lastDay"] = Jour.texte(f); e["end"] = Jour.ecrit(f, "HH:mm")
            }
            e[jour] = Jour.texte(d)
            e[heure] = Jour.ecrit(d, "HH:mm")
        })
    }

    var body: some View {
        VStack(spacing: 0) {
            Form {
                Section {
                    TextField("Titre", text: texte("title"), prompt: Text("Dentiste"))
                    Picker("Calendrier", selection: Binding(get: { j.calendar.i }, set: { e["calendar"] = $0 })) { ForEach(etat.calendriers.l.filter(\.modifiable.b), id: \.id.i) { Text($0.nom.t).tag($0.id.i) } }
                }
                Section {
                    Toggle("Toute la journée", isOn: oui("allDay"))
                    DatePicker("Début", selection: moment("date", "start"), displayedComponents: journee ? .date : [.date, .hourAndMinute])
                    DatePicker("Fin", selection: moment("lastDay", "end"), in: moment("date", "start").wrappedValue..., displayedComponents: journee ? .date : [.date, .hourAndMinute])
                    if j.occurrence.nul { repetition }
                }
                Section {
                    adresse("Lieu", "location", "Adresse ou ville")
                    if !j.location.t.isEmpty {
                        adresse("Départ", "departure", etat.maison.t.isEmpty ? "Adresse de départ" : etat.maison.t)
                        Picker("Je me déplace", selection: texte("travelMode")) { Text("Comme d'habitude").tag(""); Text("En voiture").tag("car"); Text("À vélo").tag("bike"); Text("À pied").tag("foot") }
                        Trajet(de: j.departure.t, a: j.location.t, mode: j.travelMode.t, debut: journee ? nil : "\(j.date.t)T\(j.start.t)")
                    }
                }
                Section("Rappels") {
                    let mis = j.reminders.l.map(\.i)
                    let choix = (journee ? etat.choixRappelsJournee : etat.choixRappels).l
                    ForEach(mis, id: \.self) { m in HStack { Text(choix.first { $0.minutes.i == m }?.nom.t ?? "\(m) min avant"); Spacer(); Button { e["reminders"] = mis.filter { $0 != m } } label: { Image(systemName: "minus.circle") }.buttonStyle(.plain).accessibilityLabel("Retirer") } }
                    Menu("Ajouter un rappel") { ForEach(choix.filter { !mis.contains($0.minutes.i) }, id: \.minutes.i) { c in Button(c.nom.t) { e["reminders"] = (mis + [c.minutes.i]).sorted() } } }
                }
                Section {
                    LabeledContent("Couleur") {
                        HStack(spacing: 6) {
                            pastille(nil, "Celle du calendrier")
                            ForEach(etat.couleurs.l, id: \.nom.t) { pastille($0.couleur.i, $0.nom.t) }
                        }
                    }
                    TextField("Notes", text: texte("notes"), axis: .vertical).lineLimit(3...8)
                }
            }.formStyle(.grouped)
            Divider()
            HStack {
                if let erreur { Label(erreur, systemImage: "exclamationmark.triangle.fill").foregroundStyle(Teinte.mal).lineLimit(2) }
                Spacer()
                Button("Annuler") { if change { abandon = true } else { ferme(nil, nil) } }.keyboardShortcut(.cancelAction)
                Button("Enregistrer") { Task { do { let r = try await Moteur.appel("cal.enregistre", ["editeur": e]); ferme(r.jour.dt, r.texte.t + " Il partira au téléphone à son prochain passage.") } catch { erreur = error.localizedDescription } } }.buttonStyle(.borderedProminent).keyboardShortcut(.defaultAction).disabled(j.title.t.trimmingCharacters(in: .whitespaces).isEmpty)
            }.padding(14)
        }
        .frame(width: 540, height: 620)
        .onAppear { e = ouvert.e }
        .confirmationDialog("Abandonner les changements ?", isPresented: $abandon) { Button("Abandonner", role: .destructive) { ferme(nil, nil) } }
        .task(id: "\(j.repeat.t) \(j.weekdays.textes) \(j.byWeekday.b) \(j.until.t) \(j.date.t)") { regle = j.repeat.t == "none" || e.isEmpty ? nil : (try? await Moteur.appel("cal.repetition", ["editeur": e]))?.s }
        .task(id: "\(champ) \(j[champ].t)") {
            // Villes et lieux connus tout de suite, puis les adresses une fois la saisie posée
            let t = j[champ].t
            guard t.count > 1, t != J(ouvert.e)[champ].t else { idees = []; return }
            let l = (try? await Moteur.appel("cal.lieux", ["texte": t]).textes) ?? []
            if Task.isCancelled { return }
            idees = l
            try? await Task.sleep(for: .milliseconds(450))
            guard !Task.isCancelled, let a = try? await Moteur.appel("cal.adresses", ["texte": t, "pres": champ == "location" ? j.departure.t : ""]).textes, !Task.isCancelled else { return }
            idees = Array((l.prefix(3) + a.filter { !l.contains($0) }).prefix(7)).filter { $0 != t }
        }
    }

    private var change: Bool { !NSDictionary(dictionary: e).isEqual(to: ouvert.e) }

    @ViewBuilder private func adresse(_ nom: String, _ k: String, _ exemple: String) -> some View {
        TextField(nom, text: Binding(get: { J(e)[k].t }, set: { if $0 != J(e)[k].t { champ = k; e[k] = $0 } }), prompt: Text(exemple))
        if champ == k, !idees.isEmpty { VStack(alignment: .leading, spacing: 4) { ForEach(idees, id: \.self) { i in Button { e[k] = i; idees = [] } label: { Label(i, systemImage: "mappin").lineLimit(1) }.buttonStyle(.plain).foregroundStyle(.tint) } } }
    }

    @ViewBuilder private var repetition: some View {
        let r = j.repeat.t
        Picker("Répéter", selection: texte("repeat")) { ForEach(Self.repetitions, id: \.0) { Text($0.1).tag($0.0) }; if r == "custom" || J(ouvert.e).repeat.t == "custom" { Text("Personnalisée").tag("custom") } }
        if r == "weekly" || r == "biweekly" {
            LabeledContent("Les") { HStack(spacing: 4) { ForEach(Self.semaine, id: \.0) { c, n in
                let mis = j.weekdays.textes
                Toggle(n, isOn: Binding(get: { mis.contains(c) }, set: { v in let l = v ? mis + [c] : mis.filter { $0 != c }; if !l.isEmpty { e["weekdays"] = l } })).toggleStyle(.button)
            } } }
        }
        if r == "monthly" { Toggle("Le même jour de la semaine (le 2e mardi…)", isOn: oui("byWeekday")) }
        if r != "none", r != "custom" {
            Toggle("S'arrête un jour", isOn: Binding(get: { !j.until.nul }, set: { e["until"] = $0 ? Jour.texte(Jour.plus(Jour.lit(j.date.t) ?? .now, 3, .month)) : NSNull() }))
            if let u = j.until.dt { DatePicker("Dernier jour", selection: Binding(get: { u }, set: { e["until"] = Jour.texte($0) }), displayedComponents: .date) }
        }
        if let regle { Text(regle).font(.caption).foregroundStyle(.secondary) }
    }

    private func pastille(_ c: Int?, _ nom: String) -> some View {
        let mis = c == nil ? j.color.nul : !j.color.nul && UInt32(truncatingIfNeeded: j.color.i) == UInt32(truncatingIfNeeded: c!)
        return Button { e["color"] = c ?? NSNull() as Any } label: {
            Circle().fill(c.map(Teinte.argb) ?? Teinte.argb(etat.calendriers.l.first { $0.id.i == j.calendar.i }?.couleur.i ?? 0x888888)).frame(width: 18, height: 18).overlay { if mis { Image(systemName: "checkmark").font(.system(size: 9, weight: .bold)).foregroundStyle(.white) } else if c == nil { Circle().strokeBorder(.secondary, style: StrokeStyle(lineWidth: 1.5, dash: [3])) } }
        }.buttonStyle(.plain).help(nom).accessibilityLabel(nom)
    }
}

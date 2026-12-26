import CoreImage.CIFilterBuiltins
import SwiftUI

struct Relier: View {
    @Bindable var m = Modele.ici
    @State private var qr = false
    @State private var delie = false
    @State private var historique: J?

    var body: some View {
        Defile {
            TitreGroupe("iPhone : santé et sport")
            iphone
            if !m.etat.sources.monivie.nul || !m.etat.sources.monisport.nul { ancien }
            TitreGroupe("Repas, musique et calendrier")
            Carte {
                Text("NutriFood, MéloDyx et Calendrimoi envoient leurs sauvegardes au Mac dès qu'ils sont sur le même Wi-Fi. Dans l'app DomoTech du téléphone (ou les réglages de MéloDyx sur iPhone), choisissez « Jumeler » et scannez le QR code.").foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                HStack {
                    Button("Afficher le QR code") { qr = true }.buttonStyle(.borderedProminent)
                    Button("Ajouter un fichier de sauvegarde…") { Fenetre.choisitFichiers() }
                }
                Divider()
                ForEach([("nutrifood", "NutriFood"), ("melodyx", "MéloDyx"), ("calendrimoi", "Calendrimoi")], id: \.0) { id, nom in
                    let s = m.etat.sources[id]
                    HStack {
                        Image(systemName: s.nul ? "circle.dashed" : "checkmark.circle.fill").foregroundStyle(s.nul ? Color.secondary : Teinte.bien)
                        Text(nom); Spacer()
                        Text(s.date.dt.map { "reçu \(Jour.court($0)) à \(Jour.ecrit($0, "HH:mm"))" } ?? "rien reçu").foregroundStyle(.secondary)
                    }
                }
                if let d = m.etat.telephoneVu.dt { Text("Dernier contact avec le téléphone : \(Jour.court(d)) à \(Jour.ecrit(d, "HH:mm")).").font(.caption).foregroundStyle(.secondary) }
            }
        }
        .navigationTitle("Relier")
        .sheet(isPresented: $qr) { CodeQR() }
        .confirmationDialog("Délier l'iPhone ?", isPresented: $delie) { Button("Délier", role: .destructive) { Task { await m.fait("iphone.delie") } } } message: { Text("Il ne pourra plus rien envoyer tant que vous ne l'aurez pas relié. Les données déjà reçues restent sur ce Mac.") }
        .onDisappear { if m.etat.jumelage.ouvert.b { Task { await m.fait("iphone.ferme") } } }
    }

    private var iphone: some View {
        Carte {
            let j = m.etat.jumelage
            if let code = j.code.s {
                Text("« \(j.nom.t) » demande à être relié").font(.headline)
                Text("Le même code est-il affiché sur l'iPhone ?")
                Text(code.prefix(3) + " " + code.suffix(3)).font(.system(size: 44, weight: .semibold, design: .rounded)).monospacedDigit().textSelection(.disabled).accessibilityLabel("Code \(code)")
                HStack {
                    Button("Oui, c'est le même code") { Task { await m.fait("iphone.repond", ["oui": true], dit: "iPhone relié. Touchez « Envoyer » dans Moni-vie.") } }.buttonStyle(.borderedProminent)
                    Button("Non, refuser") { Task { await m.fait("iphone.repond", ["oui": false]) } }
                }
            } else if j.ouvert.b {
                HStack(spacing: 10) { ProgressView().controlSize(.small); Text("En attente de l'iPhone…").font(.headline) }
                Text("1. Sur l'iPhone, ouvrez Moni-vie, sur le même Wi-Fi que ce Mac.\n2. Touchez « DomoTech », puis « Relier ».\n3. Vérifiez ici que les deux codes sont les mêmes.").fixedSize(horizontal: false, vertical: true)
                Text("S'il ne trouve pas le Mac, entrez cette adresse : \(m.etat.ip.t)").font(.callout).foregroundStyle(.secondary).textSelection(.enabled)
                Button("Annuler") { Task { await m.fait("iphone.ferme") } }
            } else if let nom = m.etat.sante.iphone.s {
                HStack {
                    Image(systemName: "checkmark.circle.fill").foregroundStyle(Teinte.bien).font(.title2)
                    VStack(alignment: .leading) {
                        Text("\(nom) est relié").font(.headline)
                        Text(m.etat.sante.recoit.b ? "Réception en cours…" : m.etat.sante.recu.dt.map { "Dernier envoi \(Jour.court($0)) à \(Jour.ecrit($0, "HH:mm")) · \(m.etat.sante.resume.t)" } ?? "Aucun envoi pour l'instant : touchez « Envoyer » dans Moni-vie.").foregroundStyle(.secondary)
                    }
                    Spacer()
                    if m.etat.sante.recoit.b { ProgressView().controlSize(.small) }
                    Button("Délier…") { delie = true }
                }
            } else {
                Text("L'app Moni-vie de l'iPhone lit l'app Santé (Apple Watch comprise) et l'envoie à ce Mac, chiffrée, sans passer par Internet.").foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                Button("Relier l'iPhone") { Task { await m.fait("iphone.ouvre") } }.buttonStyle(.borderedProminent)
            }
            if !m.etat.sante.iphone.nul, m.etat.jumelage.code.nul, !m.etat.jumelage.ouvert.b {
                Divider()
                Fraicheur()
                Label(m.etat.iphone.agenda.dt.map { "Calendrier de l'iPhone à jour \(Jour.court($0)) à \(Jour.ecrit($0, "HH:mm")) (\(m.etat.iphone.rendezVous.i) rendez-vous)." } ?? "Vos rendez-vous d'ici iront dans le calendrier « DomoTech » de l'iPhone à son prochain passage.", systemImage: "calendar").font(.callout).foregroundStyle(.secondary)
            }
            if let e = m.etat.sante.erreur.s { Label(e, systemImage: "exclamationmark.triangle.fill").foregroundStyle(Teinte.attention).font(.callout) }
        }
    }

    private var ancien: some View {
        Carte(titre: "Historique d'Android") {
            Text("Vos sauvegardes Moni-vie et Moni-sport peuvent compléter ce que l'iPhone envoie : rien n'est compté deux fois.").foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            ForEach([("monivie", "Moni-vie"), ("monisport", "Moni-sport")], id: \.0) { id, nom in
                if !m.etat.sources[id].nul { LigneHistorique(id: id, nom: nom, repris: m.etat.sante.repris[id].s != nil) }
            }
        }
    }
}

private struct LigneHistorique: View {
    let id, nom: String
    let repris: Bool
    @State private var mdp = ""
    @State private var occupe = false
    var body: some View {
        HStack {
            Image(systemName: repris ? "checkmark.circle.fill" : "clock.arrow.circlepath").foregroundStyle(repris ? Teinte.bien : .secondary)
            Text(repris ? "\(nom) repris" : nom)
            Spacer()
            if occupe { ProgressView().controlSize(.small) }
            if !repris {
                SecureField("Mot de passe de la sauvegarde", text: $mdp).frame(width: 220).onSubmit(lance)
                Button("Reprendre", action: lance).disabled(mdp.isEmpty || occupe)
            }
        }
    }
    private func lance() {
        occupe = true
        Task {
            if let r = await Modele.ici.fait("sante.historique", ["source": id, "mdp": mdp]) { Modele.ici.message = r.textes.joined(separator: "\n"); mdp = "" }
            occupe = false
        }
    }
}

struct CodeQR: View {
    @Environment(\.dismiss) private var ferme
    @State private var image: NSImage?
    @State private var sur = false
    var body: some View {
        VStack(spacing: 14) {
            Text("Scannez avec le téléphone").font(.title3.bold())
            if let image { Image(nsImage: image).interpolation(.none).resizable().frame(width: 280, height: 280).padding(12).background(.white, in: .rect(cornerRadius: 12)).accessibilityLabel("QR code de jumelage") } else { ProgressView().frame(width: 304, height: 304) }
            Text("Ce code donne le droit d'envoyer des fichiers à ce Mac : ne le partagez pas en photo.").font(.caption).foregroundStyle(.secondary).multilineTextAlignment(.center).frame(width: 300)
            HStack { Button("Nouveau code…") { sur = true }; Spacer(); Button("Fermer") { ferme() }.keyboardShortcut(.defaultAction) }
        }
        .padding(22).frame(width: 360)
        .task { await lit() }
        .confirmationDialog("Créer un nouveau code ?", isPresented: $sur) { Button("Créer", role: .destructive) { Task { await Modele.ici.fait("android.nouveau"); await lit() } } } message: { Text("Les téléphones déjà reliés devront scanner le nouveau code.") }
    }
    private func lit() async {
        guard let t = try? await Moteur.appel("android.qr").s else { return }
        let f = CIFilter.qrCodeGenerator()
        f.message = Data(t.utf8)
        f.correctionLevel = "M"
        if let c = f.outputImage, let g = CIContext().createCGImage(c, from: c.extent) { image = NSImage(cgImage: g, size: c.extent.size) }
    }
}

struct Journal: View {
    @Bindable var m = Modele.ici
    var body: some View {
        List(Array(m.etat.journal.l.enumerated()), id: \.offset) { _, x in
            HStack(alignment: .firstTextBaseline, spacing: 14) {
                Text(x.date.dt.map { Jour.ecrit($0, "d MMM HH:mm") } ?? "").foregroundStyle(.secondary).monospacedDigit().frame(width: 100, alignment: .leading)
                Text(x.texte.t).textSelection(.enabled)
            }.padding(.vertical, 2)
        }
        .overlay { if m.etat.journal.l.isEmpty { Text("Rien pour l'instant").foregroundStyle(.secondary) } }
    }
}

private func lien(_ v: Bool, _ methode: String) -> Binding<Bool> { Binding(get: { v }, set: { x in Task { if let e = await Modele.ici.fait(methode, ["oui": x]) { Modele.ici.etat = e } } }) }

/// Les messages s'affichent dans la grande fenêtre : ici, la réponse est écrite à côté du bouton.
struct ReglagesGeneral: View {
    @Bindable var m = Modele.ici
    @State private var reponse: String?
    var body: some View {
        Form {
            Section("Au quotidien") {
                Toggle("Lancer DomoTech à l'ouverture de la session", isOn: lien(m.etat.demarrage.b, "reglage.demarrage"))
                Toggle(isOn: lien(m.etat.reveil.b, "reglage.reveil")) { Text("Réveiller le Mac chaque nuit pour recevoir"); Text("macOS demande votre mot de passe.").font(.caption) }
                LabeledContent("Dossier des sauvegardes") { VStack(alignment: .trailing) { Text(m.etat.dossier.t).textSelection(.enabled).multilineTextAlignment(.trailing); HStack { Button("Ouvrir") { NSWorkspace.shared.open(URL(fileURLWithPath: m.etat.dossier.t)) }; Button("Déplacer…", action: deplace) } } }
            }
            Section("Mises à jour") {
                Toggle("Chercher les mises à jour chaque jour", isOn: lien(m.etat.majAuto.b, "reglage.maj"))
                LabeledContent {
                    Button("Chercher maintenant") {
                        reponse = "Recherche…"
                        Task {
                            do { let r = try await Moteur.appel("maj.cherche"); reponse = r.nul ? "DomoTech est à jour." : "La version \(r.version.t) est disponible : voir la page Résumé." } catch { reponse = error.localizedDescription }
                        }
                    }
                } label: { Text("Version \(m.etat.version.t)"); if let reponse { Text(reponse) } }
            }
        }
        .formStyle(.grouped)
    }
    private func deplace() {
        let o = NSOpenPanel()
        o.canChooseDirectories = true; o.canChooseFiles = false; o.canCreateDirectories = true
        o.message = "Où ranger le dossier des sauvegardes ? Tout son contenu y sera déplacé."
        if o.runModal() == .OK, let u = o.url { Task { if let r = await m.fait("dossier.deplace", ["chemin": u.path]) { m.message = "Le dossier est maintenant dans \(r.t)" } } }
    }
}

struct ReglagesCalendrier: View {
    @Bindable var m = Modele.ici
    @State private var cal = J()
    @State private var maison = ""
    var body: some View {
        Group {
            if cal.etat.t == "pret" {
                Form {
                Section {
                    Toggle("Afficher les rappels sur ce Mac", isOn: calLien(cal.rappels.b, "rappels"))
                    Toggle("Prévenir quand il faut partir", isOn: calLien(cal.depart.b, "depart"))
                    Toggle("Prévenir aussi un peu avant le départ", isOn: calLien(cal.avance.b, "avance"))
                    TextField("Adresse de départ habituelle", text: $maison, prompt: Text("Celle de Calendrimoi")).onSubmit { regle("maison", maison) }
                    Picker("Je me déplace", selection: Binding(get: { cal.mode.t }, set: { regle("mode", $0) })) { Text("En voiture").tag("car"); Text("À vélo").tag("bike"); Text("À pied").tag("foot") }
                }
                }.formStyle(.grouped)
            } else { Vide(symbole: "calendar", titre: "Aucun calendrier ouvert", texte: "Ces réglages apparaissent quand la page Calendrier affiche vos rendez-vous.") { EmptyView() } }
        }
        .task { cal = (try? await Moteur.appel("cal.etat")) ?? J(); maison = cal.maison.t }
    }
    private func calLien(_ v: Bool, _ cle: String) -> Binding<Bool> { Binding(get: { v }, set: { regle(cle, $0) }) }
    private func regle(_ cle: String, _ v: Any) { Task { if let r = await m.fait("cal.reglages", [cle: v]) { cal = r } } }
}

struct ReglagesPrives: View {
    @Bindable var m = Modele.ici
    @State private var efface = false
    var body: some View {
        Form {
            Section {
                Text("Les données de santé sont gardées chiffrées sur ce Mac, avec une clé rangée dans le trousseau. Le tracé d'une séance ouvre une carte Apple : la zone affichée est demandée à Apple. Les trajets du calendrier et la recherche d'adresses interrogent OpenStreetMap.").font(.callout).foregroundStyle(.secondary)
                Button("Effacer la santé de ce Mac…", role: .destructive) { efface = true }
            }
        }
        .formStyle(.grouped)
        .confirmationDialog("Effacer toutes les données de santé et de sport de ce Mac ?", isPresented: $efface) { Button("Effacer", role: .destructive) { Task { await m.fait("sante.efface", dit: "Santé effacée de ce Mac."); m.vSante += 1 } } } message: { Text("L'iPhone et l'app Santé ne sont pas touchés : le prochain envoi remplira de nouveau cette page.") }
    }
}

import CoreBluetooth
import Foundation
import Observation

/// Réveille Moni-vie sur l'iPhone par Bluetooth : iOS ne laisse pas une appli fermée écouter le Wi-Fi, mais il la rouvre
/// en arrière-plan quand un appareil Bluetooth connu lui fait signe. Le signal ne contient rien (« santé » ou
/// « calendrier ») : l'iPhone envoie ensuite par le Wi-Fi, chiffré, comme d'habitude.
@MainActor @Observable
final class Reveil: NSObject {
    static let ici = Reveil()

    enum Quoi: UInt8 { case sante = 1, agenda = 2 }

    /// L'iPhone est à portée et écoute.
    private(set) var aPortee = false
    /// Le Bluetooth est coupé, ou refusé à DomoTech.
    private(set) var probleme: String?
    /// Demande de la personne, pas encore satisfaite.
    private(set) var demande: Date?

    @ObservationIgnored private var emetteur: CBPeripheralManager?
    @ObservationIgnored private var signal: CBMutableCharacteristic?
    @ObservationIgnored private var ids: (service: CBUUID, signal: CBUUID)?
    @ObservationIgnored private var abonnes = Set<UUID>()
    @ObservationIgnored private var aDire: Quoi?
    @ObservationIgnored private var relances: Task<Void, Never>?
    @ObservationIgnored private var horloge: Task<Void, Never>?

    /// Où part un rendez-vous enregistré ici.
    static var depart: String {
        let i = !Modele.ici.etat.sante.iphone.nul
        if i && ici.aPortee { return "Il part vers l'iPhone, et vers Android à son prochain passage." }
        return i ? "Il partira vers l'iPhone et Android à leur prochain passage." : "Il partira au téléphone à son prochain passage."
    }

    /// Fenêtre ouverte : des données de plus de 30 minutes sont redemandées sans rien dire.
    func ouvert() { if let r = Modele.ici.etat.sante.recu.dt, Date().timeIntervalSince(r) > 1800 { dit(.sante) } }

    /// À chaque changement d'état : commence quand un iPhone est relié (macOS ne demande l'accès au Bluetooth qu'à ce moment-là).
    func suit(_ etat: J) async {
        #if DEBUG
        if Essai.lit("BLUETOOTH") == nil { return }
        #endif
        guard !etat.sante.iphone.nul else { if emetteur != nil { arrete() }; return }
        if let d = demande, let r = etat.sante.recu.dt, r > d { demande = nil; relances?.cancel() }
        guard let r = try? await Moteur.appel("iphone.reveil"), let s = r.service.s, let c = r.signal.s else { return }
        let n = (service: CBUUID(string: s), signal: CBUUID(string: c))
        if emetteur == nil { emetteur = CBPeripheralManager(delegate: self, queue: .main) }
        if ids?.service != n.service { ids = n; annonce() }
        if horloge == nil {
            // Toutes les heures, tant que DomoTech tourne : les données restent à jour sans rien demander
            horloge = Task { while !Task.isCancelled { try? await Task.sleep(for: .seconds(3600)); if !Task.isCancelled { dit(.sante) } } }
        }
    }

    /// La personne veut des données à jour. Relancé pendant 30 minutes si l'iPhone est verrouillé (Santé y est alors illisible).
    func demandeSante() {
        demande = Date()
        dit(.sante)
        relances?.cancel()
        relances = Task {
            for _ in 0..<15 {
                try? await Task.sleep(for: .seconds(120))
                if Task.isCancelled || demande == nil { return }
                dit(.sante)
            }
            demande = nil
        }
    }

    func dit(_ q: Quoi) {
        guard let e = emetteur, let s = signal, !abonnes.isEmpty else { return }
        // File d'attente pleine : redit dès que possible (peripheralManagerIsReady) ; la santé passe avant
        if !e.updateValue(Data([q.rawValue, UInt8.random(in: 0...255)]), for: s, onSubscribedCentrals: nil) { aDire = aDire == .sante ? .sante : q }
    }

    private func annonce() {
        guard let e = emetteur, let ids, e.state == .poweredOn else { return }
        e.stopAdvertising(); e.removeAllServices()
        abonnes = []; aPortee = false
        let c = CBMutableCharacteristic(type: ids.signal, properties: .notify, value: nil, permissions: .readable)
        let s = CBMutableService(type: ids.service, primary: true)
        s.characteristics = [c]
        signal = c
        e.add(s)
        // Sans nom : les autres appareils ne voient qu'un identifiant qui ne leur dit rien
        e.startAdvertising([CBAdvertisementDataServiceUUIDsKey: [ids.service]])
    }

    private func arrete() {
        emetteur?.stopAdvertising(); emetteur?.removeAllServices(); emetteur = nil
        ids = nil; signal = nil; abonnes = []; aPortee = false; demande = nil; probleme = nil
        relances?.cancel(); horloge?.cancel(); horloge = nil
    }
}

extension Reveil: CBPeripheralManagerDelegate {
    nonisolated func peripheralManagerDidUpdateState(_ p: CBPeripheralManager) {
        MainActor.assumeIsolated {
            switch p.state {
            case .poweredOn: probleme = nil; annonce()
            case .unauthorized: probleme = "DomoTech n'a pas accès au Bluetooth (Réglages Système › Confidentialité et sécurité › Bluetooth)."; aPortee = false
            case .poweredOff: probleme = "Le Bluetooth du Mac est coupé."; abonnes = []; aPortee = false
            default: aPortee = false
            }
        }
    }
    nonisolated func peripheralManager(_ p: CBPeripheralManager, central c: CBCentral, didSubscribeTo x: CBCharacteristic) {
        let id = c.identifier
        MainActor.assumeIsolated {
            abonnes.insert(id); aPortee = true
            // L'iPhone vient d'arriver à portée : ce qui a été demandé ou changé entre-temps
            let vieux = Modele.ici.etat.sante.recu.dt.map { Date().timeIntervalSince($0) > 1800 } ?? true
            dit(demande != nil || vieux ? .sante : .agenda)
        }
    }
    nonisolated func peripheralManager(_ p: CBPeripheralManager, central c: CBCentral, didUnsubscribeFrom x: CBCharacteristic) {
        let id = c.identifier
        MainActor.assumeIsolated { abonnes.remove(id); aPortee = !abonnes.isEmpty }
    }
    nonisolated func peripheralManagerIsReady(toUpdateSubscribers p: CBPeripheralManager) {
        MainActor.assumeIsolated { if let q = aDire { aDire = nil; dit(q) } }
    }
}

import SwiftUI

/// « Reçu à 14:05 » et le bouton qui demande des données fraîches à l'iPhone.
struct Fraicheur: View {
    @Bindable var m = Modele.ici
    @Bindable var r = Reveil.ici

    var body: some View {
        if !m.etat.sante.iphone.nul {
            HStack(spacing: 8) {
                if m.etat.sante.recoit.b || r.demande != nil { ProgressView().controlSize(.small) }
                Text(texte).font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            }
        }
    }

    private var texte: String {
        if m.etat.sante.recoit.b { return "Réception des données de l'iPhone…" }
        if let d = r.demande {
            if let v = m.etat.iphone.verrouille.dt, v > d { return "L'iPhone est verrouillé, et Santé avec lui. Déverrouillez-le : les données arriveront dans les deux minutes." }
            return "Demandé à l'iPhone…"
        }
        let recu = m.etat.sante.recu.dt.map { "Données de l'iPhone reçues \(Jour.court($0)) à \(Jour.ecrit($0, "HH:mm"))." } ?? "Rien reçu de l'iPhone pour l'instant."
        if let p = r.probleme { return recu + " " + p }
        return r.aPortee ? recu : recu + " L'iPhone n'est pas à portée : ouvrez Moni-vie dessus pour mettre à jour."
    }
}

/// Dans la barre d'outils : demande ses données à l'iPhone.
struct BoutonDemande: View {
    @Bindable var m = Modele.ici
    @Bindable var r = Reveil.ici
    var body: some View {
        Button { r.demandeSante() } label: { Label("Demander à l'iPhone", systemImage: "arrow.clockwise") }
            .disabled(m.etat.sante.recoit.b || !r.aPortee)
            .help(r.aPortee ? "Demander ses données à l'iPhone (⌘R)" : "L'iPhone n'est pas à portée de Bluetooth : ouvrez Moni-vie dessus, il enverra tout seul")
    }
}

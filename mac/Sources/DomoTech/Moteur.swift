import CMoteur
import Foundation
import Observation
import SwiftUI

/// Valeur JSON renvoyée par le moteur, lue par nom : `r.total.km.d`.
@dynamicMemberLookup
struct J: @unchecked Sendable {
    let brut: Any?
    init(_ v: Any? = nil) { self.brut = v is NSNull ? nil : v }

    subscript(dynamicMember k: String) -> J { self[k] }
    subscript(k: String) -> J { J((brut as? [String: Any])?[k]) }
    subscript(i: Int) -> J { let l = brut as? [Any]; return J(l.flatMap { $0.indices.contains(i) ? $0[i] : nil }) }

    var s: String? { brut as? String }
    var t: String { s ?? "" }
    var d: Double? { (brut as? NSNumber)?.doubleValue }
    var n: Double { d ?? 0 }
    var i: Int { (brut as? NSNumber)?.intValue ?? 0 }
    var b: Bool { (brut as? NSNumber)?.boolValue ?? false }
    var l: [J] { (brut as? [Any])?.map { J($0) } ?? [] }
    var textes: [String] { l.compactMap(\.s) }
    var objet: [String: Any] { brut as? [String: Any] ?? [:] }
    var nul: Bool { brut == nil }
    /// « 2026-12-26 », « 2026-12-26T09:30:00 » ou un nombre de millisecondes.
    var dt: Date? {
        if let s { return Jour.lit(s) }
        return d.map { Date(timeIntervalSince1970: $0 / 1000) }
    }
}

struct Erreur: LocalizedError {
    let texte: String
    init(_ t: String) { texte = t }
    var errorDescription: String? { texte }
}

enum Moteur {
    private static let file = DispatchQueue(label: "moteur", qos: .userInitiated, attributes: .concurrent)

    private static func lit(_ p: UnsafeMutablePointer<CChar>?) throws -> J {
        guard let p else { throw Erreur("le moteur n'a pas répondu") }
        defer { dt_libere(p) }
        let j = J(try JSONSerialization.jsonObject(with: Data(bytes: p, count: strlen(p)), options: .fragmentsAllowed))
        if let e = j.erreur.s { throw Erreur(e) }
        return j.r
    }

    static func demarre() async throws -> J {
        try await withCheckedThrowingContinuation { c in
            file.async { c.resume(with: Result { try lit(dt_demarre { t in
                guard let t else { return }
                let j = J(try? JSONSerialization.jsonObject(with: Data(bytes: t, count: strlen(t))))
                Task { @MainActor in Modele.ici.evenement(j) }
            }) }) }
        }
    }

    /// Hors du fil de la fenêtre : certaines réponses demandent de déchiffrer ou d'interroger le réseau.
    static func appel(_ m: String, _ a: [String: Any] = [:]) async throws -> J {
        var a = a
        a["m"] = m
        let d = try JSONSerialization.data(withJSONObject: a)
        let t = String(decoding: d, as: UTF8.self)
        return try await withCheckedThrowingContinuation { c in
            file.async { c.resume(with: Result { try lit(t.withCString { dt_appel($0) }) }) }
        }
    }
}

// ---------- Dates ----------

enum Jour {
    static let cal: Calendar = {
        var c = Calendar(identifier: .gregorian)
        c.locale = Locale(identifier: "fr_FR")
        c.firstWeekday = 2
        return c
    }()

    static func lit(_ s: String) -> Date? {
        let n = s.split(whereSeparator: { "-T:.".contains($0) }).compactMap { Int($0) }
        guard n.count >= 3 else { return nil }
        return cal.date(from: DateComponents(year: n[0], month: n[1], day: n[2], hour: n.count > 3 ? n[3] : 0, minute: n.count > 4 ? n[4] : 0))
    }
    static func texte(_ d: Date) -> String {
        let c = cal.dateComponents([.year, .month, .day], from: d)
        return String(format: "%04d-%02d-%02d", c.year!, c.month!, c.day!)
    }
    static func plus(_ d: Date, _ n: Int, _ u: Calendar.Component = .day) -> Date { cal.date(byAdding: u, value: n, to: d) ?? d }
    static func debut(_ d: Date, _ u: Calendar.Component) -> Date { cal.dateInterval(of: u, for: d)?.start ?? d }
    static var aujourdhui: Date {
        #if DEBUG
        if let e = Essai.lit("JOUR_ESSAI"), let d = lit(e) { return d }
        #endif
        return cal.startOfDay(for: Date())
    }
    /// `format` : gabarit « EEEE d MMMM », « HH:mm »…
    static func ecrit(_ d: Date, _ format: String) -> String {
        if let f = formats[format] { return f.string(from: d) }
        let f = DateFormatter()
        f.locale = Locale(identifier: "fr_FR")
        f.dateFormat = format
        formats[format] = f
        return f.string(from: d)
    }
    nonisolated(unsafe) private static var formats: [String: DateFormatter] = [:]
    /// « aujourd'hui », « hier », « lundi 3 », « 12 nov. 2025 ».
    static func court(_ d: Date) -> String {
        let n = cal.dateComponents([.day], from: cal.startOfDay(for: d), to: aujourdhui).day ?? 0
        switch n {
        case 0: return "aujourd'hui"
        case 1: return "hier"
        case 2...6: return ecrit(d, "EEEE d")
        default: return ecrit(d, cal.component(.year, from: d) == cal.component(.year, from: aujourdhui) ? "d MMM" : "d MMM yyyy")
        }
    }
}

extension String {
    /// Majuscule au début seulement.
    var maj: String { prefix(1).uppercased() + dropFirst() }
}

func nombre(_ v: Double, _ dec: Int = 0) -> String { v.formatted(.number.precision(.fractionLength(dec)).locale(Locale(identifier: "fr_FR"))) }
func duree(minutes m: Double) -> String { let t = Int(m.rounded()); return t < 60 ? "\(t) min" : "\(t / 60) h \(String(format: "%02d", t % 60))" }

// ---------- État de l'appli ----------

enum Page: String, CaseIterable, Hashable {
    case accueil, calendrier, analyses, sante, sport, repas, musique, relier, journal, reglages
    var nom: String { ["Résumé", "Calendrier", "Analyses", "Santé", "Sport", "Repas", "Musique", "Relier", "Journal", "Réglages"][Page.allCases.firstIndex(of: self)!] }
    var symbole: String { ["square.grid.2x2", "calendar", "chart.xyaxis.line", "heart", "figure.run", "fork.knife", "music.note", "iphone.gen3", "list.bullet", "gearshape"][Page.allCases.firstIndex(of: self)!] }
}

@MainActor @Observable
final class Modele {
    static let ici = Modele()

    var page: Page = .accueil
    var barre = NavigationSplitViewVisibility.all
    func basculeBarre() { barre = barre == .detailOnly ? .all : .detailOnly }
    var etat = J()
    var pret = false
    /// Message plein écran (moteur non démarré, ancienne appli ouverte).
    var bloque: String?
    var message: String?
    /// Change quand la santé, ou les sauvegardes, ont changé : les pages se relisent.
    var vSante = 0
    var vEtat = 0
    var avanceMaj: Double?
    /// Ouvert depuis une autre page.
    var mesureVoulue: String?
    var seanceVoulue: String?
    var jourVoulu: Date?

    private var lecture: Task<Void, Never>?

    func demarre() async {
        do {
            let r = try await Moteur.demarre()
            if r.deja.b {
                bloque = "DomoTech est déjà ouvert (l'autre version de l'appli, dans la barre des menus). Quittez-la, puis cliquez sur « Réessayer » : vos téléphones restent reliés."
                return
            }
            bloque = nil
            etat = (try? await Moteur.appel("etat")) ?? J()
            pret = true
            relit()
        } catch { bloque = error.localizedDescription }
    }

    func evenement(_ e: J) {
        switch e.e.t {
        case "montre": Fenetre.montre()
        case "rappel": Rappels.montre(e)
        case "maj": avanceMaj = e.total.n > 0 ? e.fait.n / e.total.n : nil
        case "jumelage":
            relit()
            if page == .relier { Fenetre.montre() }
        case "sante": vSante += 1; relit()
        default: relit()
        }
    }

    /// Regroupe les évènements rapprochés en une seule lecture.
    func relit() {
        guard pret, lecture == nil else { return }
        lecture = Task {
            try? await Task.sleep(for: .milliseconds(250))
            lecture = nil
            // Fenêtre fermée : rien à redessiner, sauf l'icône de la barre des menus
            if let e = try? await Moteur.appel("etat") {
                let avant = etat.sources.calendrimoi.date.d
                etat = e; vEtat += 1
                await Reveil.ici.suit(e)
                // Le téléphone Android a envoyé des rendez-vous : l'iPhone vient les chercher
                if avant != e.sources.calendrimoi.date.d { Reveil.ici.dit(.agenda) }
            }
        }
    }

    /// Une action de l'utilisateur : l'erreur s'affiche en bas de la fenêtre.
    @discardableResult
    func fait(_ m: String, _ a: [String: Any] = [:], dit: String? = nil) async -> J? {
        do {
            let r = try await Moteur.appel(m, a)
            if let dit { message = dit }
            if ["cal.enregistre", "cal.supprime"].contains(m) { Reveil.ici.dit(.agenda) }
            relit()
            return r
        } catch { message = error.localizedDescription; return nil }
    }

    func importe(_ l: [URL]) async {
        if let n = await fait("importe", ["fichiers": l.map(\.path)]) { message = n.i > 1 ? "\(n.i) sauvegardes ajoutées." : "Sauvegarde ajoutée." }
    }
}

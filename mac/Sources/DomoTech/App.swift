import AppKit
import SwiftUI

@main
struct DomoTechApp: App {
    @NSApplicationDelegateAdaptor(Delegue.self) var delegue
    var body: some Scene {
        // La fenêtre est gérée par `Fenetre` ; cette scène ne sert qu'à avoir le menu normal (copier, coller, quitter…)
        Settings { EmptyView() }
            .commands {
                CommandGroup(replacing: .appSettings) { Button("Réglages…") { FenetreReglages.montre() }.keyboardShortcut(",") }
                CommandGroup(replacing: .newItem) { Button("Ajouter une sauvegarde…") { Fenetre.choisitFichiers() }.keyboardShortcut("o") }
                CommandGroup(replacing: .help) { Button("Page du projet") { NSWorkspace.shared.open(URL(string: "https://github.com/TmzVQS/DomoTech-Swift")!) } }
                CommandGroup(after: .newItem) { Button("Demander à l'iPhone") { Reveil.ici.demandeSante() }.keyboardShortcut("r") }
                CommandGroup(after: .sidebar) { Button("Afficher ou masquer la barre latérale") { Modele.ici.basculeBarre() }.keyboardShortcut("s", modifiers: [.command, .control]) }
                CommandMenu("Aller") {
                    ForEach(Array(Page.allCases.enumerated()), id: \.element) { i, p in
                        if i < 9 { Button(p.nom) { Fenetre.montre(p) }.keyboardShortcut(KeyEquivalent(Character("\(i + 1)"))) } else { Button(p.nom) { Fenetre.montre(p) } }
                    }
                }
            }
    }
}

final class Delegue: NSObject, NSApplicationDelegate, NSMenuDelegate {
    private var icone: NSStatusItem?

    func applicationDidFinishLaunching(_ n: Notification) {
        #if DEBUG
        if let t = Essai.lit("THEME") { NSApp.appearance = NSAppearance(named: t == "sombre" ? .darkAqua : .aqua) }
        if let p = Essai.lit("PAGE").flatMap(Page.init) { Modele.ici.page = p }
        #endif
        let i = NSStatusBar.system.statusItem(withLength: NSStatusItem.squareLength)
        i.button?.image = NSImage(systemSymbolName: "heart.text.square.fill", accessibilityDescription: "DomoTech")
        let m = NSMenu()
        m.delegate = self
        i.menu = m
        icone = i
        Task { @MainActor in
            await Modele.ici.demarre()
            // Lancée avec la session : elle reste dans la barre des menus
            if !CommandLine.arguments.contains(where: { ["--cache", "--hidden"].contains($0) }) || Modele.ici.bloque != nil { Fenetre.montre() }
            #if DEBUG
            Essai.lance()
            #endif
        }
    }

    func applicationShouldTerminateAfterLastWindowClosed(_ a: NSApplication) -> Bool { false }
    func applicationShouldHandleReopen(_ a: NSApplication, hasVisibleWindows f: Bool) -> Bool { MainActor.assumeIsolated { Fenetre.montre() }; return false }
    func application(_ a: NSApplication, open urls: [URL]) { Task { @MainActor in await Modele.ici.importe(urls) } }

    func menuNeedsUpdate(_ m: NSMenu) {
        MainActor.assumeIsolated {
            m.removeAllItems()
            let e = Modele.ici.etat
            let etat = NSMenuItem(title: Modele.ici.bloque != nil ? "En attente" : e.probleme.s ?? (e.recoit.s.map { "Réception : \($0)" } ?? "Prêt à recevoir"), action: nil, keyEquivalent: "")
            etat.isEnabled = false
            m.addItem(etat)
            m.addItem(.separator())
            if !e.sante.iphone.nul {
                let d = NSMenuItem(title: "Demander à l'iPhone", action: Reveil.ici.aPortee ? #selector(demande) : nil, keyEquivalent: "")
                d.target = self
                if !Reveil.ici.aPortee { d.toolTip = "L'iPhone n'est pas à portée de Bluetooth" }
                m.addItem(d)
                m.addItem(.separator())
            }
            for p in [Page.accueil, .analyses, .sante, .sport, .repas, .calendrier, .relier] {
                let i = NSMenuItem(title: p == .accueil ? "Ouvrir DomoTech" : p.nom, action: #selector(ouvre(_:)), keyEquivalent: "")
                i.target = self
                i.representedObject = p.rawValue
                m.addItem(i)
            }
            m.addItem(.separator())
            let g = NSMenuItem(title: "Réglages…", action: #selector(reglages), keyEquivalent: ",")
            g.target = self
            m.addItem(g)
            m.addItem(NSMenuItem(title: "Quitter DomoTech", action: #selector(NSApplication.terminate(_:)), keyEquivalent: "q"))
        }
    }
    @MainActor @objc private func reglages() { FenetreReglages.montre() }
    @MainActor @objc private func demande() { Reveil.ici.demandeSante() }
    @MainActor @objc private func ouvre(_ i: NSMenuItem) { Fenetre.montre((i.representedObject as? String).flatMap(Page.init)) }
}

/// La fenêtre principale : créée à l'ouverture, détruite à la fermeture (l'appli ne garde alors que le moteur en mémoire).
@MainActor
enum Fenetre {
    private(set) static var fenetre: NSWindow?
    private static let garde = Garde()

    static func montre(_ p: Page? = nil) {
        if let p { Modele.ici.page = p }
        if fenetre == nil {
            let h = NSHostingController(rootView: Racine())
            h.sceneBridgingOptions = [.title, .toolbars]
            let f = NSWindow(contentViewController: h)
            f.styleMask = [.titled, .closable, .miniaturizable, .resizable, .fullSizeContentView]
            f.title = "DomoTech"
            f.toolbarStyle = .unified
            f.minSize = NSSize(width: 780, height: 560)
            f.setContentSize(NSSize(width: 1180, height: 780))
            f.center()
            #if DEBUG
            if Essai.lit("CAPTURE") == nil { f.setFrameAutosaveName("DomoTech") }
            #else
            f.setFrameAutosaveName("DomoTech")
            #endif
            f.isReleasedWhenClosed = false
            f.delegate = garde
            fenetre = f
        }
        NSApp.setActivationPolicy(.regular)
        Reveil.ici.ouvert()
        fenetre?.makeKeyAndOrderFront(nil)
        NSApp.activate()
    }

    static func choisitFichiers() {
        montre()
        let o = NSOpenPanel()
        o.allowsMultipleSelection = true
        o.message = "Choisissez des sauvegardes NutriFood, MéloDyx, Calendrimoi, Moni-vie ou Moni-sport."
        if o.runModal() == .OK { let l = o.urls; Task { await Modele.ici.importe(l) } }
    }

    private final class Garde: NSObject, NSWindowDelegate {
        func windowWillClose(_ n: Notification) {
            MainActor.assumeIsolated {
                fenetre?.contentViewController = nil
                fenetre = nil
                if !FenetreReglages.ouverte { NSApp.setActivationPolicy(.accessory) }
            }
        }
    }
}

/// Réglages : une fenêtre à part, avec ses onglets en haut, comme dans les applis d'Apple.
@MainActor
enum FenetreReglages {
    private static var fenetre: NSWindow?
    private static let garde = Garde()

    static func montre(_ onglet: Int? = nil) {
        if fenetre == nil {
            let t = NSTabViewController()
            t.tabStyle = .toolbar
            func ajoute(_ nom: String, _ symbole: String, _ v: some View) {
                let h = NSHostingController(rootView: v.frame(width: 580, height: 440).environment(\.locale, Locale(identifier: "fr_FR")))
                h.title = nom
                h.preferredContentSize = NSSize(width: 580, height: 440)
                let i = NSTabViewItem(viewController: h)
                i.label = nom
                i.image = NSImage(systemSymbolName: symbole, accessibilityDescription: nil)
                t.addTabViewItem(i)
            }
            ajoute("Général", "gearshape", ReglagesGeneral())
            ajoute("Calendrier", "calendar", ReglagesCalendrier())
            ajoute("Vie privée", "hand.raised", ReglagesPrives())
            ajoute("Journal", "list.bullet.rectangle", Journal())
            let f = NSWindow(contentViewController: t)
            f.styleMask = [.titled, .closable]
            f.toolbarStyle = .preference
            f.isReleasedWhenClosed = false
            f.delegate = garde
            f.center()
            fenetre = f
        }
        if let onglet { (fenetre?.contentViewController as? NSTabViewController)?.selectedTabViewItemIndex = onglet }
        NSApp.setActivationPolicy(.regular)
        fenetre?.makeKeyAndOrderFront(nil)
        NSApp.activate()
    }
    static var ouverte: Bool { fenetre != nil }

    private final class Garde: NSObject, NSWindowDelegate {
        func windowWillClose(_ n: Notification) {
            MainActor.assumeIsolated {
                fenetre?.contentViewController = nil
                fenetre = nil
                if Fenetre.fenetre == nil { NSApp.setActivationPolicy(.accessory) }
            }
        }
    }
}

struct Racine: View {
    @Bindable var m = Modele.ici
    @State private var survol = false

    var body: some View {
        Group {
            if let b = m.bloque { Bloque(texte: b) }
            else if !m.pret { Demarrage() }
            else { interieur }
        }
        .frame(minWidth: 780, minHeight: 520)
        .environment(\.locale, Locale(identifier: "fr_FR"))
        .environment(\.calendar, Jour.cal)
        .overlay(alignment: .bottom) { Bandeau() }
    }

    private var interieur: some View {
        NavigationSplitView(columnVisibility: $m.barre) {
            List(selection: Binding(get: { m.page }, set: { if let p = $0 { m.page = p } })) {
                Section { ligne(.accueil); ligne(.analyses); ligne(.calendrier) }
                Section("Ma santé") { ligne(.sante); ligne(.sport); ligne(.repas) }
                Section("Mes écoutes") { ligne(.musique) }
                Section("Appareils") { ligne(.relier) }
            }
            .frame(minWidth: 190).navigationSplitViewColumnWidth(min: 190, ideal: 205, max: 260)
            .safeAreaInset(edge: .bottom) { pied }
            .toolbar(removing: .sidebarToggle)
        } detail: {
            Group {
                switch m.page {
                case .accueil: Accueil()
                case .analyses: Analyses()
                case .sante: Sante()
                case .sport: Sport()
                case .repas: Repas()
                case .musique: Rapport(source: "melodyx", appli: "MéloDyx").id("musique")
                case .calendrier: Calendrier()
                case .relier: Relier()
                }
            }
            .background(Teinte.fond)
            .toolbar { BoutonBarre() }
            .toolbar { ToolbarItem(placement: .primaryAction) { if !m.etat.sante.iphone.nul && [.accueil, .analyses, .sante, .sport, .repas].contains(m.page) { BoutonDemande() } } }
        }
        .dropDestination(for: URL.self) { l, _ in Task { await m.importe(l) }; return true } isTargeted: { survol = $0 }
        .overlay { if survol { RoundedRectangle(cornerRadius: 12).strokeBorder(.tint, lineWidth: 3).padding(6).allowsHitTesting(false) } }
    }

    private func ligne(_ p: Page) -> some View {
        Label(p.nom, systemImage: p.symbole).listItemTint(.fixed(Teinte.page(p))).tag(p)
    }

    private var pied: some View {
        HStack(spacing: 6) {
            Image(systemName: m.etat.probleme.s == nil ? "checkmark.circle.fill" : "exclamationmark.triangle.fill").foregroundStyle(m.etat.probleme.s == nil ? Teinte.bien : Teinte.attention)
            Text(m.etat.probleme.s ?? (m.etat.recoit.s.map { "Réception : \($0)" } ?? "Prêt à recevoir")).lineLimit(2)
            Spacer(minLength: 0)
            Button { FenetreReglages.montre() } label: { Image(systemName: "gearshape").font(.body) }.buttonStyle(.plain).help("Réglages (⌘,)").accessibilityLabel("Réglages")
        }
        .font(.caption).foregroundStyle(.secondary).padding(14)
    }
}

/// Le moteur lit la clé de la santé dans le trousseau : macOS peut demander l'accord de la personne (après une mise à jour).
private struct Demarrage: View {
    @State private var long = false
    var body: some View {
        VStack(spacing: 14) {
            ProgressView("Démarrage…")
            if long { Text("macOS demande peut-être l'accès au trousseau : vos mots de passe de sauvegarde et la clé de vos données de santé y sont rangés. Entrez le mot de passe du Mac et choisissez « Toujours autoriser ».").foregroundStyle(.secondary).multilineTextAlignment(.center).frame(maxWidth: 440) }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .task { try? await Task.sleep(for: .seconds(3)); long = true }
    }
}

private struct Bloque: View {
    let texte: String
    var body: some View {
        VStack(spacing: 16) {
            Image(systemName: "heart.slash").font(.system(size: 44)).foregroundStyle(.secondary)
            Text(texte).multilineTextAlignment(.center).frame(maxWidth: 460)
            Button("Réessayer") { Task { await Modele.ici.demarre() } }.buttonStyle(.borderedProminent)
        }.frame(maxWidth: .infinity, maxHeight: .infinity)
    }
}

private struct Bandeau: View {
    @Bindable var m = Modele.ici
    var body: some View {
        if let t = m.message {
            HStack(spacing: 10) {
                Text(t).fixedSize(horizontal: false, vertical: true)
                Button { m.message = nil } label: { Image(systemName: "xmark") }.buttonStyle(.plain).foregroundStyle(.secondary).accessibilityLabel("Fermer")
            }
            .padding(.horizontal, 16).padding(.vertical, 10)
            .verre(18).frame(maxWidth: 560).padding(18)
            .task(id: t) { try? await Task.sleep(for: .seconds(6)); if !Task.isCancelled { m.message = nil } }
        }
    }
}

#if DEBUG
/// Aides aux essais (version de développement seulement) : variables ENTREPOT_…
@MainActor
enum Essai {
    nonisolated static func lit(_ k: String) -> String? { ProcessInfo.processInfo.environment["ENTREPOT_" + k] }

    /// Heure de lancement du processus (ms).
    static var debut: Int {
        var i = kinfo_proc(), n = MemoryLayout<kinfo_proc>.stride, m: [Int32] = [CTL_KERN, KERN_PROC, KERN_PROC_PID, getpid()]
        sysctl(&m, 4, &i, &n, nil, 0)
        let t = i.kp_proc.p_starttime
        return Int(t.tv_sec) * 1000 + Int(t.tv_usec) / 1000
    }

    static func lance() {
        if let t = lit("TAILLE")?.split(separator: "x").compactMap({ Double($0) }), t.count == 2 { Fenetre.fenetre?.setContentSize(NSSize(width: t[0], height: t[1])) }
        if let r = lit("REGLAGES").flatMap(Int.init) { FenetreReglages.montre(r) }
        // Jumelage accepté tout seul (essais avec le simulateur) ; le code est écrit pour être comparé
        if lit("JUMELAGE") != nil {
            Task {
                await Modele.ici.fait("iphone.ouvre")
                while true {
                    try? await Task.sleep(for: .milliseconds(500))
                    if let c = try? await Moteur.appel("etat").jumelage.code.s { print("CODE \(c)"); fflush(stdout); await Modele.ici.fait("iphone.repond", ["oui": true]); break }
                }
            }
        }
        print("ouverte en", Int(Date().timeIntervalSince1970 * 1000) - debut, "ms"); fflush(stdout)
        if lit("MAJ") != nil { Task { try? await Task.sleep(for: .seconds(5)); print("maj", await Modele.ici.fait("maj.installe") as Any, Modele.ici.message as Any); fflush(stdout) } }
        // Mesures fenêtre fermée
        if lit("FERME") != nil { Task { try? await Task.sleep(for: .seconds(5)); Fenetre.fenetre?.close() } }
        guard let f = lit("CAPTURE") else { return }
        Task {
            if let s = lit("ATTENTE").flatMap(Double.init) { try? await Task.sleep(for: .seconds(s)) } else { try? await Task.sleep(for: .seconds(4)) }
            if lit("BARRE") != nil { Modele.ici.basculeBarre(); try? await Task.sleep(for: .seconds(4)); func l(_ v: NSView) { if let s = v as? NSSplitView { print("volets", s.arrangedSubviews.map { "\($0.frame) \($0.isHidden)" }) }; v.subviews.forEach(l) }; Fenetre.fenetre?.contentView.map(l) }
            print("barre", Fenetre.fenetre?.toolbar?.items.map(\.itemIdentifier.rawValue) ?? ["aucune"], "fenetre", Fenetre.fenetre?.windowNumber ?? 0)
            fflush(stdout)
            let bulle = lit("REGLAGES") != nil || lit("PHRASE") != nil ? NSApp.windows.last { $0.isVisible && $0 != Fenetre.fenetre && $0.frame.width > 200 } : nil
            if let v = (bulle ?? Fenetre.fenetre?.attachedSheet ?? Fenetre.fenetre)?.contentView?.superview ?? Fenetre.fenetre?.contentView, let r = v.bitmapImageRepForCachingDisplay(in: v.bounds) {
                v.cacheDisplay(in: v.bounds, to: r)
                try? r.representation(using: .png, properties: [:])?.write(to: URL(fileURLWithPath: f))
            }
            exit(0)
        }
    }
}
#endif

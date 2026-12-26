import AppKit
import SwiftUI

/// Rappels du calendrier : une petite fenêtre à DomoTech, en haut à droite. macOS refuse les notifications des applis
/// distribuées sans compte développeur payant ; celle-ci ne prend pas le clavier et reste jusqu'à ce qu'on la ferme.
@MainActor
enum Rappels {
    private static var ouverts: [NSPanel] = []

    static func montre(_ r: J) {
        if let f = r.fin.dt, f < Date() { return }
        let p = NSPanel(contentRect: .zero, styleMask: [.nonactivatingPanel, .borderless], backing: .buffered, defer: false)
        p.level = .statusBar
        p.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary]
        p.isOpaque = false; p.backgroundColor = .clear; p.hasShadow = true; p.isReleasedWhenClosed = false
        let h = NSHostingView(rootView: VueRappel(r: r) { ferme(p) })
        p.contentView = h
        p.setContentSize(h.fittingSize)
        ouverts.append(p)
        range()
        p.orderFrontRegardless()
        NSSound(named: "Glass")?.play()
    }

    private static func ferme(_ p: NSPanel) {
        p.orderOut(nil)
        ouverts.removeAll { $0 === p }
        range()
    }

    private static func range() {
        guard let e = NSScreen.main?.visibleFrame else { return }
        var y = e.maxY - 12
        for p in ouverts { p.setFrameTopLeftPoint(NSPoint(x: e.maxX - p.frame.width - 14, y: y)); y -= p.frame.height + 10 }
    }
}

private struct VueRappel: View {
    let r: J
    let ferme: () -> Void
    var body: some View {
        let c = r.carte
        VStack(alignment: .leading, spacing: 10) {
            HStack(alignment: .top, spacing: 10) {
                Capsule().fill(Teinte.argb(c.color.i)).frame(width: 4, height: 40)
                VStack(alignment: .leading, spacing: 2) {
                    Text(c.title.t).font(.headline).lineLimit(2)
                    Text(c.text.t).foregroundStyle(.secondary).lineLimit(3)
                    if !c.place.t.isEmpty { Label(c.place.t, systemImage: "mappin").font(.callout).foregroundStyle(.secondary).lineLimit(2) }
                }
                Spacer(minLength: 0)
                Button(action: ferme) { Image(systemName: "xmark").font(.caption.bold()) }.buttonStyle(.plain).foregroundStyle(.secondary).accessibilityLabel("Fermer")
            }
            HStack {
                if c.go.b { Button("Y aller") { ferme(); Task { if let u = try? await Moteur.appel("trajet.lien", ["de": r.de.t, "a": c.place.t, "mode": r.mode.t]).s, let l = URL(string: u) { NSWorkspace.shared.open(l) } } } }
                Button("Dans \(c.snooze.i) min") { ferme(); let r = r; Task { try? await Task.sleep(for: .seconds(max(1, c.snooze.i) * 60)); Rappels.montre(r) } }
                Button("Ouvrir") { ferme(); Modele.ici.jourVoulu = r.jour.dt; Fenetre.montre(.calendrier) }
            }
        }
        .padding(14).frame(width: 340, alignment: .leading).background(.regularMaterial, in: .rect(cornerRadius: 14)).overlay { RoundedRectangle(cornerRadius: 14).strokeBorder(Teinte.trait) }
    }
}

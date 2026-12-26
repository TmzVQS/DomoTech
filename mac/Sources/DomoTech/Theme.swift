import AppKit
import Charts
import SwiftUI

enum Teinte {
    static func deux(_ clair: UInt32, _ sombre: UInt32) -> Color {
        Color(nsColor: NSColor(name: nil) { a in
            let c = a.bestMatch(from: [.aqua, .darkAqua]) == .darkAqua ? sombre : clair
            return NSColor(srgbRed: CGFloat(c >> 16 & 255) / 255, green: CGFloat(c >> 8 & 255) / 255, blue: CGFloat(c & 255) / 255, alpha: 1)
        })
    }
    static let fond = deux(0xf5f5f7, 0x1c1c1e)
    static let carte = deux(0xffffff, 0x2c2c2e)
    static let trait = deux(0xe3e3e8, 0x3f3f42)
    static let piste = deux(0xe8e8ed, 0x3a3a3c)
    static let bien = deux(0x1f8a3b, 0x30d158)
    static let attention = deux(0xc96a00, 0xff9f0a)
    static let mal = deux(0xd12c22, 0xff6961)

    /// Séries des graphiques : même ordre fixe que l'appli Rust (`look.rs`).
    static let series: [Color] = [deux(0x257de0, 0x338ced), deux(0xf47230, 0xe76624), deux(0x00b894, 0x00a888), deux(0xf2a600, 0xd28e05), deux(0xee7fac, 0xe24d8b), deux(0x008a17, 0x0aac23), deux(0x6a4ce2, 0x9887ef), deux(0xec4647, 0xeb6263)]
    static func serie(_ i: Int) -> Color { i < series.count ? series[max(0, i)] : deux(0xb4bac3, 0x5b616b) }

    static func page(_ p: Page) -> Color {
        switch p {
        case .accueil, .relier: return deux(0x007aff, 0x0a84ff)
        case .sante, .musique: return deux(0xff2d55, 0xff375f)
        case .analyses: return deux(0x8944ab, 0xbf5af2)
        case .sport: return deux(0xf06a00, 0xff9f0a)
        case .repas: return deux(0x28a745, 0x30d158)
        case .calendrier: return deux(0x5856d6, 0x7d7aff)
        }
    }
    /// Couleur Calendrimoi (0xAARRGGBB).
    static func argb(_ c: Int) -> Color { let c = UInt32(truncatingIfNeeded: c) & 0xffffff; return deux(c, c) }

    static let bouger = deux(0xe5174f, 0xff375f), exercice = deux(0x3f9b0b, 0x92e82a), debout = deux(0x0a9fb5, 0x40cbe0)
    // Phases de sommeil (palette vérifiée pour les daltoniens, en clair et en sombre)
    static let profond = deux(0x4a3aa7, 0x7a6bf0), paradoxal = deux(0x1baf7a, 0x199e70), leger = deux(0x2a78d6, 0x3987e5), eveil = deux(0xeb6834, 0xd95926)
}

/// Familles de mesures, dans l'ordre et avec les couleurs de l'app Santé.
struct Famille: Identifiable, Hashable {
    let id, nom, symbole: String
    let couleur: Color
    static let toutes = [
        Famille(id: "activite", nom: "Activité", symbole: "flame.fill", couleur: Teinte.deux(0xe8501a, 0xff7a45)),
        Famille(id: "coeur", nom: "Cœur", symbole: "heart.fill", couleur: Teinte.deux(0xe8274b, 0xff4f6d)),
        Famille(id: "sommeil", nom: "Sommeil", symbole: "bed.double.fill", couleur: Teinte.deux(0x5b4fd0, 0x8f86ff)),
        Famille(id: "corps", nom: "Mensurations", symbole: "figure.arms.open", couleur: Teinte.deux(0xa03fc4, 0xc977ea)),
        Famille(id: "vitaux", nom: "Signes vitaux", symbole: "waveform.path.ecg", couleur: Teinte.deux(0x0f8fa3, 0x3fc3d8)),
        Famille(id: "mobilite", nom: "Mobilité", symbole: "figure.walk.motion", couleur: Teinte.deux(0xb8730a, 0xf0a53a)),
        Famille(id: "nutrition", nom: "Nutrition", symbole: "carrot.fill", couleur: Teinte.deux(0x2f8f3a, 0x4cd05f)),
        Famille(id: "bienetre", nom: "Bien-être", symbole: "brain.head.profile", couleur: Teinte.deux(0x1580a8, 0x5cc3ea)),
        Famille(id: "cycle", nom: "Suivi du cycle", symbole: "circle.dotted", couleur: Teinte.deux(0xc93d78, 0xf778a8)),
    ]
    static func de(_ id: String) -> Famille { toutes.first { $0.id == id } ?? toutes[0] }
}

// ---------- Briques communes ----------

extension View {
    /// Ce qui flotte au-dessus de la page : verre de macOS 26 et plus récent, matière translucide avant.
    @ViewBuilder func verre(_ rayon: CGFloat) -> some View {
        if #available(macOS 26, *) { glassEffect(.regular, in: .rect(cornerRadius: rayon)) }
        else { background(.regularMaterial, in: .rect(cornerRadius: rayon)).overlay { RoundedRectangle(cornerRadius: rayon).strokeBorder(Teinte.trait) }.shadow(radius: 8, y: 2) }
    }
}

extension Font {
    /// Grands chiffres, arrondis comme dans Santé et Forme.
    static let chiffre = Font.system(.title2, design: .rounded).weight(.semibold)
}

/// Page ouverte depuis une autre : retour, dans la barre d'outils.
struct PageOuverte: ViewModifier {
    let retour: () -> Void
    func body(content: Content) -> some View {
        content.frame(maxWidth: .infinity, maxHeight: .infinity).background(Teinte.fond).navigationBarBackButtonHidden().toolbar {
            BoutonBarre()
            ToolbarItem(placement: .navigation) { Button(action: retour) { Label("Retour", systemImage: "chevron.backward") }.keyboardShortcut("[").help("Revenir (⌘[)") }
        }
    }
}

/// Afficher ou masquer la barre latérale.
struct BoutonBarre: ToolbarContent {
    var body: some ToolbarContent {
        ToolbarItem(placement: .navigation) { Button { Modele.ici.basculeBarre() } label: { Label("Barre latérale", systemImage: "sidebar.leading") }.help("Afficher ou masquer la barre latérale") }
    }
}

/// Choix de la période, dans la barre d'outils.
struct ChoixPeriode: ToolbarContent {
    @Binding var periode: String
    var jour = false
    var body: some ToolbarContent {
        ToolbarItem(placement: .principal) {
            Picker("Période", selection: $periode) { if jour { Text("Jour").tag("day") }; Text("Semaine").tag("week"); Text("Mois").tag("month"); Text("Année").tag("year") }.pickerStyle(.segmented).labelsHidden().fixedSize()
        }
    }
}

struct Carte<C: View>: View {
    var titre: String?
    var symbole: String?
    var couleur: Color = .accentColor
    var note: String?
    @ViewBuilder var contenu: C
    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            if let titre {
                HStack(spacing: 6) {
                    if let symbole { Image(systemName: symbole).foregroundStyle(couleur) }
                    Text(titre).font(.headline).lineLimit(1)
                    Spacer(minLength: 8)
                    if let note { Text(note).font(.caption).foregroundStyle(.secondary).lineLimit(1) }
                }
            }
            contenu
        }
        .padding(16).frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .background(Teinte.carte, in: .rect(cornerRadius: 18, style: .continuous))
    }
}

/// Page qui défile, avec une largeur maximale confortable.
struct Defile<C: View>: View {
    @ViewBuilder var contenu: C
    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 14) {
                contenu
            }
                .padding(20).frame(maxWidth: 1280).frame(maxWidth: .infinity)
        }
    }
}

/// Grille de cartes de même hauteur sur chaque rangée.
struct Grille<C: View>: View {
    var mini: CGFloat = 220
    @ViewBuilder var contenu: C
    var body: some View { LazyVGrid(columns: [GridItem(.adaptive(minimum: mini), spacing: 14, alignment: .top)], spacing: 14) { contenu } }
}

struct TitreGroupe: View {
    let t: String
    init(_ t: String) { self.t = t }
    var body: some View { Text(t).font(.title2.bold()).padding(.top, 10).accessibilityAddTraits(.isHeader) }
}

struct Vide<A: View>: View {
    let symbole, titre, texte: String
    @ViewBuilder var action: A
    var body: some View {
        ContentUnavailableView { Label(titre, systemImage: symbole) } description: { Text(texte).frame(maxWidth: 460) } actions: { action }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
    }
}

/// « + 12 % », en couleur seulement si une hausse est bonne ou mauvaise.
struct Evolution: View {
    let v: Double
    var sens = 0
    var contre: String?
    var body: some View {
        let nul = abs(v) < 0.005
        let c: Color = nul || sens == 0 ? .secondary : (v > 0) == (sens > 0) ? Teinte.bien : Teinte.mal
        HStack(spacing: 3) {
            Image(systemName: nul ? "equal" : v > 0 ? "arrow.up.right" : "arrow.down.right").imageScale(.small)
            Text(nul ? "stable" : v >= 9.995 ? "× \(nombre(1 + v))" : "\(nombre(abs(v) * 100)) %")
            if let contre { Text(contre).foregroundStyle(Color.secondary) }
        }.font(.caption).foregroundStyle(c).lineLimit(1)
    }
}

/// Période affichée : flèches, titre et retour à aujourd'hui.
struct Navigation: View {
    let titre: String
    let dernier: Bool
    let bouge: (Int) -> Void
    var aujourdhui: (() -> Void)?
    /// Toute la largeur : titre à gauche, flèches à droite, comme dans Calendrier.
    var large = false
    var body: some View {
        if large {
            HStack(spacing: 6) {
                Text(titre).font(.title.bold()).lineLimit(1).minimumScaleFactor(0.7)
                Spacer(minLength: 8)
                Button { bouge(-1) } label: { Image(systemName: "chevron.left") }.buttonBorderShape(.circle).help("Avant").accessibilityLabel("Période d'avant")
                if let aujourdhui { Button("Aujourd'hui", action: aujourdhui).buttonBorderShape(.capsule).keyboardShortcut("t") }
                Button { bouge(1) } label: { Image(systemName: "chevron.right") }.buttonBorderShape(.circle).disabled(dernier).help("Après").accessibilityLabel("Période d'après")
            }.controlSize(.large)
        } else { serre }
    }
    private var serre: some View {
        HStack(spacing: 8) {
            Button { bouge(-1) } label: { Image(systemName: "chevron.left") }.help("Avant").accessibilityLabel("Période d'avant")
            Text(titre).font(.title2.bold()).lineLimit(1).minimumScaleFactor(0.8)
            Button { bouge(1) } label: { Image(systemName: "chevron.right") }.disabled(dernier).help("Après").accessibilityLabel("Période d'après")
            if !dernier, let aujourdhui { Button("Aujourd'hui", action: aujourdhui) }
        }.buttonBorderShape(.circle)
    }
}

/// Date de la barre survolée dans un graphique de temps.
struct Survol: ViewModifier {
    @Binding var date: Date?
    func body(content: Content) -> some View {
        content.chartOverlay { p in
            GeometryReader { g in
                Rectangle().fill(.clear).contentShape(Rectangle()).onContinuousHover { e in
                    guard case .active(let ou) = e, let f = p.plotFrame else { date = nil; return }
                    let x = ou.x - g[f].origin.x
                    date = x >= 0 && x <= g[f].width ? p.value(atX: x) : nil
                }
            }
        }
    }
}

/// Bulle de survol.
struct Bulle: View {
    let titre: String
    var lignes: [String] = []
    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(titre).font(.caption).foregroundStyle(.secondary)
            ForEach(lignes, id: \.self) { Text($0).font(.callout.weight(.semibold)) }
        }
        .padding(.horizontal, 9).padding(.vertical, 6).background(Teinte.carte, in: .rect(cornerRadius: 8)).overlay { RoundedRectangle(cornerRadius: 8).strokeBorder(Teinte.trait) }
        .shadow(color: .black.opacity(0.12), radius: 4, y: 1).fixedSize()
    }
}

struct LignePaire: View {
    let nom, valeur: String
    var body: some View {
        HStack(alignment: .firstTextBaseline) { Text(nom).foregroundStyle(.secondary); Spacer(minLength: 12); Text(valeur).fontWeight(.medium).monospacedDigit() }
    }
}

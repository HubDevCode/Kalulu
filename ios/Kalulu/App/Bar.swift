import SwiftUI

/// Le misure della barra: quelle della barra di iOS, che nella Cerca prende il suo posto.
@MainActor
enum BarSize {
    static let side: CGFloat = 21
    static let gap: CGFloat = 8
    static let tall: CGFloat = 62
    static let small: CGFloat = 48
    static let mini: CGFloat = 64

    /// Dal fondo dello schermo.
    static var bottom: CGFloat {
        let scene = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.first
        return scene?.keyWindow?.safeAreaInsets.bottom ?? 34 > 0 ? 21 : 12
    }

    /// Il posto da lasciare in fondo alle pagine, oltre a quello che iOS tiene per la sua barra, alta uguale.
    static func room(mini song: Bool) -> CGFloat { song ? mini + gap : 0 }
}

/// La barra di iOS c'è sempre, ma fuori dalla Cerca non si vede: a toglierla del tutto, tornando, il campo della ricerca
/// finirebbe in cima alla pagina e non più dentro alla barra.
@MainActor
enum SystemBar {
    static func show(_ on: Bool) {
        let windows = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.flatMap(\.windows)
        for bar in windows.compactMap({ $0.rootViewController.flatMap(find) }) {
            bar.isUserInteractionEnabled = on
            bar.accessibilityElementsHidden = !on
            UIView.animate(withDuration: 0.2) { bar.alpha = on ? 1 : 0 }
        }
    }

    private static func find(_ from: UIViewController) -> UITabBar? {
        if let tabs = from as? UITabBarController { return tabs.tabBar }
        return from.children.lazy.compactMap(find).first
    }
}

/// Barra e mini lettore, larghi uguali. Scorrendo si stringono in una riga sola: la scheda, il brano, la ricerca.
struct Bar: View {
    let room: Namespace.ID
    let open: () -> Void
    @Environment(\.colors) private var colors
    @Environment(Nav.self) private var nav
    @Environment(Player.self) private var player
    @Namespace private var marks

    private var small: Bool { nav.small }
    /// Senza un brano la barra resta lunga: da sola in un angolo si vedrebbe male.
    private var narrow: Bool { small && player.song != nil }
    private var side: CGFloat { small ? BarSize.small : BarSize.tall }

    var body: some View {
        GlassEffectContainer(spacing: 4) {
            ZStack(alignment: .bottom) {
                if player.song != nil { mini }
                HStack(spacing: BarSize.gap) {
                    tabs
                    if narrow { Spacer(minLength: 0) }
                    search
                }
            }
        }
        .frame(maxWidth: 480)
        .padding(.horizontal, BarSize.side)
        .animation(.spring(duration: 0.45, bounce: 0.22), value: small)
        .animation(.spring(duration: 0.45, bounce: 0.22), value: player.song != nil)
        .animation(.spring(duration: 0.4, bounce: 0.3), value: nav.tab)
    }

    private var mini: some View {
        MiniPlayer(size: small ? .small : .tall, open: open)
            .frame(height: small ? BarSize.small : BarSize.mini)
            .matchedTransitionSource(id: "mini", in: room) { $0.clipShape(.rect(cornerRadius: BarSize.mini / 2)) }
            .padding(.horizontal, small ? BarSize.small + BarSize.gap : 0)
            .padding(.bottom, small ? 0 : BarSize.tall + BarSize.gap)
            .transition(.move(edge: .bottom).combined(with: .opacity))
    }

    // MARK: Le schede

    private var tabs: some View {
        let last = nav.tab == .library ? Tabs.library : .home
        return HStack(spacing: 0) {
            ForEach([Tabs.home, .library], id: \.self) { tab in
                if !narrow || tab == last { key(tab) }
            }
        }
        .padding(4)
        .frame(width: narrow ? side : nil, height: side)
        .glass()
        .accessibilityElement(children: .contain)
        .accessibilityAddTraits(.isTabBar)
    }

    private func key(_ tab: Tabs) -> some View {
        let on = nav.tab == tab
        let home = tab == .home
        return Button { touch(tab) } label: {
            VStack(spacing: 3) {
                Image(systemName: home ? "house.fill" : "square.stack.fill").font(.system(size: 21, weight: .medium))
                if !small { Text(home ? tr("Home") : tr("Library")).font(.system(size: 11, weight: on ? .bold : .semibold)).transition(.opacity) }
            }
            .foregroundStyle(on ? colors.primary : colors.onSurface)
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .background {
                if on, !narrow { Capsule().fill(colors.primary.opacity(0.2)).matchedGeometryEffect(id: "here", in: marks) }
            }
            .contentShape(.capsule)
        }
        .buttonStyle(.plain)
        .accessibilityLabel(home ? tr("Home") : tr("Library"))
        .accessibilityAddTraits(on ? .isSelected : [])
    }

    private var search: some View {
        let on = nav.tab == .search
        return Button { touch(.search) } label: {
            Image(systemName: "magnifyingglass")
                .font(.system(size: small ? 19 : 23, weight: .medium))
                .foregroundStyle(on ? colors.primary : colors.onSurface)
                .frame(width: side, height: side)
                .contentShape(.circle)
        }
        .buttonStyle(.plain)
        .glass(in: Circle())
        .accessibilityLabel(tr("Search"))
        .accessibilityAddTraits(on ? .isSelected : [])
    }

    /// Come la barra di iOS: stretta si riapre; di nuovo sulla stessa scheda torna alla prima pagina, e poi in cima.
    private func touch(_ tab: Tabs) {
        if narrow, tab == nav.tab, tab != .search {
            nav.small = false
        } else if nav.tab != tab {
            nav.tab = tab
        } else if nav.paths[tab]?.isEmpty ?? true {
            nav.tops += 1
        } else {
            nav.paths[tab] = []
        }
    }
}

/// Ogni pagina lascia in fondo il posto alla barra, e scorrendo la stringe. Nella prima pagina della Cerca ci pensa iOS.
struct Floor: ViewModifier {
    let native: Bool
    @Environment(Nav.self) private var nav
    @Environment(Player.self) private var player
    @State private var typing = false

    func body(content: Content) -> some View {
        if native {
            content
        } else {
            content
                .safeAreaBar(edge: .bottom, spacing: 0) { Color.clear.frame(height: height).allowsHitTesting(false).accessibilityHidden(true) }
                .onScrollGeometryChange(for: CGFloat.self, of: Self.depth) { old, new in nav.scrolled(from: old, to: new) }
                // Con la tastiera su la barra è sotto.
                .onReceive(NotificationCenter.default.publisher(for: UIResponder.keyboardWillShowNotification)) { _ in typing = true }
                .onReceive(NotificationCenter.default.publisher(for: UIResponder.keyboardWillHideNotification)) { _ in typing = false }
        }
    }

    private var height: CGFloat { typing || nav.picking ? 0 : BarSize.room(mini: player.song != nil) }

    /// Quanto si è scesi, senza i rimbalzi in cima e in fondo.
    nonisolated private static func depth(_ area: ScrollGeometry) -> CGFloat {
        let insets = area.contentInsets.top + area.contentInsets.bottom
        let most = max(0, area.contentSize.height + insets - area.containerSize.height)
        return min(most, max(0, area.contentOffset.y + area.contentInsets.top))
    }
}

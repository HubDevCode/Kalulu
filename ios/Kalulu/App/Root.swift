import SwiftUI

/// La barra in basso, il mini lettore e ciò che ci si apre sopra. Nella Cerca la barra è quella di iOS 26, col campo
/// dentro; altrove è la nostra (`Bar`), lunga come il mini lettore, che lì può essere più alto.
struct Root: View {
    @Environment(\.colors) private var colors
    @Environment(Nav.self) private var nav
    @Environment(Player.self) private var player
    /// Lo zoom dal mini lettore riesce solo se chi apre il lettore è uno `@State`: `nav.player` lo segue.
    @State private var open = false
    @Namespace private var room

    private struct Whose: Equatable { let native: Bool; let tab: Tabs; let song: Bool }

    var body: some View {
        @Bindable var nav = nav
        TabView(selection: $nav.tab) {
            Tab(tr("Home"), systemImage: "house.fill", value: Tabs.home) { Stack(tab: .home) { HomePage() } }
            Tab(tr("Library"), systemImage: "square.stack.fill", value: Tabs.library) { Stack(tab: .library) { LibraryPage() } }
            Tab(tr("Search"), systemImage: "magnifyingglass", value: Tabs.search, role: .search) { Stack(tab: .search) { SearchPage() } }
        }
        .tabBarMinimizeBehavior(nav.native ? .onScrollDown : .never)
        // iOS la costruisce, e a volte la rifà, un momento dopo: si ripete.
        .task(id: Whose(native: nav.native, tab: nav.tab, song: player.song != nil)) {
            for wait in [0, 60, 300, 1000] {
                try? await Task.sleep(for: .milliseconds(wait))
                if Task.isCancelled { return }
                SystemBar.show(nav.native)
            }
        }
        .tabViewBottomAccessory(isEnabled: player.song != nil && nav.native) {
            MiniPlayer(size: .slot) { open = true }
                .matchedTransitionSource(id: "slot", in: room)
        }
        .overlay { dock }
        .overlay { Drawer() }
        .overlay(alignment: .top) { Message() }
        .fullScreenCover(isPresented: $open) {
            PlayerPage()
                .navigationTransition(.zoom(sourceID: nav.native ? "slot" : "mini", in: room))
                .sheets(when: true)
                .overlay(alignment: .top) { Message() }
        }
        .sheets(when: !open && !K.nav.setup)
        .modifier(Whole())
        .modifier(Followed())
        .onChange(of: open) { nav.player = open }
        .onChange(of: nav.player) { open = nav.player }
        .onChange(of: nav.tab) { nav.small = false }
        .onChange(of: nav.paths) { nav.small = false }
        .sensoryFeedback(.selection, trigger: nav.tab)
    }

    /// Attaccata al fondo dello schermo, anche sotto alla tastiera.
    private var dock: some View {
        let shown = !nav.native && !nav.picking
        return VStack(spacing: 0) {
            Spacer(minLength: 0)
            if shown {
                Bar(room: room) { open = true }
                    .padding(.bottom, BarSize.bottom)
                    .transition(.opacity)
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .ignoresSafeArea(edges: .bottom)
        .animation(.easeInOut(duration: 0.25), value: shown)
    }
}

/// Le pagine che coprono tutto. Se ci sono lo dice il motore.
private struct Whole: ViewModifier {
    @Environment(Nav.self) private var nav

    func body(content: Content) -> some View {
        content
            .background { Color.clear.fullScreenCover(isPresented: Binding { K.show.full && !nav.player } set: { if !$0 { K.show.setFull(false) } }) { VisualizerPage() } }
            .background { Color.clear.fullScreenCover(isPresented: Binding { K.recap.open } set: { if !$0 { K.recap.open = false } }) { StoryPage().overlay(alignment: .top) { Message() } } }
            .background { Color.clear.fullScreenCover(isPresented: Binding { K.nav.setup } set: { _ in }) { SetupPage().sheets(when: true).overlay(alignment: .top) { Message() } } }
    }
}

/// Ciò che il motore apre da sé: pagine, finestre, menu, impostazioni.
private struct Followed: ViewModifier {
    @Environment(Nav.self) private var nav

    private struct Settings: Equatable { let open: Bool; let page: String }
    private struct Place: Equatable { let page: K.Page; let item: String }

    func body(content: Content) -> some View {
        content
            .onChange(of: Place(page: K.nav.page, item: K.nav.item.song.id)) { nav.follow() }
            .onChange(of: K.nav.dialog) { _, dialog in
                if dialog != .none { nav.sheet = .dialog(dialog) } else if case .dialog = nav.sheet { nav.sheet = nil }
            }
            .onChange(of: K.nav.menu) { _, on in
                if on { nav.sheet = .menu } else if nav.sheet == .menu { nav.sheet = nil }
            }
            // Chiusa una finestra col dito, lo sa anche il motore.
            .onChange(of: nav.sheet) { old, new in
                if case .dialog = old, K.nav.dialog != .none {
                    if case .dialog = new {} else { K.nav.dialog = .none }
                }
                if old == .menu, new != .menu, K.nav.menu { K.nav.menu = false }
                if case let .dialog(dialog)? = new, K.nav.dialog != dialog { K.nav.dialog = dialog }
            }
            .onChange(of: K.nav.expanded) { _, up in if up { nav.player = true } }
            .onChange(of: nav.player) { _, up in if K.nav.expanded != up { K.nav.expanded = up } }
            .onChange(of: Settings(open: K.prefs.open, page: K.prefs.page)) { _, new in
                if new.open { nav.follow(prefs: new.page) }
            }
            // Il giro guidato mostra l'app degli altri telefoni: qui non serve.
            .onChange(of: K.tour.open, initial: true) { _, on in if on { K.tour.leave() } }
    }
}

/// Una scheda con la sua pila di pagine.
struct Stack<Content: View>: View {
    let tab: Tabs
    @ViewBuilder var content: Content
    @Environment(Nav.self) private var nav

    var body: some View {
        NavigationStack(path: Binding { nav.paths[tab] ?? [] } set: { nav.paths[tab] = $0 }) {
            content
                .modifier(Floor(native: tab == .search))
                .navigationDestination(for: Page.self) { PageView(page: $0).toolbarTitleDisplayMode(.inline).modifier(Floor(native: false)) }
        }
    }
}

struct PageView: View {
    let page: Page

    var body: some View {
        switch page {
        case let .collection(item): CollectionPage(item: item)
        case .podcasts: PodcastsPage()
        case .equalizer: EqualizerPage()
        case .dj: MixerPage()
        case .history: HistoryPage()
        case .together: TogetherPage()
        case .stats: StatsPage()
        case .downloads: DownloadsPage()
        case .imports: ImportsPage()
        case .settings: SettingsPage()
        case let .prefs(id): PrefsPage(id: id)
        }
    }
}

struct SheetView: View {
    let sheet: Sheet

    var body: some View {
        switch sheet {
        case .menu: MenuSheet()
        case .queue: QueueSheet()
        case .lyricsTools: LyricsTools()
        case .newPlaylist: NewPlaylistSheet()
        case .recognized: RecognizedSheet()
        case let .dialog(dialog): DialogView(dialog: dialog)
        }
    }
}

/// Due parole in una goccia di vetro, in alto, e a volte come tornare indietro.
private struct Message: View {
    @Environment(\.colors) private var colors
    @State private var shown = false

    var body: some View {
        ZStack {
            if shown, !K.nav.toast.isEmpty {
                HStack(spacing: 14) {
                    Text(K.nav.toast).foregroundStyle(colors.onSurface)
                    if !K.nav.toastAction.isEmpty {
                        Button(K.nav.toastAction) { K.nav.undo(); withAnimation(.snappy) { shown = false } }.foregroundStyle(colors.primary)
                    }
                }
                .font(.system(size: 14, weight: .semibold))
                .padding(.horizontal, 20)
                .frame(minHeight: 44)
                .glass(touch: false)
                .padding(.horizontal, 16)
                .padding(.top, 8)
                .transition(.move(edge: .top).combined(with: .opacity))
                .accessibilityAddTraits(.updatesFrequently)
            }
        }
        .task(id: K.nav.toasts) {
            guard K.nav.toasts > 0, !K.nav.toast.isEmpty else { return }
            withAnimation(.snappy) { shown = true }
            try? await Task.sleep(for: .seconds(K.nav.toastAction.isEmpty ? 2.6 : 5))
            if !Task.isCancelled { withAnimation(.snappy) { shown = false } }
        }
    }
}

/// Il menu laterale: una lastra di vetro tutt'uno col bordo sinistro, da cima a fondo. Si apre e si chiude col dito.
private struct Drawer: View {
    @Environment(\.colors) private var colors
    @Environment(Nav.self) private var nav
    /// Quanto lo ha spostato il dito, e dove finirebbe lasciandolo andare.
    @State private var pull: CGFloat = 0
    @State private var going: CGFloat = 0
    @GestureState private var held = false
    /// Una voce toccata mentre si trascina non si apre.
    @State private var dragged = Date.distantPast

    private static let spring = Animation.spring(duration: 0.4, bounce: 0.1)

    var body: some View {
        GeometryReader { area in
            let wide = min(320, area.size.width * 0.8)
            let seen = min(wide, max(0, (nav.drawer ? wide : 0) + pull))
            ZStack(alignment: .leading) {
                if !nav.drawer, nav.paths[nav.tab]?.isEmpty ?? true {
                    Color.clear.frame(width: 16).contentShape(.rect).gesture(drag).accessibilityHidden(true)
                }
                if nav.drawer || pull > 0 {
                    Color.black.opacity(0.45 * seen / wide)
                        .onTapGesture { nav.drawer = false }
                        .simultaneousGesture(drag)
                        .transition(.opacity)
                        .accessibilityLabel(tr("Close"))
                        .accessibilityAddTraits(.isButton)
                    panel(area.safeAreaInsets)
                        .frame(width: wide)
                        .background { slab }
                        .offset(x: seen - wide)
                        .simultaneousGesture(drag)
                        .transition(.move(edge: .leading))
                        .accessibilityAddTraits(.isModal)
                        .accessibilityAction(.escape) { nav.drawer = false }
                }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .leading)
            .ignoresSafeArea()
            .onChange(of: held) { if !held { settle(wide) } }
        }
        .animation(Self.spring, value: nav.drawer)
        .sensoryFeedback(.selection, trigger: nav.drawer)
    }

    /// Il vetro continua oltre allo schermo: a sinistra non si vede dove finisce.
    private var slab: some View {
        let shape = UnevenRoundedRectangle(bottomTrailingRadius: 40, topTrailingRadius: 40, style: .continuous)
        return Color.clear
            .glassEffect(.regular.tint(colors.surface.opacity(0.6)), in: shape)
            .overlay {
                LinearGradient(colors: [colors.primaryContainer.opacity(0.5), .clear], startPoint: .top, endPoint: UnitPoint(x: 0.5, y: 0.3))
                    .clipShape(shape)
            }
            .padding(.leading, -40)
    }

    private var drag: some Gesture {
        // Si misura sullo schermo, non sul menu che si sposta.
        DragGesture(minimumDistance: 10, coordinateSpace: .global)
            .updating($held) { _, held, _ in held = true }
            .onChanged { move in
                let by = move.translation
                // In su e in giù scorrono le voci.
                guard pull != 0 || abs(by.width) > abs(by.height) else { return }
                (pull, going, dragged) = (by.width, move.predictedEndTranslation.width, .now)
            }
    }

    /// Anche se il gesto lo interrompe iOS, il menu non resta a metà.
    private func settle(_ wide: CGFloat) {
        guard pull != 0 else { return }
        let end = (nav.drawer ? wide : 0) + going
        withAnimation(Self.spring) {
            nav.drawer = end > wide / 2
            (pull, going) = (0, 0)
        }
    }

    private func panel(_ edges: EdgeInsets) -> some View {
        VStack(spacing: 0) {
            Button { choose { nav.drawer = false; nav.sheet = .dialog(.account) } } label: {
                HStack(spacing: 14) {
                    AccountFace(size: 58)
                    VStack(alignment: .leading, spacing: 7) {
                        Wordmark(height: 21)
                        Text(who).font(.system(size: 14)).foregroundStyle(colors.onSurfaceVariant).lineLimit(1).minimumScaleFactor(0.8)
                    }
                    Spacer(minLength: 0)
                }
                .padding(.horizontal, 20)
                .padding(.top, edges.top + 10)
                .padding(.bottom, 14)
                .contentShape(.rect)
            }
            .buttonStyle(.plain)
            .accessibilityElement(children: .ignore)
            .accessibilityLabel("Kalulu, " + who)
            .accessibilityAddTraits(.isButton)
            ScrollView {
                VStack(alignment: .leading, spacing: 2) {
                    ForEach(K.spots.groups, id: \.title) { group in
                        Text(group.title).font(.system(size: 13, weight: .semibold)).foregroundStyle(colors.primary).padding(.leading, 16).padding(.top, 14).padding(.bottom, 4)
                            .accessibilityAddTraits(.isHeader)
                        ForEach(group.rows, id: \.id) { row($0) }
                    }
                }
                .padding(.horizontal, 12)
                .padding(.bottom, 12)
            }
            .scrollBounceBehavior(.basedOnSize)
            HStack {
                Text("Kalulu \(K.nav.version) · open source").font(.system(size: 12)).foregroundStyle(colors.onSurfaceVariant)
                Spacer()
                RoundButton(tr("Edit"), icon: "pencil", size: 40) { nav.open(.prefs("spots")) }
            }
            .padding(.horizontal, 20)
            .padding(.top, 10)
            .padding(.bottom, max(16, edges.bottom))
        }
    }

    private func choose(_ action: () -> Void) {
        if dragged.timeIntervalSinceNow < -0.25 { action() }
    }

    private var who: String {
        let names = [K.accounts.google, K.accounts.spotify].filter { !$0.isEmpty }
        return names.isEmpty ? tr("Sign in with your accounts") : names.joined(separator: " · ")
    }

    private func row(_ spot: K.Spot) -> some View {
        let top = nav.paths[nav.tab]?.isEmpty ?? true
        let here = top && (spot.id == "home" && nav.tab == .home || spot.id == "search" && nav.tab == .search || spot.id == "library" && nav.tab == .library)
        return Button { choose { nav.visit(spot.id) } } label: {
            HStack(spacing: 14) {
                SpotIcon(id: spot.id, size: 24)
                Text(spot.text).font(.system(size: 15, weight: here ? .bold : .medium))
                Spacer(minLength: 0)
            }
            .foregroundStyle(here ? colors.onSecondaryContainer : colors.onSurface)
            .padding(.horizontal, 14)
            .frame(height: 48)
            .background(here ? colors.secondaryContainer : .clear, in: .capsule)
            .contentShape(.capsule)
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(here ? .isSelected : [])
    }
}

/// La faccia di chi usa l'app: la foto dell'account, o il coniglio.
struct AccountFace: View {
    let size: CGFloat
    @Environment(\.colors) private var colors

    var body: some View {
        ZStack {
            if K.accounts.photo.shown { PictureView(picture: K.accounts.photo) } else { Bunny(ink: colors.onPrimaryContainer, still: true).background(colors.primaryContainer) }
        }
        .frame(width: size, height: size)
        .clipShape(.circle)
        .accessibilityHidden(true)
    }
}

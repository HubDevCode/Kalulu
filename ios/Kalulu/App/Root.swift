import SwiftUI

/// La barra in basso, il mini lettore e ciò che ci si apre sopra. Barra, campo di ricerca e mini lettore sono quelli
/// di iOS 26: il vetro, lo stringersi scorrendo e il fondersi tra loro li fa il sistema.
struct Root: View {
    @Environment(\.colors) private var colors
    @Environment(Nav.self) private var nav
    @Environment(Player.self) private var player
    /// Lo zoom dal mini lettore riesce solo se chi apre il lettore è uno `@State`: `nav.player` lo segue.
    @State private var open = false
    @Namespace private var room

    var body: some View {
        @Bindable var nav = nav
        TabView(selection: $nav.tab) {
            Tab(tr("Home"), systemImage: "house.fill", value: Tabs.home) { Stack(tab: .home) { HomePage() } }
            Tab(tr("Library"), systemImage: "square.stack.fill", value: Tabs.library) { Stack(tab: .library) { LibraryPage() } }
            Tab(tr("Search"), systemImage: "magnifyingglass", value: Tabs.search, role: .search) { Stack(tab: .search) { SearchPage() } }
        }
        .tabBarMinimizeBehavior(.onScrollDown)
        .tabViewBottomAccessory(isEnabled: player.song != nil) {
            MiniPlayer { open = true }
                .matchedTransitionSource(id: "player", in: room)
        }
        .overlay { Drawer() }
        .overlay(alignment: .top) { Message() }
        .fullScreenCover(isPresented: $open) {
            PlayerPage()
                .navigationTransition(.zoom(sourceID: "player", in: room))
                .sheets(when: true)
                .overlay(alignment: .top) { Message() }
        }
        .sheets(when: !open && !K.nav.setup)
        .modifier(Whole())
        .modifier(Followed())
        .onChange(of: open) { nav.player = open }
        .onChange(of: nav.player) { open = nav.player }
        .sensoryFeedback(.selection, trigger: nav.tab)
    }
}

/// Le finestre dal basso si aprono da chi sta più in alto: la pagina, il lettore o la configurazione iniziale.
private struct Sheets: ViewModifier {
    let when: Bool
    @Environment(Nav.self) private var nav

    func body(content: Content) -> some View {
        content.sheet(item: Binding { when ? nav.sheet : nil } set: { if when { nav.sheet = $0 } }) { SheetView(sheet: $0) }
    }
}

extension View {
    func sheets(when: Bool) -> some View { modifier(Sheets(when: when)) }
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
            content.navigationDestination(for: Page.self) { PageView(page: $0) }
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
        case .lyrics: LyricsSheet()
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

/// Il menu laterale: una lastra di vetro che entra da sinistra.
private struct Drawer: View {
    @Environment(\.colors) private var colors
    @Environment(Nav.self) private var nav
    @State private var pull: CGFloat = 0

    var body: some View {
        ZStack(alignment: .leading) {
            if nav.drawer {
                Color.black.opacity(0.35).ignoresSafeArea().onTapGesture(perform: close).transition(.opacity)
                    .accessibilityLabel(tr("Close"))
                    .accessibilityAddTraits(.isButton)
                panel
                    .frame(width: 304)
                    .glass(colors.surface.opacity(0.55), touch: false, in: .rect(cornerRadius: Radius.sheet))
                    .padding(8)
                    .offset(x: min(0, pull))
                    .gesture(DragGesture().onChanged { pull = $0.translation.width }.onEnded { move in
                        if move.predictedEndTranslation.width < -120 { close() }
                        withAnimation(.snappy) { pull = 0 }
                    })
                    .transition(.move(edge: .leading))
            }
        }
        .animation(.spring(duration: 0.38, bounce: 0.12), value: nav.drawer)
    }

    private func close() { nav.drawer = false }

    private var panel: some View {
        VStack(spacing: 0) {
            Button { nav.drawer = false; nav.sheet = .dialog(.account) } label: {
                VStack(alignment: .leading, spacing: 10) {
                    AccountFace(size: 64)
                    Image("logo").renderingMode(.template).resizable().scaledToFit().frame(height: 20).foregroundStyle(colors.onSurface)
                    Text(who).font(.system(size: 13)).foregroundStyle(colors.onSurfaceVariant)
                }
                .padding(20)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(LinearGradient(colors: [colors.primaryContainer.opacity(0.55), .clear], startPoint: .top, endPoint: .bottom))
                .contentShape(.rect)
            }
            .buttonStyle(.plain)
            ScrollView {
                VStack(alignment: .leading, spacing: 2) {
                    ForEach(K.spots.groups, id: \.title) { group in
                        Text(group.title).font(.system(size: 12, weight: .semibold)).foregroundStyle(colors.primary).padding(.leading, 16).padding(.top, 14).padding(.bottom, 4)
                        ForEach(group.rows, id: \.id) { row($0) }
                    }
                }
                .padding(.horizontal, 10)
                .padding(.bottom, 12)
            }
            HStack {
                Text("Kalulu \(K.nav.version) · open source").font(.system(size: 12)).foregroundStyle(colors.onSurfaceVariant)
                Spacer()
                RoundButton(tr("Edit"), icon: "pencil", size: 38) { nav.open(.prefs("spots")) }
            }
            .padding(14)
        }
        .clipShape(.rect(cornerRadius: Radius.sheet))
    }

    private var who: String {
        let names = [K.accounts.google, K.accounts.spotify].filter { !$0.isEmpty }
        return names.isEmpty ? tr("Sign in with your accounts") : names.joined(separator: " · ")
    }

    private func row(_ spot: K.Spot) -> some View {
        let top = nav.paths[nav.tab]?.isEmpty ?? true
        let here = top && (spot.id == "home" && nav.tab == .home || spot.id == "search" && nav.tab == .search || spot.id == "library" && nav.tab == .library)
        return Button { nav.visit(spot.id) } label: {
            HStack(spacing: 14) {
                Image(systemName: SpotIcon.name(spot.id)).font(.system(size: 17)).frame(width: 26)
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

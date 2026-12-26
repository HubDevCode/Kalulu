import SwiftUI

/// La barra in basso, il mini lettore e ciò che ci si apre sopra. Barra, campo di ricerca e mini lettore sono quelli
/// di iOS 26: il vetro, lo stringersi scorrendo e il fondersi tra loro li fa il sistema.
struct Root: View {
    @Environment(\.colors) private var colors
    @Environment(\.colorScheme) private var scheme
    @Environment(Look.self) private var look
    @Environment(Nav.self) private var nav
    @Environment(Player.self) private var player
    @Environment(Prefs.self) private var prefs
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
                .sheet(item: $nav.sheet) { SheetView(sheet: $0) }
                .overlay(alignment: .top) { Message() }
        }
        .sheet(item: Binding { open ? nil : nav.sheet } set: { if !open { nav.sheet = $0 } }) { SheetView(sheet: $0) }
        .modifier(Covers3(nav: nav))
        .onChange(of: open) { nav.player = open }
        .onChange(of: nav.player) { open = nav.player }
        .onChange(of: scheme, initial: true) { look.system(isLight: scheme == .light) }
        .task(id: player.song) { await look.follow(player.song) }
        .sensoryFeedback(.selection, trigger: nav.tab)
    }
}

/// Le pagine che coprono tutto.
private struct Covers3: ViewModifier {
    @Bindable var nav: Nav

    func body(content: Content) -> some View {
        content
            .background { Color.clear.fullScreenCover(isPresented: $nav.visualizer) { VisualizerPage() } }
            .background { Color.clear.fullScreenCover(isPresented: $nav.story) { StoryPage() } }
            .background { Color.clear.fullScreenCover(isPresented: $nav.setup) { SetupPage() } }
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
        case let .show(item): ShowPage(show: item)
        case .radio: RadioPage()
        case .podcasts: PodcastsPage()
        case .equalizer: EqualizerPage()
        case .dj: MixerPage()
        case .history: HistoryPage()
        case .together: TogetherPage()
        case .stats: StatsPage()
        case .downloads: DownloadsPage()
        case .local: LocalPage()
        case .settings: SettingsPage()
        case let .prefs(id): PrefsPage(id: id)
        }
    }
}

struct SheetView: View {
    let sheet: Sheet

    var body: some View {
        switch sheet {
        case .queue: QueueSheet()
        case .lyrics: LyricsSheet()
        case .lyricsTools: LyricsTools()
        case .devices: DevicesSheet()
        case .sleep: SleepSheet()
        case .tempo: TempoSheet()
        case .account: AccountSheet()
        case .newPlaylist: NewPlaylistSheet()
        case .importing: ImportSheet()
        case .nickname: NicknameSheet()
        case let .addTo(song): AddToSheet(song: song)
        case let .share(song): ShareSheet(song: song)
        case let .details(song): DetailsSheet(song: song)
        }
    }
}

/// Due parole in una goccia di vetro, in alto.
private struct Message: View {
    @Environment(\.colors) private var colors
    @Environment(Nav.self) private var nav

    var body: some View {
        if let text = nav.message {
            Text(text)
                .font(.system(size: 14, weight: .semibold))
                .foregroundStyle(colors.onSurface)
                .padding(.horizontal, 20)
                .frame(minHeight: 44)
                .glass(touch: false)
                .padding(.top, 8)
                .transition(.move(edge: .top).combined(with: .opacity))
                .accessibilityAddTraits(.updatesFrequently)
        }
    }
}

/// Il menu laterale: una lastra di vetro che entra da sinistra.
private struct Drawer: View {
    @Environment(\.colors) private var colors
    @Environment(Nav.self) private var nav
    @Environment(Prefs.self) private var prefs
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
            Button { nav.drawer = false; nav.sheet = .account } label: {
                VStack(alignment: .leading, spacing: 10) {
                    Bunny(ink: colors.onPrimaryContainer, still: true).frame(width: 64).glass(colors.primaryContainer, in: Circle())
                    Image("logo").renderingMode(.template).resizable().scaledToFit().frame(height: 20).foregroundStyle(colors.onSurface)
                    Text(tr("Sign in with your accounts")).font(.system(size: 13)).foregroundStyle(colors.onSurfaceVariant)
                }
                .padding(20)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(LinearGradient(colors: [colors.primaryContainer.opacity(0.55), .clear], startPoint: .top, endPoint: .bottom))
                .contentShape(.rect)
            }
            .buttonStyle(.plain)
            ScrollView {
                VStack(alignment: .leading, spacing: 2) {
                    ForEach(Spot.groups.indices, id: \.self) { i in
                        let group = Spot.groups[i]
                        let shown = group.spots.filter { prefs.shows($0) }
                        if !shown.isEmpty {
                            Text(group.title).font(.system(size: 12, weight: .semibold)).foregroundStyle(colors.primary).padding(.leading, 16).padding(.top, 14).padding(.bottom, 4)
                            ForEach(shown) { row($0) }
                        }
                    }
                }
                .padding(.horizontal, 10)
                .padding(.bottom, 12)
            }
            HStack {
                Text("Kalulu 3.2.0 · open source").font(.system(size: 12)).foregroundStyle(colors.onSurfaceVariant)
                Spacer()
                RoundButton(tr("Edit"), icon: "pencil", size: 38) { nav.open(.prefs("spots")) }
            }
            .padding(14)
        }
        .clipShape(.rect(cornerRadius: Radius.sheet))
    }

    private func row(_ spot: Spot) -> some View {
        let here = spot == .home && nav.tab == .home || spot == .search && nav.tab == .search || spot == .library && nav.tab == .library
        return Button { nav.go(spot) } label: {
            HStack(spacing: 14) {
                Image(systemName: spot.icon).font(.system(size: 17)).frame(width: 26)
                Text(spot.title).font(.system(size: 15, weight: here ? .bold : .medium))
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

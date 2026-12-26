import SwiftUI

@main
struct KaluluApp: App {
    @State private var prefs: Prefs
    @State private var look: Look
    @State private var nav: Nav
    @State private var player: Player
    @State private var library: Library
    @State private var started = false

    init() {
        let (prefs, engine, nav) = (Prefs(), DemoEngine(), Nav())
        let look = Look(prefs: prefs)
        let player = Player(engine: engine, prefs: prefs)
        let library = Library(engine: engine)
        player.say = { nav.say($0) }
        library.say = { nav.say($0) }
        library.setLoading(DemoEngine.loading, ready: Array(DemoEngine.songs[..<6]))
        player.restore(DemoEngine.songs, progress: 0.38)
        prefs.changed = { id in
            if ["mode", "material-you", "dynamic", "seed", "palette"].contains(id) { look.refresh() }
        }
        nav.tab = [Tabs.home, .search, .library][min(2, prefs.pick("first-page"))]
        _prefs = State(initialValue: prefs)
        _look = State(initialValue: look)
        _nav = State(initialValue: nav)
        _player = State(initialValue: player)
        _library = State(initialValue: library)
    }

    var body: some Scene {
        WindowGroup {
            ZStack {
                Root()
                if !started { Splash().transition(.opacity.combined(with: .scale(scale: 1.1))).zIndex(1) }
            }
            .environment(prefs)
            .environment(look)
            .environment(nav)
            .environment(player)
            .environment(library)
            .environment(\.colors, look.palette)
            .tint(look.palette.primary)
            .preferredColorScheme(look.scheme)
            .task {
                let since = Date.now
                await library.load()
                // La storia del coniglio dura così: tagliarla a metà si vedrebbe.
                try? await Task.sleep(for: .seconds(max(0, 2.7 - Date.now.timeIntervalSince(since))))
                withAnimation(.easeInOut(duration: 0.45)) { started = true }
                if !prefs.flag("setup-done") { nav.setup = true }
            }
        }
    }
}

/// Il coniglio che saluta mentre Kalulu si prepara.
private struct Splash: View {
    @Environment(\.colors) private var colors

    var body: some View {
        ZStack {
            LinearGradient(colors: [colors.glow, colors.surface], startPoint: .top, endPoint: .bottom).ignoresSafeArea()
            VStack(spacing: 24) {
                Greeting(ink: colors.primary).frame(width: 300)
                Image("logo").renderingMode(.template).resizable().scaledToFit().frame(height: 28).foregroundStyle(colors.onSurface)
            }
        }
        .accessibilityElement()
        .accessibilityLabel("Kalulu")
    }
}

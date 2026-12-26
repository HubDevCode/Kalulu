import SwiftUI

/// Le pagine a cui si arriva scorrendo dentro a una scheda.
enum Page: Hashable {
    case collection(Song)
    case radio, podcasts, equalizer, dj, history, together, stats, downloads, local
    case settings, prefs(String)
    case show(Song)
}

/// Le finestre che salgono dal basso.
enum Sheet: Identifiable, Hashable {
    case queue, lyrics, lyricsTools, devices, sleep, tempo, account, newPlaylist, importing, nickname
    case addTo(Song), share(Song), details(Song)

    var id: Self { self }
}

enum Tabs: Hashable { case home, library, search }

/// Le voci del menu laterale e delle icone in alto, coi nomi di `spots.rs`.
enum Spot: String, CaseIterable, Identifiable {
    case home, search, radio, podcasts, queue, dj, equalizer, history, together, stats, library, downloads, local, sleep, devices, visualizer
    case importing = "import"
    case settings, services

    var id: Self { self }

    static let groups: [(title: String, spots: [Spot])] = [
        (tr("Discover"), [.home, .search, .radio, .podcasts]),
        (tr("Your music"), [.queue, .dj, .equalizer, .history, .together, .stats]),
        (tr("Library"), [.library, .downloads, .local]),
        (tr("Tools"), [.sleep, .devices, .visualizer, .importing]),
        ("Kalulu", [.settings, .services]),
    ]

    var title: String {
        switch self {
        case .home: tr("Home")
        case .search: tr("Search")
        case .radio: tr("Radio")
        case .podcasts: tr("Podcasts")
        case .queue: tr("Queue")
        case .dj: "DJ Mixer"
        case .equalizer: tr("Equalizer")
        case .history: tr("History")
        case .together: tr("Listen together")
        case .stats: tr("Your listening")
        case .library: tr("Playlists and albums")
        case .downloads: tr("Downloaded")
        case .local: tr("On this phone")
        case .sleep: tr("Sleep timer")
        case .devices: tr("Devices")
        case .visualizer: "Visualizer"
        case .importing: tr("Import playlists")
        case .settings: tr("Settings")
        case .services: tr("Connected services")
        }
    }

    var icon: String {
        switch self {
        case .home: "house.fill"
        case .search: "magnifyingglass"
        case .radio: "dot.radiowaves.left.and.right"
        case .podcasts: "mic.fill"
        case .queue: "list.bullet"
        case .dj: "headphones"
        case .equalizer: "slider.vertical.3"
        case .history: "clock.arrow.circlepath"
        case .together: "person.2.fill"
        case .stats: "chart.bar.fill"
        case .library: "square.stack.fill"
        case .downloads: "arrow.down.circle.fill"
        case .local: "iphone"
        case .sleep: "moon.fill"
        case .devices: "airplayaudio"
        case .visualizer: "waveform"
        case .importing: "square.and.arrow.down"
        case .settings: "gearshape.fill"
        case .services: "link"
        }
    }
}

/// Dove si è e che cosa è aperto.
@Observable @MainActor
final class Nav {
    var tab = Tabs.home
    var paths: [Tabs: [Page]] = [:]
    var sheet: Sheet?
    var drawer = false
    var player = false
    var visualizer = false
    var story = false
    var setup = false
    private(set) var message: String?
    private var saying: Task<Void, Never>?

    /// Apre una pagina nella scheda in cui si è, chiudendo ciò che le sta sopra.
    func open(_ page: Page) {
        (sheet, drawer, player) = (nil, false, false)
        // Nella ricerca la barra è occupata dal campo: si apre lì lo stesso, è una pila come le altre.
        if paths[tab]?.last != page { paths[tab, default: []].append(page) }
    }

    func go(_ spot: Spot) {
        drawer = false
        switch spot {
        case .home: show(.home)
        case .search: show(.search)
        case .library: show(.library)
        case .radio: open(.radio)
        case .podcasts: open(.podcasts)
        case .dj: open(.dj)
        case .equalizer: open(.equalizer)
        case .history: open(.history)
        case .together: open(.together)
        case .stats: open(.stats)
        case .downloads: open(.downloads)
        case .local: open(.local)
        case .settings: open(.settings)
        case .services: open(.prefs("services"))
        case .queue: sheet = .queue
        case .sleep: sheet = .sleep
        case .devices: sheet = .devices
        case .importing: sheet = .importing
        case .visualizer: visualizer = true
        }
    }

    func show(_ tab: Tabs) {
        (sheet, drawer, player) = (nil, false, false)
        paths[tab] = []
        self.tab = tab
    }

    /// Due parole in alto, per un attimo.
    func say(_ text: String) {
        saying?.cancel()
        withAnimation(.snappy) { message = text }
        saying = Task {
            try? await Task.sleep(for: .seconds(2.4))
            guard !Task.isCancelled else { return }
            withAnimation(.snappy) { message = nil }
        }
    }
}

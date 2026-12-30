import SwiftUI

/// Le pagine a cui si arriva scorrendo dentro a una scheda.
enum Page: Hashable {
    case collection(Song)
    case podcasts, equalizer, dj, history, together, stats, downloads, imports
    case settings, prefs(String)
}

/// Le finestre che salgono dal basso. Quelle del motore (`K.nav.dialog`) sono tutte `dialog`.
enum Sheet: Identifiable, Hashable {
    case menu, queue, lyrics, lyricsTools, newPlaylist, recognized
    case dialog(K.Dialog)

    var id: Self { self }
}

enum Tabs: Hashable { case home, library, search }

/// Le icone di iOS per i posti di `spots.slint`.
enum SpotIcon {
    static func name(_ id: String) -> String {
        switch id {
        case "home": "house.fill"
        case "search": "magnifyingglass"
        case "radio": "dot.radiowaves.left.and.right"
        case "podcasts": "mic.fill"
        case "queue": "list.bullet"
        case "dj": "headphones"
        case "equalizer": "slider.vertical.3"
        case "history": "clock.arrow.circlepath"
        case "together": "person.2.fill"
        case "stats": "chart.bar.fill"
        case "library": "square.stack.fill"
        case "downloads": "arrow.down.circle.fill"
        case "local": "iphone"
        case "sleep": "moon.fill"
        case "devices": "airplayaudio"
        case "visualizer": "waveform"
        case "import": "square.and.arrow.down"
        case "services": "link"
        default: "gearshape.fill"
        }
    }
}

/// Dove si è e che cosa è aperto. Il motore tiene una pagina sola, qui c'è una pila per scheda: chi compare glielo
/// dice (`arrived`), e se cambia pagina lui (dal menu, da un collegamento) la si apre (`follow`).
@Observable @MainActor
final class Nav {
    var tab = Tabs.home
    var paths: [Tabs: [Page]] = [:]
    var sheet: Sheet?
    var drawer = false
    /// Il lettore a tutto schermo.
    var player = false
    @ObservationIgnored private var asked: [(place: String, at: Date)] = []

    /// Apre una pagina nella scheda in cui si è, chiudendo ciò che le sta sopra.
    func open(_ page: Page) {
        closeAll()
        if paths[tab]?.last != page { paths[tab, default: []].append(page) }
    }

    /// Tocca una casella: un brano suona, una raccolta si apre.
    func tap(_ song: Song) {
        if song.kind == .song { K.nav.show(song.item) } else { open(.collection(song)) }
    }

    func show(_ tab: Tabs) {
        closeAll()
        paths[tab] = []
        self.tab = tab
    }

    private func closeAll() { (sheet, drawer, player) = (nil, false, false) }

    /// Una voce del menu laterale o un'icona in alto.
    func visit(_ id: String) {
        drawer = false
        switch id {
        case "home": show(.home)
        case "search": show(.search)
        case "library": show(.library)
        case "podcasts": open(.podcasts)
        case "dj": open(.dj)
        case "equalizer": open(.equalizer)
        case "history": open(.history)
        case "together": open(.together)
        case "stats": open(.stats)
        case "downloads": open(.downloads)
        case "settings": open(.settings)
        case "services": open(.prefs("services"))
        case "radio": open(.collection(Song(K.Song(title: tr("Radio"), artist: tr("A station for every moment"), tint: 0x7A5AF0, shade: 0x1D1040, id: "radio"), .playlist)))
        case "local": open(.collection(Song(K.Song(title: tr("Music on your") + " " + K.look.here, tint: 0x7A5AF0, shade: 0x1D1040, id: "local"), .playlist)))
        case "queue": sheet = .queue
        case "sleep": sheet = .dialog(.sleep)
        case "devices": sheet = .dialog(.devices)
        case "import": K.imports.open()
        case "visualizer": K.show.setFull(true)
        default: break
        }
    }

    // MARK: Insieme al motore

    private static func place(_ page: K.Page, _ item: K.Item) -> String { page == .collection ? "collection " + item.song.id : page.rawValue }

    private func ask(_ place: String) {
        asked.removeAll { $0.at.timeIntervalSinceNow < -8 }
        asked.append((place, .now))
    }

    /// La pagina è comparsa: il motore si mette lì anche lui.
    func arrived(_ page: K.Page) {
        guard K.nav.page != page else { return }
        ask(page.rawValue)
        K.nav.go(page)
    }

    func arrived(at song: Song) {
        guard K.nav.page != .collection || K.nav.item.song.id != song.id else { return }
        ask("collection " + song.id)
        K.nav.show(song.item)
    }

    /// Il motore ha cambiato pagina. Se è una che gli si era chiesta non c'è niente da fare.
    func follow() {
        let (page, item) = (K.nav.page, K.nav.item)
        let place = Self.place(page, item)
        asked.removeAll { $0.at.timeIntervalSinceNow < -8 }
        guard !asked.contains(where: { $0.place == place }) else { return }
        switch page {
        case .home: if tab != .home || paths[.home]?.isEmpty == false { show(.home) }
        case .library: if tab != .library || paths[.library]?.isEmpty == false { show(.library) }
        case .search: if tab != .search || paths[.search]?.isEmpty == false { show(.search) }
        case .queue: sheet = .queue
        case .collection:
            guard !item.song.id.isEmpty else { return }
            if case let .collection(top)? = paths[tab]?.last, top.id == item.song.id { return }
            open(.collection(Song(item)))
        case .dj: open(.dj)
        case .equalizer: open(.equalizer)
        case .podcasts: open(.podcasts)
        case .stats: open(.stats)
        case .together: open(.together)
        case .downloads: open(.downloads)
        case .history: open(.history)
        case .imports: open(.imports)
        }
    }

    /// Le impostazioni comparse, chiamate con `find` se si cerca una riga.
    func arrived(prefs id: String, spot: String? = nil) {
        ask("prefs " + id)
        if let spot { K.prefs.find(spot) } else { K.prefs.show(id) }
    }

    func follow(prefs id: String) {
        let page = id.isEmpty ? Page.settings : .prefs(id)
        guard paths[tab]?.last != page, !asked.contains(where: { $0.place == "prefs " + id && $0.at.timeIntervalSinceNow > -2 }) else { return }
        open(page)
    }

    /// Una voce del menu di un brano: alcune aprono finestre nostre, le altre le fa il motore.
    func act(_ action: K.Action) {
        sheet = nil
        K.nav.menu = false
        switch action {
        case .add: K.nav.dialog = .playlist
        case .rename: K.nav.dialog = .rename
        case .tempo: K.nav.dialog = .tempo
        case .sleep: K.nav.dialog = .sleep
        case .visualizer: K.show.setFull(true)
        case .equalizer: open(.equalizer)
        case .together: open(.together)
        default: K.nav.act(action)
        }
    }
}

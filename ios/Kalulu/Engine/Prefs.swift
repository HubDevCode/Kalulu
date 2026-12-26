import SwiftUI

/// Le scelte di chi usa l'app. Hanno gli stessi nomi delle impostazioni di Android e computer, così le copie di
/// riserva potranno passare da uno all'altro.
@Observable
final class Prefs {
    /// Quanto vale ciò che non è stato toccato: sì e no sono 1 e 0, le scelte il posto nell'elenco.
    static let initial: [String: Double] = [
        "mode": 2, "material-you": 1, "dynamic": 1, "rounder": 0, "seed": 0, "palette": 0, "long-titles": 0, "columns": 0,
        "first-page": 0, "swipe-cover": 1, "swipe": 73, "cover": 1, "cover-zoom": 1, "cast-button": 1, "square-play": 0, "mono": 0,
        "backdrop": 2, "show-style": 0, "show-palette": 0, "slider": 0, "thickness": 4,
        "mini-kind": 0, "mini-cookie": 1, "mini-spin": 1, "mini-ring": 0, "mini-tap": 0, "mini-key-previous": 1, "mini-key-play": 1,
        "mini-key-next": 1, "mini-key-like": 0, "canvas": 1, "covers": 1, "cover-size": 1, "canvas-height": 0, "artist-images": 1,
        "artist-videos": 1, "videos": 1, "video-height": 0,
        "quality": 1, "sponsor": 1, "sponsor-music": 0, "skip-silence": 0, "keep-paused": 0, "skip-error": 1, "podcast-skip": 1,
        "varispeed": 0, "speed": 1, "pitch": 0, "loudness": 1, "level": 1, "mix": 1, "crossfade": 6, "gapless": 1,
        "restore-queue": 1, "resume": 0, "keep-shuffle": 0, "no-duplicates": 0, "autoplay": 1, "classic": 0, "remember-order": 1,
        "download-likes": 0, "download-saved": 0, "bluetooth": 0, "pause-on-mute": 0, "awake": 2,
        "prefer-words": 1, "offset": 0, "tap-seek": 1, "auto-scroll": 1, "line-shown": 1, "line-above": 0, "lyrics-label": 1,
        "ink": 0, "effect": 0, "size": 36, "echo": 0, "spacing": 1.3, "blur": 1, "brighter": 0, "align": 1, "sides": 1,
        "translate": 1, "language": 0, "engine": 0, "romanize": 0, "syllables": 0, "captions": 1, "retime": 1,
        "hide-explicit": 0, "explicit-only": 0, "hide-ai": 0, "hide-videos": 0, "hide-other": 0, "hide-short": 0, "shortest": 30,
        "hide-podcasts": 0, "song-link": 0, "show-liked": 1, "show-downloaded": 1, "show-top": 1, "show-cached": 1, "show-uploaded": 1,
        "content-language": 0, "content-country": 0,
        "pause-history": 0, "history-seconds": 30, "report": 1, "pause-searches": 0, "hide-searches": 0,
        "audio-cache": 3, "image-cache": 1, "film-cache": 1, "auto-backup": 2,
        "spotify-home": 1, "spotify-only": 0, "from-listening": 1, "push-likes": 0, "pull-likes": 0, "youtube-likes": 1,
        "discord-on": 0, "discord-artist": 1, "lastfm-on": 0, "listenbrainz-on": 0, "now-playing": 1, "scrobble-at": 50,
        "netease-on": 0, "qq-on": 0, "connect-on": 1, "remote-on": 0, "together-on": 1, "together-approve": 1, "together-wishes": 1,
        "equalizer": 1, "eq-preset": 10, "app-icon": 0, "recap": 1, "setup-done": 0, "library-grid": 1, "library-sort": 0, "library-reverse": 0,
        "finish-song": 1, "fade-out": 1,
    ]

    /// Che cosa c'è nel menu laterale se non si tocca niente.
    static let hiddenSpots: Set = ["stats", "sleep", "devices", "visualizer", "import", "settings", "services"]

    private var numbers: [String: Double]
    private var texts: [String: String]
    /// Chiamata quando cambia qualcosa.
    @ObservationIgnored var changed: ((String) -> Void)?

    init() {
        let store = UserDefaults.standard
        numbers = store.dictionary(forKey: "numbers") as? [String: Double] ?? [:]
        texts = store.dictionary(forKey: "texts") as? [String: String] ?? [:]
    }

    func number(_ id: String) -> Double { numbers[id] ?? Self.initial[id] ?? 0 }
    func pick(_ id: String) -> Int { Int(number(id)) }
    func flag(_ id: String) -> Bool { number(id) != 0 }
    func text(_ id: String, _ initial: String = "") -> String { texts[id] ?? initial }

    func set(_ id: String, _ value: Double) {
        guard number(id) != value else { return }
        numbers[id] = value
        UserDefaults.standard.set(numbers, forKey: "numbers")
        changed?(id)
    }

    func set(_ id: String, text: String) {
        texts[id] = text
        UserDefaults.standard.set(texts, forKey: "texts")
        changed?(id)
    }

    // Le stesse, da legare a un comando di SwiftUI.
    func value(_ id: String) -> Binding<Double> { Binding { self.number(id) } set: { self.set(id, $0) } }
    func choice(_ id: String) -> Binding<Int> { Binding { self.pick(id) } set: { self.set(id, Double($0)) } }
    func isOn(_ id: String) -> Binding<Bool> { Binding { self.flag(id) } set: { self.set(id, $0 ? 1 : 0) } }
    func typed(_ id: String, _ initial: String = "") -> Binding<String> { Binding { self.text(id, initial) } set: { self.set(id, text: $0) } }

    func shows(_ spot: Spot) -> Bool { (numbers["spot:" + spot.rawValue] ?? (Self.hiddenSpots.contains(spot.rawValue) ? 0 : 1)) != 0 }
    func isShown(_ spot: Spot) -> Binding<Bool> { Binding { self.shows(spot) } set: { self.set("spot:" + spot.rawValue, $0 ? 1 : 0) } }

    /// Le icone in alto nella Home, al massimo tre.
    var topIcons: [Spot] { text("top-icons", "stats,history").split(separator: ",").compactMap { Spot(rawValue: String($0)) } }

    /// Mette un'icona in un posto; la stessa non sta in due posti.
    func place(_ spot: Spot?, at: Int) {
        var icons: [Spot?] = topIcons
        while icons.count < 3 { icons.append(nil) }
        if let spot, let old = icons.firstIndex(of: spot) {
            icons.swapAt(old, at)
        } else {
            icons[at] = spot
        }
        set("top-icons", text: icons.compactMap { $0?.rawValue }.joined(separator: ","))
    }
}

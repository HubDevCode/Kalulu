import Foundation

/// Gli stessi dati inventati di `demo.rs`: servono a vedere la grafica finché non c'è il motore. Non esce alcun suono.
final class DemoEngine: Engine {
    var ended: (@MainActor () -> Void)?
    private var running: Task<Void, Never>?
    private var song: Song?
    private var speed = 1.0
    private var base = 0.0
    private var since = Date.now

    static let songs: [Song] = {
        let all: [(String, String, String, UInt32, UInt32)] = [
            (tr("Midnight Lights"), "Vera Nova", tr("Maps"), 0xD9583A, 0x3A1420),
            (tr("Slow Waves"), "Marea", tr("Low Tide"), 0x2F8FB5, 0x10263F),
            ("Neon", "Quartiere 9", tr("Line 9"), 0x9B4DE0, 0x1D1040),
            (tr("Out of Season"), "Alba Conti", tr("Out of Season"), 0xD8A13A, 0x4A2A10),
            (tr("Glass"), "I Satelliti", tr("Orbits"), 0x3AA77A, 0x0F2E2A),
            (tr("Run Softly"), "Leo Brando", tr("On the Run"), 0xD6457A, 0x36102E),
            (tr("August Rain"), "Marea", tr("August"), 0x5B78D6, 0x151D45),
            (tr("Last Train"), "Quartiere 9", tr("Line 9"), 0xC9C14A, 0x36350F),
            (tr("No Map"), "Vera Nova", tr("Maps"), 0xE07B4A, 0x40190F),
            (tr("Cobalt Blue"), "Nadir", "", 0x3557D1, 0x0D1238),
            (tr("Breathe"), "Alba Conti", tr("Breath"), 0x58B89A, 0x12352F),
            (tr("Sunday"), "I Satelliti", tr("Sunday"), 0xB85AC4, 0x2F1238),
        ]
        return all.enumerated().map { i, s in
            Song(id: "demo\(i)", title: s.0, artist: s.1, album: s.2, tint: s.3, shade: s.4,
                 // Il primo ha foto vere, per provare copertina e Canvas.
                 asset: i == 0 ? "prova-copertina" : nil, filmAsset: i == 0 ? "prova-canvas" : nil,
                 seconds: i == 0 ? 164 : 180 + Double(i * 37 % 70))
        }
    }()

    static let collections: [Song] = [
        own("liked", tr("Liked songs"), tr("Playlist · 264 songs")),
        own("downloaded", tr("Downloaded"), tr("Playlist · 87 songs")),
        own("top100", tr("My top 100"), tr("Playlist")),
        own("cached", tr("Cache"), tr("Playlist")),
        own("uploaded", tr("Uploaded"), tr("Playlist")),
    ]

    static let loading = [
        Loading(song: songs[7], progress: 0.6),
        Loading(song: songs[8], progress: 0, failed: tr("No connection")),
    ]

    private static func own(_ name: String, _ title: String, _ note: String) -> Song {
        Song(id: "own:" + name, title: title, artist: note, kind: .playlist, asset: "library_cover_" + name)
    }

    private static func item(_ kind: Kind, _ at: Int, _ title: String, _ note: String) -> Song {
        let song = songs[at]
        if kind == .song { return song }
        return Song(id: kind == .artist ? title : "\(kind.rawValue):\(title)", title: title, artist: note, kind: kind, tint: song.tint, shade: song.shade)
    }

    // MARK: Suono, che qui è solo un orologio

    func play(_ song: Song, at seconds: Double) {
        (self.song, base, since) = (song, seconds, .now)
        wait()
    }

    func pause() { running?.cancel() }

    func seek(to seconds: Double) {
        (base, since) = (seconds, .now)
        if let running, !running.isCancelled { wait() }
    }

    func bend(speed: Double, pitch: Double) {
        base += Date.now.timeIntervalSince(since) * self.speed
        (self.speed, since) = (speed, .now)
        if let running, !running.isCancelled { wait() }
    }

    func equalize(_ gains: [Double]) {}

    private func wait() {
        running?.cancel()
        guard let song else { return }
        let left = max(0, song.seconds - base) / speed
        running = Task { [weak self] in
            try? await Task.sleep(for: .seconds(left))
            guard !Task.isCancelled else { return }
            await self?.ended?()
        }
    }

    // MARK: Pagine

    func home() async -> [Shelf] {
        let songs = Self.songs
        let recent = [
            Self.item(.album, 4, tr("Orbits"), "I Satelliti"), Self.item(.artist, 0, "Vera Nova", tr("Artist")),
            Self.item(.playlist, 6, tr("Night Drive"), tr("Playlist · 42 songs")), songs[5],
            Self.item(.artist, 2, "Quartiere 9", tr("Artist")), Self.item(.album, 10, tr("Breath"), "Alba Conti"),
            Self.item(.playlist, 8, tr("On the go"), tr("Playlist · 18 songs")), songs[7], songs[9],
        ]
        let news = [
            Self.item(.playlist, 9, tr("New release mix"), tr("For you")), Self.item(.album, 1, tr("Low Tide"), "Marea"),
            Self.item(.album, 3, tr("Out of Season"), "Alba Conti"), Self.item(.album, 11, tr("Sunday"), tr("I Satelliti · Single")),
            Self.item(.album, 7, tr("Line 9"), "Quartiere 9 · EP"), Self.item(.album, 5, tr("On the Run"), "Leo Brando"),
            Self.item(.album, 6, tr("August"), "Marea"), Self.item(.album, 8, tr("Maps"), "Vera Nova"),
        ]
        var seen = Set<String>()
        let dial = (await library() + recent).filter { seen.insert($0.id).inserted }
        return [
            Shelf(id: "speed_dial", title: tr("Quick access"), style: .dial, items: dial),
            Shelf(id: "keep_listening", title: tr("Keep listening"), style: .carousel, items: recent),
            Shelf(id: "quick_picks", title: tr("Quick picks"), style: .songs, items: songs),
            Shelf(id: "new_releases", title: tr("New releases"), style: .carousel, items: news),
            Shelf(id: "similar", label: tr("Similar to"), title: "Vera Nova", style: .carousel, items: news.reversed(), portrait: Self.item(.artist, 0, "Vera Nova", tr("Artist"))),
            Shelf(id: "moods", title: tr("Moods and genres"), style: .moods, items: await genres()),
        ]
    }

    func genres() async -> [Song] {
        [(2, "Pop"), (7, "Indie"), (9, "Hip hop"), (0, "Rock"), (4, "Relax"), (5, tr("Party")), (3, "Jazz"), (1, tr("Charts"))]
            .map { Self.item(.playlist, $0.0, $0.1, "") }
    }

    func suggestions(_ text: String) async -> [String] {
        let words = Self.songs.flatMap { [$0.title, $0.artist] } + ["Orbits", "Night Drive"]
        return Array(Set(words.filter { $0.localizedStandardContains(text) })).sorted().prefix(5).map { $0 }
    }

    func search(_ text: String, kind: Kind?) async -> [Song] {
        let all = Self.songs + (await library()).filter { $0.asset == nil } + (await podcasts()).shows
        return all.filter { (kind == nil || $0.kind == kind) && ($0.title + " " + $0.artist).localizedStandardContains(text) }
    }

    func library() async -> [Song] {
        Self.collections + [
            Self.item(.album, 4, tr("Orbits"), "Album · I Satelliti"), Self.item(.playlist, 6, tr("Night Drive"), tr("Playlist · 42 songs")),
            Self.item(.artist, 0, "Vera Nova", tr("Artist")), Self.item(.album, 1, tr("Low Tide"), "Album · Marea"),
            Self.item(.playlist, 8, tr("Running"), tr("Playlist · 18 songs")), Self.item(.artist, 2, "Quartiere 9", tr("Artist")),
            Self.item(.album, 3, tr("Out of Season"), "Album · Alba Conti"),
        ]
    }

    func collection(_ item: Song) async -> Contents {
        var songs = Self.songs
        switch item.kind {
        case .artist: songs = songs.filter { $0.artist == item.title } + songs.filter { $0.artist != item.title }.prefix(4)
        case .album: songs = songs.filter { $0.album == item.title } + songs.filter { $0.album != item.title }.prefix(5)
        default: songs.sort { ($0.id + item.id).hashValue < ($1.id + item.id).hashValue }
        }
        let minutes = Int(songs.reduce(0) { $0 + $1.seconds } / 60)
        let related = await home().filter { $0.id == "new_releases" }.map {
            Shelf(id: "related", title: tr("From the same artist"), style: .carousel, items: $0.items)
        }
        return Contents(item: item, note: trf("%@ songs", songs.count) + " · " + trf("%@ min", minutes), songs: songs, related: related)
    }

    func lyrics(_ song: Song) async -> [Verse] {
        let lines = [
            tr("The city slowly lights up"), tr("over rooftops and antennas"), tr("I count my steps along the road"), tr("and the night answers me"),
            tr("Stay for just one more spin"), tr("until the record stops turning"), tr("Midnight Lights"), tr("inside your eyes, inside the sea"),
        ]
        // Il testo si ripete fino in fondo, con una pausa tra una volta e l'altra.
        var (verses, at) = ([Verse](), 0.0)
        while at + 36 < song.seconds {
            verses.append(Verse(id: verses.count, text: "", start: at, end: at + 4, gap: true))
            at += 4
            for (i, text) in lines.enumerated() {
                let parts = text.split(separator: " ")
                let words = parts.enumerated().map { n, word in
                    Word(text: String(word), start: at + Double(n) * 3.6 / Double(parts.count), end: at + Double(n + 1) * 3.6 / Double(parts.count))
                }
                verses.append(Verse(
                    id: verses.count, text: text, start: at, end: at + 3.6, words: words,
                    translation: i == 3 ? "e la notte mi risponde" : "", echo: i == 4 ? tr("(for one more spin)") : ""
                ))
                at += 4
            }
        }
        return verses
    }

    func similar(to song: Song) async -> [Song] { Self.songs.filter { $0.id != song.id }.shuffled() }

    func history() async -> [Day] {
        func day(_ title: String, _ from: Int, _ count: Int, _ when: String) -> Day {
            Day(id: title, rows: (from..<from + count).map { Played(id: $0, song: Self.songs[$0 % 12], when: when) })
        }
        return [day(tr("Today"), 0, 4, tr("2 hours ago")), day(tr("Yesterday"), 4, 3, tr("1 day ago")), day(tr("This week"), 7, 5, tr("3 days ago"))]
    }

    func listening(period: Int) async -> Listening {
        func ranking(_ songs: [Song]) -> [Ranked] {
            songs.enumerated().map { i, song in Ranked(song: song, note: trf("%@ plays", 42 - i * 6), part: 1 - Double(i) * 0.17) }
        }
        let artists = ["Vera Nova", "Marea", "Quartiere 9", "Alba Conti", "I Satelliti"].enumerated().map { Self.item(.artist, $0.offset, $0.element, tr("Artist")) }
        let albums = [(4, tr("Orbits"), "I Satelliti"), (1, tr("Low Tide"), "Marea"), (8, tr("Maps"), "Vera Nova"), (7, tr("Line 9"), "Quartiere 9"), (10, tr("Breath"), "Alba Conti")]
        let shift = Double(period)
        let hours = (0..<24).map { h in abs(sin((Double(h) - 6 + shift) / 5.5)) * (h > 6 ? 1 : 0.15) }
        return Listening(
            time: trf("%@ h %@ min", 9 + period * 29, 20), plays: "\(160 + period * 481)", streak: trf("%@ h %@ min", 2, 5), hour: "18:00",
            days: (0..<(period == 0 ? 7 : 30)).map { 0.2 + 0.8 * abs(sin(Double($0) * 1.7 + shift)) },
            habits: (0..<7).map { d in hours.enumerated().map { h, v in v * (0.4 + 0.6 * abs(sin(Double(d * 3 + h)))) } },
            hours: hours, songs: ranking(Array(Self.songs[0..<5])), artists: ranking(artists),
            albums: ranking(albums.map { Self.item(.album, $0.0, $0.1, $0.2) })
        )
    }

    func podcasts() async -> Shows {
        let about = tr("A chat about the winter sea, the songs born on ferries and the people who wrote them. In the studio with Vera Nova, who plays us two songs never heard before.")
        func episode(_ at: Int, _ title: String, _ stats: String, _ part: Double, _ minutes: Double) -> Episode {
            let look = Self.songs[at]
            return Episode(
                song: Song(id: "episode\(at)", title: title, artist: "Radio Marea", tint: look.tint, shade: look.shade, seconds: minutes * 60),
                about: about, stats: stats, part: part, played: part == 1
            )
        }
        let episodes = [
            episode(1, tr("The winter sea"), tr("12,480 plays • 2 days ago • 1 hour 5 minutes"), 0, 65),
            episode(2, tr("Who writes the songs of the ferries, and why nobody remembers their names"), tr("9,310 plays • Dec 9 • 48 minutes"), 0.42, 48),
            episode(3, tr("A night in the cabin"), tr("15,020 plays • Dec 2 • 52 minutes"), 1, 52),
            episode(4, tr("Voices of the harbor"), tr("7,904 plays • Nov 25 • 1 hour"), 0, 60),
        ]
        let shows = [Self.item(.podcast, 5, "Radio Marea", "Alba Conti"), Self.item(.podcast, 6, tr("Railway Stories"), tr("Line 9")), Self.item(.podcast, 7, tr("Half an Hour of Sky"), "Leo Brando")]
        return Shows(
            lists: [Self.own("podcasts", tr("Podcasts"), tr("Playlist")), Self.own("episodes_for_later", tr("Episodes for later"), tr("Playlist"))],
            shows: shows, channels: [Self.item(.artist, 5, "Alba Conti", tr("Channel")), Self.item(.artist, 6, tr("Line 9"), tr("Channel"))],
            going: [episodes[1]], episodes: episodes
        )
    }

    func decks(_ now: Song, _ next: Song) async -> (Deck, Deck) {
        func deck(_ tempo: String, _ key: String, _ at: Double, _ song: Song, _ chip: UInt32, _ seed: Double) -> Deck {
            let wave = (0..<120).map { i in
                let x = Double(i)
                let edge = min(1, min(x, 119 - x) / 12)
                return min(1, max(0.08, 0.18 + 0.75 * edge * (0.6 + 0.4 * sin(x * 0.7 + seed) * cos(x * 0.13 * seed))))
            }
            let parts: [(Double, Double, Int)] = [(0, 0.08, 0), (0.08, 0.28, 1), (0.28, 0.44, 2), (0.44, 0.6, 1), (0.6, 0.68, 0), (0.68, 0.9, 2), (0.9, 1, 0)]
            return Deck(tempo: tempo, key: key, clock: clock(song.seconds * at), chip: chip, wave: wave, mark: at, sections: parts.map { Deck.Section(from: $0.0, to: $0.1, kind: $0.2) })
        }
        return (deck("124 BPM", "8A · Am", 0.84, now, 0x86A5F2, 1), deck("126 BPM", "9A · Em", 0.07, next, 0xA586F2, 4))
    }

    func devices() async -> [Device] {
        [
            Device(id: "tv", name: tr("Living room TV"), note: "Google Cast", icon: "tv"),
            Device(id: "speaker", name: tr("Kitchen speaker"), note: "AirPlay", icon: "hifispeaker.fill"),
            Device(id: "computer", name: tr("Alba's computer"), note: "Kalulu", icon: "laptopcomputer"),
        ]
    }

    func recognize(humming: Bool, loud: @MainActor @escaping (Double) -> Void, searching: @MainActor @escaping () -> Void) async -> Song? {
        for i in 0..<60 {
            guard (try? await Task.sleep(for: .milliseconds(80))) != nil else { return nil }
            await loud(abs(sin(Double(i) * 0.31) * cos(Double(i) * 0.13)))
        }
        await searching()
        guard (try? await Task.sleep(for: .seconds(2.6))) != nil else { return nil }
        return Self.songs.randomElement()
    }
}

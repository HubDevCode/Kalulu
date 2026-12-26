import SwiftUI

/// Che cosa suona, a che punto e che cosa viene dopo.
@Observable @MainActor
final class Player {
    enum Repeat: Int { case off, all, one }

    @ObservationIgnored let engine: Engine
    @ObservationIgnored private let prefs: Prefs
    @ObservationIgnored var say: (String) -> Void = { _ in }

    private(set) var queue: [Song] = []
    private(set) var index = 0
    private(set) var playing = false
    private(set) var shuffled = false
    var repeating = Repeat.off
    var video = false
    var volume = 0.8
    /// Dove suona la musica; `nil` è questo telefono.
    var device: Device?
    private(set) var verses: [Verse] = []
    private(set) var decks: (Deck, Deck)?

    private var base = 0.0
    private var since = Date.now
    private var order: [Song] = []

    /// Quando la musica si ferma da sola.
    private(set) var sleepAt: Date?
    private(set) var sleepsAfterSong = false
    @ObservationIgnored private var sleeping: Task<Void, Never>?
    @ObservationIgnored private var finding: Task<Void, Never>?

    init(engine: Engine, prefs: Prefs) {
        (self.engine, self.prefs) = (engine, prefs)
        engine.ended = { [weak self] in self?.finished() }
    }

    var song: Song? { queue.indices.contains(index) ? queue[index] : nil }
    var following: Song? { queue.indices.contains(index + 1) ? queue[index + 1] : nil }
    var length: Double { max(1, song?.seconds ?? 1) }
    var speed: Double { prefs.number("speed") }

    /// Il punto del brano in quel momento, in secondi. Chi disegna di continuo passa l'ora del suo fotogramma.
    func position(at date: Date = .now) -> Double {
        min(length, base + (playing ? max(0, date.timeIntervalSince(since)) * speed : 0))
    }

    func progress(at date: Date = .now) -> Double { position(at: date) / length }

    // MARK: Comandi

    func play(_ songs: [Song], at: Int = 0) {
        let songs = songs.filter { $0.kind == .song }
        guard songs.indices.contains(at) else { return }
        (queue, order, index) = (songs, songs, at)
        if shuffled, prefs.flag("keep-shuffle") { mix() } else { shuffled = false }
        start()
    }

    /// Mette in fila senza far partire: all'apertura si ritrova dov'era.
    func restore(_ songs: [Song], progress: Double) {
        (queue, order, index) = (songs, songs, 0)
        base = progress * length
        changed()
    }

    func toggle() {
        guard let song else { return }
        if playing {
            base = position()
            playing = false
            engine.pause()
        } else {
            since = .now
            playing = true
            engine.play(song, at: base)
        }
    }

    func seek(_ seconds: Double) {
        base = min(length, max(0, seconds))
        since = .now
        engine.seek(to: base)
    }

    func skip(_ by: Int) {
        if by < 0, position() > 4 { return seek(0) }
        let to = index + by
        if queue.indices.contains(to) {
            index = to
        } else if repeating == .all, !queue.isEmpty {
            index = to < 0 ? queue.count - 1 : 0
        } else {
            return seek(0)
        }
        start(prefs.flag("keep-paused") ? playing : true)
    }

    func jump(to at: Int) {
        guard queue.indices.contains(at) else { return }
        index = at
        start()
    }

    func next(_ songs: [Song]) {
        insert(songs, at: queue.isEmpty ? 0 : index + 1)
        say(tr("Plays next"))
    }

    func enqueue(_ songs: [Song]) {
        insert(songs, at: queue.count)
        say(tr("Added to queue"))
    }

    func radio(from song: Song) {
        play([song])
        Task { insert(await engine.similar(to: song), at: queue.count) }
    }

    func shuffle() {
        guard let song else { return }
        if shuffled {
            queue = order
            index = order.firstIndex { $0.id == song.id } ?? 0
            shuffled = false
        } else {
            mix()
        }
    }

    func cycleRepeat() { repeating = Repeat(rawValue: (repeating.rawValue + 1) % 3) ?? .off }

    func move(from: IndexSet, to: Int) {
        let now = song?.id
        queue.move(fromOffsets: from, toOffset: to)
        index = queue.firstIndex { $0.id == now } ?? 0
    }

    func remove(at offsets: IndexSet) {
        let now = song?.id
        queue.remove(atOffsets: offsets.filteredIndexSet { $0 != index })
        index = queue.firstIndex { $0.id == now } ?? 0
    }

    func clearQueue() {
        queue = song.map { [$0] } ?? []
        index = 0
    }

    func bend(speed: Double, pitch: Double) {
        base = position()
        since = .now
        prefs.set("speed", speed)
        prefs.set("pitch", pitch)
        engine.bend(speed: speed, pitch: pitch)
    }

    // MARK: Timer

    func sleep(in seconds: Double) {
        wake()
        sleepAt = .now + seconds
        sleeping = Task {
            try? await Task.sleep(for: .seconds(seconds))
            guard !Task.isCancelled else { return }
            sleepAt = nil
            if prefs.flag("finish-song") { sleepsAfterSong = true } else if playing { toggle() }
        }
    }

    func sleepAfterSong() {
        wake()
        sleepsAfterSong = true
    }

    func wake() {
        sleeping?.cancel()
        (sleepAt, sleepsAfterSong) = (nil, false)
    }

    // MARK: Dentro

    private func mix() {
        guard let song else { return }
        queue = [song] + queue.filter { $0.id != song.id }.shuffled()
        index = 0
        shuffled = true
    }

    private func insert(_ songs: [Song], at: Int) {
        var songs = songs.filter { $0.kind == .song && $0.id != song?.id }
        // Nella coda un brano sta una volta sola: è col suo nome che le liste lo riconoscono.
        let new = Set(songs.map(\.id))
        let before = queue[..<min(at, queue.count)].filter { new.contains($0.id) }.count
        let now = song?.id
        queue.removeAll { new.contains($0.id) }
        var seen = Set<String>()
        songs.removeAll { !seen.insert($0.id).inserted }
        queue.insert(contentsOf: songs, at: max(0, min(queue.count, at - before)))
        order = queue
        index = queue.firstIndex { $0.id == now } ?? 0
        if now == nil, !queue.isEmpty { start() }
    }

    private func start(_ sounding: Bool = true) {
        guard let song else { return }
        (base, since, playing) = (0, .now, sounding)
        if sounding { engine.play(song, at: 0) } else { engine.pause() }
        changed()
    }

    private func changed() {
        guard let song else { return }
        finding?.cancel()
        verses = []
        decks = nil
        finding = Task {
            let found = await engine.lyrics(song)
            guard !Task.isCancelled else { return }
            verses = found
            if let following {
                let both = await engine.decks(song, following)
                guard !Task.isCancelled else { return }
                decks = both
            }
        }
    }

    private func finished() {
        if sleepsAfterSong {
            (sleepsAfterSong, playing, base) = (false, false, 0)
            engine.pause()
        } else if repeating == .one {
            seek(0)
        } else if index + 1 < queue.count || repeating == .all {
            skip(1)
        } else {
            (playing, base) = (false, 0)
            engine.pause()
        }
    }
}

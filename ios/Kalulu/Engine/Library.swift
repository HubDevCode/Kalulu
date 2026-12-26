import SwiftUI

/// Le playlist, gli album e ciò che si è messo da parte.
@Observable @MainActor
final class Library {
    @ObservationIgnored private let engine: Engine
    @ObservationIgnored var say: (String) -> Void = { _ in }

    private(set) var shelves: [Shelf] = []
    private(set) var genres: [Song] = []
    private(set) var items: [Song] = []
    private(set) var pinned: [Song] = []
    private(set) var liked: Set<String> = []
    private(set) var downloaded: Set<String> = []
    private(set) var loading: [Loading] = []
    private(set) var recognized: [Song] = []

    init(engine: Engine) { self.engine = engine }

    func load() async {
        async let shelves = engine.home()
        async let genres = engine.genres()
        async let items = engine.library()
        (self.shelves, self.genres, self.items) = await (shelves, genres, items)
    }

    /// Le playlist fatte da chi usa l'app.
    var playlists: [Song] { items.filter { $0.kind == .playlist && $0.asset == nil } }

    func isLiked(_ song: Song) -> Bool { liked.contains(song.id) }
    func isDownloaded(_ song: Song) -> Bool { downloaded.contains(song.id) }

    func like(_ song: Song) {
        if liked.remove(song.id) == nil { liked.insert(song.id) }
    }

    func download(_ song: Song) {
        if downloaded.remove(song.id) != nil { return say(tr("Download removed")) }
        downloaded.insert(song.id)
        say(tr("Downloaded"))
    }

    func pin(_ song: Song) {
        if let at = pinned.firstIndex(of: song) { pinned.remove(at: at) } else { pinned.insert(song, at: 0) }
    }

    func create(_ name: String, with song: Song? = nil) {
        let fresh = Palette.seeds.randomElement() ?? Palette.seeds[0]
        let fixed = items.prefix { $0.asset != nil }.count
        items.insert(Song(id: UUID().uuidString, title: name, artist: tr("Playlist"), kind: .playlist, tint: song?.tint ?? fresh, shade: song?.shade ?? 0x1D1040), at: fixed)
        say(tr("Playlist created"))
    }

    func remember(_ song: Song) {
        recognized.removeAll { $0.id == song.id }
        recognized.insert(song, at: 0)
    }

    func setLoading(_ all: [Loading], ready: [Song]) {
        loading = all
        downloaded.formUnion(ready.map(\.id))
    }

    func cancelLoading(_ song: Song) { loading.removeAll { $0.id == song.id } }
}

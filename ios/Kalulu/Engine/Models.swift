import SwiftUI

enum Kind: String, Hashable, Codable { case song, album, artist, playlist, podcast }

/// Un brano o una raccolta: come nel resto di Kalulu, ciò che si vede in una casella.
struct Song: Identifiable, Hashable {
    var id: String
    var title: String
    var artist: String
    var album = ""
    var kind = Kind.song
    /// I due colori con cui si disegna la copertina finché non c'è quella vera.
    var tint: UInt32 = 0x7A5AF0
    var shade: UInt32 = 0x1D1040
    /// Una copertina che sta nell'app.
    var asset: String?
    var cover: URL?
    /// Il Canvas: un filmato in rete o sul telefono, oppure un'immagine dell'app per le prove.
    var film: URL?
    var filmAsset: String?
    var seconds = 204.0
    var explicit = false

    var hasCanvas: Bool { film != nil || filmAsset != nil }
}

struct Shelf: Identifiable, Hashable {
    enum Style { case dial, carousel, songs, moods, list }
    var id: String
    var label: String?
    var title: String
    var style: Style
    var items: [Song]
    /// L'artista di cui si parla, col suo ritratto accanto al titolo.
    var portrait: Song?
}

struct Contents {
    var item: Song
    var note: String
    var songs: [Song]
    var related: [Shelf]
}

struct Word: Hashable {
    var text: String
    var start, end: Double
}

struct Verse: Identifiable, Hashable {
    var id: Int
    var text: String
    var start, end: Double
    var words: [Word] = []
    var translation = ""
    var echo = ""
    /// 0 di tutti, 1 a sinistra, 3 a destra: i duetti.
    var side = 0
    /// Una pausa strumentale.
    var gap = false
}

struct Played: Identifiable, Hashable {
    var id: Int
    var song: Song
    var when: String
}

struct Day: Identifiable, Hashable {
    var id: String
    var rows: [Played]
}

struct Ranked: Identifiable, Hashable {
    var song: Song
    var note: String
    var part: Double
    var id: String { song.id }
}

struct Listening {
    var time, plays, streak, hour: String
    var days: [Double]
    var habits: [[Double]]
    var hours: [Double]
    var songs, artists, albums: [Ranked]
}

struct Loading: Identifiable {
    var song: Song
    var progress: Double
    var failed: String?
    var id: String { song.id }
}

struct Device: Identifiable, Hashable {
    var id: String
    var name: String
    var note: String
    var icon: String
}

struct Person: Identifiable, Hashable {
    var id: Int
    var name: String
    var host = false
    var me = false
    var online = true
}

struct Wish: Identifiable, Hashable {
    var id: Int
    var song: Song
    var from: String
}

struct Episode: Identifiable, Hashable {
    var song: Song
    var about: String
    var stats: String
    var part: Double
    var played: Bool
    var id: String { song.id }
}

struct Shows {
    var lists, shows, channels: [Song]
    var going, episodes: [Episode]
}

/// Un lato del mixer.
struct Deck {
    struct Section: Identifiable {
        var from, to: Double
        /// 0 intro o pausa, 1 strofa, 2 ritornello o drop.
        var kind: Int
        var id: Double { from }
    }
    var tempo, key, clock: String
    var chip: UInt32
    var wave: [Double]
    var mark: Double
    var sections: [Section]
}

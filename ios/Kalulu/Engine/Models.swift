import Foundation

typealias Kind = K.Kind

/// Un brano o una raccolta: ciò che si vede in una casella. Dentro c'è quello del motore, coi suoi campi
/// (`title`, `artist`, `tint`, `shade`, `art`, `length`, `spotify`, `gone`).
@dynamicMemberLookup
struct Song: Identifiable, Hashable {
    var raw: K.Song
    var kind = Kind.song

    init(_ raw: K.Song, _ kind: Kind = .song) { (self.raw, self.kind) = (raw, kind) }
    init(_ item: K.Item) { self.init(item.song, item.kind) }

    var id: String { raw.id }
    /// Come lo vuole il motore.
    var item: K.Item { K.Item(kind: kind, song: raw) }
    subscript<T>(dynamicMember path: KeyPath<K.Song, T>) -> T { raw[keyPath: path] }
}

/// Un elemento di un elenco col suo posto. Lo stesso brano può starci due volte: il nome da solo non basta a SwiftUI.
struct Placed: Identifiable {
    let id: String
    let at: Int
    let song: Song
}

func placed(_ songs: [Song]) -> [Placed] {
    var seen: [String: Int] = [:]
    return songs.enumerated().map { at, song in
        let again = seen[song.id, default: 0]
        seen[song.id] = again + 1
        return Placed(id: again == 0 ? song.id : "\(song.id)#\(again)", at: at, song: song)
    }
}

extension [K.Song] { var boxes: [Song] { map { Song($0) } } }
extension [K.Item] { var boxes: [Song] { map { Song($0) } } }

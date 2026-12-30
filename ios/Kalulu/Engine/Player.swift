import SwiftUI

/// Che cosa suona e a che punto è, da `K.player`. Aggiunge solo il conto del tempo tra una notizia del motore e l'altra.
@Observable @MainActor
final class Player {
    /// Appena spostato il cursore si resta lì, finché il motore non risponde.
    private var jumped: (part: Double, until: Date)?
    private var now: K.Player { K.player }

    var song: Song? { now.song.id.isEmpty ? nil : Song(now.song) }
    var queue: [Song] { now.songs.boxes }
    var index: Int { now.current }
    var playing: Bool { now.playing }
    var liked: Bool { now.liked }
    /// Quanto dura, in secondi.
    var length: Double { max(1, Double(now.seconds)) }

    /// Il punto del brano, in secondi. Chi disegna di continuo passa l'ora del suo fotogramma.
    func position(at date: Date = .now) -> Double {
        if let jumped, date < jumped.until { return jumped.part * length }
        let gone = playing && !now.waiting ? min(1.5, max(0, date.timeIntervalSince(Life.shared.heard))) * K.sound.speed : 0
        return min(length, max(0, now.progress * length + gone))
    }

    func progress(at date: Date = .now) -> Double { position(at: date) / length }

    func seek(_ seconds: Double) {
        let part = min(1, max(0, seconds / length))
        jumped = (part, .now + 0.5)
        now.seek(part)
    }

    func toggle() { now.toggle() }
    /// −1 il brano prima, 1 quello dopo.
    func skip(_ by: Int) { now.change(by) }
}

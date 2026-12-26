import Foundation

/// Che cosa la grafica chiede al motore. Oggi risponde `DemoEngine` coi dati inventati delle schermate; quando il
/// motore in Rust girerà su iPhone basterà una classe che chiama quello, senza toccare le pagine.
protocol Engine: AnyObject {
    /// Chiamata quando un brano arriva in fondo da solo.
    var ended: (@MainActor () -> Void)? { get set }

    func play(_ song: Song, at seconds: Double)
    func pause()
    func seek(to seconds: Double)
    func bend(speed: Double, pitch: Double)
    func equalize(_ gains: [Double])

    func home() async -> [Shelf]
    func genres() async -> [Song]
    func suggestions(_ text: String) async -> [String]
    func search(_ text: String, kind: Kind?) async -> [Song]
    func library() async -> [Song]
    func collection(_ item: Song) async -> Contents
    func lyrics(_ song: Song) async -> [Verse]
    func similar(to song: Song) async -> [Song]
    func history() async -> [Day]
    func listening(period: Int) async -> Listening
    func podcasts() async -> Shows
    func decks(_ now: Song, _ next: Song) async -> (Deck, Deck)
    func devices() async -> [Device]
    /// Ascolta dal microfono e dice che brano è; `humming` se lo si canticchia.
    func recognize(humming: Bool, loud: @MainActor @escaping (Double) -> Void, searching: @MainActor @escaping () -> Void) async -> Song?
}

import SwiftUI

/// Una riga che, se non ci sta, scorre invece di rimpicciolirsi: aspetta, fa qualche giro e si ferma coi puntini.
/// Toccandola riparte. Le misure sono quelle di `Marquee` in `touches.slint`.
struct Marquee: View {
    let text: String
    let size: CGFloat
    var weight = Font.Weight.bold
    let ink: Color
    var laps = 3
    /// Quanto aspetta prima di muoversi, in secondi.
    var wait = 1.32
    @Environment(\.accessibilityReduceMotion) private var calm
    @State private var room: CGFloat = 0
    @State private var whole: CGFloat = 0
    @State private var moved: CGFloat = 0
    @State private var running = false
    @State private var touches = 0

    private let gap: CGFloat = 48
    /// Quanto si può stringere prima di doverla muovere.
    private let least: CGFloat = 0.84

    private struct Run: Hashable {
        let text: String
        let trip: CGFloat
        let on: Bool
        let touches: Int
    }

    private var long: Bool { room > 0 && whole * least > room }

    private var line: Text { Text(text).font(.system(size: size, weight: weight)) }

    var body: some View {
        line
            .lineLimit(1)
            .minimumScaleFactor(long ? 1 : least)
            .frame(maxWidth: .infinity, alignment: .leading)
            .opacity(running ? 0 : 1)
            .overlay(alignment: .leading) {
                if running {
                    HStack(spacing: gap) {
                        line
                        line
                    }
                    .fixedSize()
                    .offset(x: -moved)
                }
            }
            .clipped()
            .foregroundStyle(ink)
            // Solo per misurarla.
            .background { line.fixedSize().hidden().onGeometryChange(for: CGFloat.self) { $0.size.width } action: { whole = $0 } }
            .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { room = $0 }
            .contentShape(.rect)
            .onTapGesture { if long, !running { touches += 1 } }
            .task(id: Run(text: text, trip: whole + gap, on: long && !calm && !K.look.minimal, touches: touches)) { await run() }
            .accessibilityElement()
            .accessibilityLabel(text)
    }

    private func run() async {
        (running, moved) = (false, 0)
        guard long, !calm, !K.look.minimal else { return }
        let trip = whole + gap
        let time = Double(trip) / 30
        for _ in 0..<laps {
            try? await Task.sleep(for: .seconds(wait))
            if Task.isCancelled { return }
            running = true
            // Prima compare ferma, poi parte.
            try? await Task.sleep(for: .seconds(0.05))
            if Task.isCancelled { return }
            withAnimation(.linear(duration: time)) { moved = trip }
            try? await Task.sleep(for: .seconds(time))
            if Task.isCancelled { return }
            (running, moved) = (false, 0)
        }
    }
}

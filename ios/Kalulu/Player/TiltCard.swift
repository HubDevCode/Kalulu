import SwiftUI

/// La copertina di cartoncino lucido di `tilt.slint`: si inclina in prospettiva, l'ombra le scivola sotto e la luce sopra.
struct TiltCard: View {
    let song: Song
    let side: CGFloat
    /// Gradi: avanti e indietro, a destra e a sinistra.
    let x, y: Double
    /// Quanto brilla, da 0 a 1.
    var gloss = 1.0
    var round = Radius.sheet

    var body: some View {
        let shape = RoundedRectangle(cornerRadius: round)
        Face(song: song, side: 360)
            .overlay { shine }
            .clipShape(shape)
            .overlay { shape.strokeBorder(.white.opacity(gloss * (0.1 + 0.14 * far)), lineWidth: 1) }
            .frame(width: side, height: side)
            .modifier(Lean(x: x, y: y))
            .background { shadow }
    }

    private var far: Double { min(1, (abs(x) + abs(y)) / 14) }

    private var shadow: some View {
        RoundedRectangle(cornerRadius: round)
            .fill(Color.black.shadow(.drop(color: .black.opacity(0.6), radius: 18, y: 14)))
            .frame(width: side * 0.88, height: side * 0.88)
            .offset(x: -CGFloat(y), y: side * 0.02 + CGFloat(x))
            .opacity(gloss)
    }

    /// La luce che si sposta al contrario della copertina, la striscia lucida che la attraversa, e in ombra il lato
    /// che si allontana.
    private var shine: some View {
        let light = UnitPoint(x: 0.5 + y * 0.034, y: 0.24 - x * 0.034)
        let right = y > 0
        return ZStack {
            RadialGradient(stops: [
                .init(color: .white.opacity(0.44), location: 0), .init(color: .white.opacity(0.12), location: 0.28), .init(color: .white.opacity(0), location: 0.56),
            ], center: light, startRadius: 0, endRadius: side * 0.707)
            .opacity(0.45 + 0.55 * far)
            Glint(band: 0.5 + y * 0.026 - x * 0.016, before: 0.26, after: 0.24, strength: 0.34)
                .opacity(0.25 + 0.75 * far)
            LinearGradient(stops: [.init(color: .black.opacity(0), location: 0.55), .init(color: .black.opacity(0.45), location: 1)], startPoint: right ? .leading : .trailing, endPoint: right ? .trailing : .leading)
                .opacity(min(1, abs(y) / 16))
        }
        .opacity(gloss)
        .allowsHitTesting(false)
    }
}

/// La striscia di luce, di sbieco. `band` è dove sta, da 0 a 1, e può uscire dai bordi.
struct Glint: View {
    let band, before, after, strength: Double

    var body: some View {
        LinearGradient(stops: [
            .init(color: .white.opacity(0), location: 0), .init(color: .white.opacity(strength * 0.24), location: 0.3),
            .init(color: .white.opacity(strength), location: before / (before + after)),
            .init(color: .white.opacity(strength * 0.24), location: 0.7), .init(color: .white.opacity(0), location: 1),
        ], startPoint: Self.point(band - before), endPoint: Self.point(band + after))
        .allowsHitTesting(false)
    }

    /// Lungo una riga a 115 gradi che passa per il centro.
    private static func point(_ t: Double) -> UnitPoint { UnitPoint(x: -0.102 + 1.204 * t, y: 0.219 + 0.562 * t) }
}

/// Un cartoncino guardato da 900 punti di distanza: la stessa prospettiva di Android.
private struct Lean: GeometryEffect {
    var x, y: Double

    var animatableData: AnimatablePair<Double, Double> {
        get { AnimatablePair(x, y) }
        set { (x, y) = (newValue.first, newValue.second) }
    }

    func effectValue(size: CGSize) -> ProjectionTransform {
        let a = min(31, max(-31, x)) * Double.pi / 180
        let b = min(31, max(-31, y)) * Double.pi / 180
        var turn = ProjectionTransform()
        turn.m11 = cos(b)
        turn.m12 = sin(a) * sin(b)
        turn.m13 = sin(b) * cos(a) / 900
        turn.m22 = cos(a)
        turn.m23 = -sin(a) / 900
        let there = ProjectionTransform(CGAffineTransform(translationX: -size.width / 2, y: -size.height / 2))
        let back = ProjectionTransform(CGAffineTransform(translationX: size.width / 2, y: size.height / 2))
        return there.concatenating(turn).concatenating(back)
    }
}

/// La copertina del brano in ascolto, inclinata dai sensori del telefono. Sta da sola perché cambia di continuo.
struct LiveCard: View {
    let song: Song
    let side: CGFloat
    /// Mentre si cambia brano torna dritta.
    let still: Bool
    @Environment(\.accessibilityReduceMotion) private var calm

    var body: some View {
        let much: Double = still || calm ? 0 : 1
        TiltCard(song: song, side: side, x: K.tilt.x * much, y: K.tilt.y * much)
            .animation(.easeOut(duration: 0.22), value: still)
    }
}

/// La copertina ingrandita: arriva da dov'era, si inclina muovendo il telefono o trascinandola, e ci torna.
struct Zoomed: View {
    let song: Song
    /// Dov'era, sullo schermo, e quanto erano tondi gli angoli.
    let from: CGRect
    let round: CGFloat
    @State private var shown = 0.0
    @State private var pull = CGSize.zero

    var body: some View {
        ZStack(alignment: .topLeading) {
            Flight(shown: shown, song: song, from: from, round: round, pull: pull)
                .ignoresSafeArea()
                .contentShape(.rect)
                .onTapGesture(perform: close)
                .gesture(DragGesture(minimumDistance: 10)
                    .onChanged { pull = $0.translation }
                    .onEnded { _ in withAnimation(.spring(duration: 0.7, bounce: 0.3)) { pull = .zero } })
                .accessibilityElement()
                .accessibilityLabel(tr("Shrink the cover"))
                .accessibilityAddTraits(.isButton)
                .accessibilityAction { close() }
            RoundButton(tr("Close"), icon: "xmark", action: close)
                .padding(.leading, 20)
                .padding(.top, 6)
                .opacity(shown)
        }
        .onAppear { withAnimation(.spring(duration: 0.5, bounce: 0.15)) { shown = 1 } }
        .accessibilityAddTraits(.isModal)
        .accessibilityAction(.escape, close)
    }

    private func close() {
        withAnimation(.spring(duration: 0.38, bounce: 0)) { shown = 0 } completion: { K.tilt.open = false }
    }

    private struct Flight: View, Animatable {
        var shown: Double
        let song: Song
        let from: CGRect
        let round: CGFloat
        let pull: CGSize

        var animatableData: Double {
            get { shown }
            set { shown = newValue }
        }

        /// Più si tira, meno cede.
        private func soft(_ by: CGFloat) -> Double {
            let part = Double(by) / 150
            return 24 * part / (1 + abs(part) * 0.75)
        }

        var body: some View {
            GeometryReader { area in
                let here = area.frame(in: .global)
                let part = min(1, max(0, shown))
                let way = CGFloat(shown)
                let big = min(area.size.width - 34, area.size.height * 0.78)
                let side = max(1, from.width + (big - from.width) * way)
                let start = CGPoint(x: from.midX - here.minX, y: from.midY - here.minY)
                let x = start.x + (area.size.width / 2 - start.x) * way
                let y = start.y + (area.size.height / 2 - start.y) * way
                let leanX: Double = (K.tilt.x - soft(pull.height)) * part
                let leanY: Double = (K.tilt.y + soft(pull.width)) * part
                ZStack {
                    Color(hex: 0x0B0B0C).opacity(part * 0.97)
                    TiltCard(song: song, side: side, x: leanX, y: leanY, gloss: part, round: round + (12 - round) * CGFloat(part))
                        .position(x: x, y: y)
                }
            }
        }
    }
}

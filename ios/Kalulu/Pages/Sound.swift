import SwiftUI

struct EqualizerPage: View {
    private static let labels = ["28", "56", "112", "224", "447", "893", "1.8k", "3.6k", "7.1k", "14k"]
    private static let presets: [(name: String, gains: [Double])] = [
        (tr("Flat"), [0, 0, 0, 0, 0, 0, 0, 0, 0, 0]), (tr("On the go"), [4, 3, 1, 0, 0, 1, 2, 3, 3, 2]), (tr("More bass"), [7, 6, 4, 2, 0, 0, 0, 0, 0, 0]),
        (tr("More treble"), [0, 0, 0, 0, 0, 1, 3, 5, 6, 7]), (tr("Vocal"), [-3, -2, 0, 2, 4, 4, 3, 1, 0, -1]), ("Pop", [-1, 0, 2, 3, 3, 1, 0, 0, 1, 2]),
        ("Rock", [5, 4, 2, 0, -1, 0, 2, 3, 4, 4]), (tr("Electronic"), [6, 5, 2, 0, -2, 0, 1, 3, 5, 5]), (tr("Acoustic"), [3, 3, 2, 1, 1, 1, 2, 2, 3, 2]),
        (tr("Low volume"), [6, 4, 2, 0, 0, 0, 1, 2, 4, 5]), (tr("V-shaped"), [5, 4, 2, 0, -2, -2, 0, 2, 4, 5]),
    ]

    @Environment(\.colors) private var colors
    @Environment(Player.self) private var player
    @Environment(Prefs.self) private var prefs
    @State private var gains: [Double] = []

    var body: some View {
        ScrollView {
            VStack(spacing: 18) {
                Panel {
                    Toggle(isOn: prefs.isOn("equalizer")) {
                        VStack(alignment: .leading, spacing: 2) {
                            Text(tr("Equalizer")).font(.system(size: 17, weight: .semibold)).foregroundStyle(colors.onSurface)
                            Text(tr("Drag the points to change the sound")).font(.footnote).foregroundStyle(colors.onSurfaceVariant)
                        }
                    }
                }
                .padding(.horizontal, 16)
                Chips(options: Self.presets.indices.map { Choice($0, Self.presets[$0].name) }, chosen: Binding { prefs.pick("eq-preset") } set: { choose($0) })
                graph.opacity(prefs.flag("equalizer") ? 1 : 0.4).disabled(!prefs.flag("equalizer")).padding(.horizontal, 16)
            }
            .padding(.vertical, 12)
        }
        .page(colors)
        .navigationTitle(tr("Equalizer"))
        .toolbar { ToolbarItem(placement: .topBarTrailing) { Button(tr("Reset"), systemImage: "arrow.counterclockwise") { choose(0) } } }
        .onAppear {
            let saved = prefs.text("eq-gains").split(separator: ",").compactMap { Double($0) }
            gains = saved.count == 10 ? saved : Self.presets[max(0, min(prefs.pick("eq-preset"), Self.presets.count - 1))].gains
        }
        .sensoryFeedback(.selection, trigger: gains.map { Int($0) })
    }

    private func choose(_ i: Int) {
        prefs.set("eq-preset", Double(i))
        withAnimation(.spring(duration: 0.45)) { gains = Self.presets[i].gains }
        keep()
    }

    private func keep() {
        prefs.set("eq-gains", text: gains.map { String($0) }.joined(separator: ","))
        player.engine.equalize(gains)
    }

    private var graph: some View {
        Panel {
            VStack(spacing: 10) {
                GeometryReader { area in
                    let (w, h) = (area.size.width, area.size.height)
                    ZStack {
                        ForEach([-10.0, 0, 10], id: \.self) { db in
                            Rectangle().fill(colors.outlineVariant.opacity(db == 0 ? 0.8 : 0.35)).frame(height: 1).position(x: w / 2, y: h * (0.5 - db / 30))
                        }
                        if gains.count == 10 {
                            Curve(gains: Values(gains), closed: true).fill(LinearGradient(colors: [colors.primary.opacity(0.45), colors.primary.opacity(0.02)], startPoint: .top, endPoint: .bottom))
                            Curve(gains: Values(gains), closed: false).stroke(colors.primary, style: StrokeStyle(lineWidth: 3, lineCap: .round))
                            ForEach(0..<10) { i in
                                Circle().fill(colors.primary).stroke(colors.container, lineWidth: 3).frame(width: 20, height: 20)
                                    .frame(width: w / 10, height: 44)
                                    .contentShape(.rect)
                                    .position(x: w * (Double(i) + 0.5) / 10, y: h * (0.5 - gains[i] / 30))
                                    .gesture(DragGesture(minimumDistance: 0, coordinateSpace: .named("graph"))
                                        .onChanged { gains[i] = min(15, max(-15, ((0.5 - $0.location.y / h) * 60).rounded() / 2)); prefs.set("eq-preset", -1) }
                                        .onEnded { _ in keep() })
                                    .accessibilityElement()
                                    .accessibilityLabel(Self.labels[i] + " Hz")
                                    .accessibilityValue(String(format: "%+.1f dB", gains[i]))
                                    .accessibilityAdjustableAction { gains[i] = min(15, max(-15, gains[i] + ($0 == .increment ? 1 : -1))); keep() }
                            }
                        }
                    }
                    .coordinateSpace(.named("graph"))
                }
                .frame(height: 260)
                HStack(spacing: 0) {
                    ForEach(0..<10) { i in
                        VStack(spacing: 2) {
                            Text(gains.count == 10 ? String(format: "%+.0f", gains[i]) : "").font(.system(size: 11, weight: .bold)).foregroundStyle(colors.primary)
                            Text(Self.labels[i]).font(.system(size: 10)).foregroundStyle(colors.onSurfaceVariant)
                        }
                        .frame(maxWidth: .infinity)
                    }
                }
            }
        }
    }

    /// Dieci numeri che SwiftUI sa far passare da un valore all'altro.
    private struct Values: VectorArithmetic {
        var all: [Double]
        init(_ all: [Double]) { self.all = all }
        static var zero: Values { Values([]) }
        private static func both(_ a: Values, _ b: Values, _ join: (Double, Double) -> Double) -> Values {
            Values((0..<max(a.all.count, b.all.count)).map { join($0 < a.all.count ? a.all[$0] : 0, $0 < b.all.count ? b.all[$0] : 0) })
        }
        static func + (a: Values, b: Values) -> Values { both(a, b, +) }
        static func - (a: Values, b: Values) -> Values { both(a, b, -) }
        mutating func scale(by factor: Double) { all = all.map { $0 * factor } }
        var magnitudeSquared: Double { all.reduce(0) { $0 + $1 * $1 } }
    }

    private struct Curve: Shape {
        var gains: Values
        let closed: Bool
        var animatableData: Values {
            get { gains }
            set { gains = newValue }
        }

        func path(in rect: CGRect) -> Path {
            let all = gains.all
            guard all.count == 10 else { return Path() }
            let points = all.indices.map { CGPoint(x: rect.width * (Double($0) + 0.5) / 10, y: rect.height * (0.5 - all[$0] / 30)) }
            return Path { path in
                path.move(to: CGPoint(x: 0, y: points[0].y))
                path.addLine(to: points[0])
                for i in 1..<10 {
                    let half = (points[i].x - points[i - 1].x) / 2
                    path.addCurve(to: points[i], control1: CGPoint(x: points[i - 1].x + half, y: points[i - 1].y), control2: CGPoint(x: points[i].x - half, y: points[i].y))
                }
                path.addLine(to: CGPoint(x: rect.width, y: points[9].y))
                if closed {
                    path.addLine(to: CGPoint(x: rect.width, y: rect.height))
                    path.addLine(to: CGPoint(x: 0, y: rect.height))
                    path.closeSubpath()
                }
            }
        }
    }
}

/// Il DJ Mixer: i due brani uno sopra all'altro, con la transizione in mezzo.
struct MixerPage: View {
    private static let looks = [tr("Automatic"), "Fade", "Rise", "Blend", "Wave", "Melt", "Slam", tr("Echo"), "Drop", "Mashup", tr("Drop swap")]
    private static let volume = Color(hex: 0x74B9F2), eq = Color(hex: 0xF4D35E), effect = Color(hex: 0xDF9BF7)
    private static let names = [
        [tr("Smooth fade"), tr("Linear fade"), tr("One in, then the other out"), tr("Overlapping"), tr("Cut halfway"), tr("Cut at the end")],
        [tr("None"), tr("Bass swap in the middle"), tr("Bass swap at the start"), tr("Bass swap at the end"), tr("Gradual swap"), tr("Three bands")],
        [tr("None"), tr("Thins out as it leaves"), tr("Opens up as it enters"), tr("Both"), tr("Gets muffled as it leaves"), tr("Echo")],
    ]

    @Environment(\.colors) private var colors
    @Environment(Player.self) private var player
    @State private var look = 0
    @State private var bars = 16
    @State private var chosen = [0, 1, 0]
    /// Di quanti battiti si è spostata l'onda di ciascun brano.
    @State private var shift = [0.0, 0.0]
    @State private var pulled = [0.0, 0.0]

    var body: some View {
        ScrollView {
            VStack(spacing: 16) {
                if let now = player.song, let next = player.following, let decks = player.decks {
                    Panel {
                        VStack(spacing: 14) {
                            line(now, decks.0)
                            Overview(deck: decks.0, playing: true)
                            stage(decks)
                            Overview(deck: decks.1, playing: false)
                            line(next, decks.1)
                        }
                    }
                    .padding(.horizontal, 16)
                    Chips(options: Self.looks.indices.map { Choice($0, Self.looks[$0]) }, chosen: $look)
                    GlassEffectContainer(spacing: 8) {
                        HStack(spacing: 8) { lane(0, tr("Volume"), Self.volume); lane(1, tr("EQ"), Self.eq); lane(2, tr("Effect"), Self.effect) }
                    }
                    .padding(.horizontal, 16)
                    Panel {
                        VStack(alignment: .leading, spacing: 6) {
                            Text(tr("Beat-matched mix · 124 → 126 BPM · 8A → 9A · 64 beats")).font(.system(size: 14, weight: .semibold)).foregroundStyle(colors.onSurface)
                            Text(tr("The bass swaps halfway, then the outgoing song thins out")).font(.footnote).foregroundStyle(colors.onSurfaceVariant)
                        }
                    }
                    .padding(.horizontal, 16)
                } else {
                    Nothing(title: tr("The transition appears once the current song and the next one have been analyzed"))
                }
            }
            .padding(.vertical, 12)
        }
        .page(colors)
        .navigationTitle("DJ Mixer")
        .sensoryFeedback(.selection, trigger: shift)
    }

    private func line(_ song: Song, _ deck: Deck) -> some View {
        HStack(spacing: 12) {
            Artwork(song: song, size: 52)
            VStack(alignment: .leading, spacing: 2) {
                Text(song.title).font(.system(size: 16, weight: .bold)).foregroundStyle(colors.onSurface)
                Text(song.artist).font(.system(size: 13)).foregroundStyle(colors.onSurfaceVariant)
            }
            .lineLimit(1)
            Spacer(minLength: 0)
            VStack(alignment: .trailing, spacing: 4) {
                Text(deck.tempo).font(.system(size: 13, weight: .semibold)).foregroundStyle(colors.onSurface)
                HStack(spacing: 6) {
                    Text(deck.key).font(.system(size: 12, weight: .bold)).foregroundStyle(.black.opacity(0.85)).padding(.horizontal, 8).padding(.vertical, 3).background(Color(hex: deck.chip), in: .rect(cornerRadius: 6))
                    Text(deck.clock).font(.system(size: 12).monospacedDigit()).foregroundStyle(colors.onSurfaceVariant)
                }
            }
        }
    }

    private func stage(_ decks: (Deck, Deck)) -> some View {
        VStack(spacing: 8) {
            ForEach(0..<2) { i in
                let wave = i == 0 ? decks.0.wave : decks.1.wave
                Canvas { context, size in
                    let (w, h) = (Double(size.width), Double(size.height))
                    let (left, wide) = (w * 0.18, w * 0.64)
                    context.fill(Path(roundedRect: CGRect(x: left, y: 0, width: wide, height: h), cornerRadius: 14), with: .color(colors.containerHighest))
                    // Bassi, medi e alti uno dentro l'altro.
                    let bands: [(Double, UInt32)] = [(1, 0x3457D5), (0.62, 0xC0762F), (0.3, 0xFBEEDD)]
                    let start = Int(shift[i] * 3) + (i == 0 ? 60 : 10)
                    for (part, ink) in bands {
                        for k in 0..<96 {
                            let at = ((k + start) % wave.count + wave.count) % wave.count
                            let grain: Double = 0.6 + 0.4 * abs(sin(Double(k) * 0.79))
                            let tall: Double = wave[at] * part * h * 0.8 * grain
                            let x: Double = Double(k) / 96 * w
                            // Dove questo brano non suona è spento.
                            let faint = i == 0 ? x > left + wide : x < left
                            let box = CGRect(x: x, y: (h - tall) / 2, width: w / 96 - 1, height: tall)
                            context.fill(Path(roundedRect: box, cornerRadius: 1), with: .color(Color(hex: ink).opacity(faint ? 0.25 : 1)))
                        }
                    }
                    let lines: [(Color, Double)] = [(Self.effect, 0.36), (Self.eq, 0.2), (Self.volume, 0)]
                    for (ink, late) in lines {
                        let path = Path { path in
                            for k in 0...40 {
                                let t = Double(k) / 40
                                let part: Double = min(1, max(0, (t - late) / (1 - late)))
                                let rise: Double = part * part * (3 - 2 * part)
                                let level = i == 0 ? 1 - rise : rise
                                let to = CGPoint(x: left + wide * t, y: 6 + (h - 12) * (1 - level))
                                if k == 0 { path.move(to: to) } else { path.addLine(to: to) }
                            }
                        }
                        context.stroke(path, with: .color(ink), lineWidth: 2)
                    }
                }
                .frame(height: 118)
                .clipShape(.rect(cornerRadius: 14))
                .contentShape(.rect)
                .gesture(DragGesture(minimumDistance: 6)
                    .onChanged { move in
                        let beats = (move.translation.width / 14).rounded()
                        if beats != pulled[i] { shift[i] -= beats - pulled[i]; pulled[i] = beats }
                    }
                    .onEnded { _ in pulled[i] = 0 })
                .accessibilityElement()
                .accessibilityLabel(i == 0 ? tr("Exit point") : tr("Entry point"))
                .accessibilityAdjustableAction { shift[i] += $0 == .increment ? 1 : -1 }
                if i == 0 {
                    GlassEffectContainer(spacing: 8) {
                        HStack(spacing: 8) {
                            RoundButton(tr("Shorter transition"), icon: "minus", size: 40) { bars = max(1, bars / 2) }
                            WideButton(bars == 1 ? tr("1 bar") : trf("%@ bars", bars), icon: "play.fill") { player.seek(player.length * decks.0.mark) }
                            RoundButton(tr("Longer transition"), icon: "plus", size: 40) { bars = min(32, bars * 2) }
                        }
                    }
                }
            }
        }
    }

    private func lane(_ i: Int, _ title: String, _ ink: Color) -> some View {
        Menu {
            Picker(title, selection: Binding { chosen[i] } set: { chosen[i] = $0; if look == 0 { look = 1 } }) {
                ForEach(Self.names[i].indices, id: \.self) { Text(Self.names[i][$0]).tag($0) }
            }
        } label: {
            HStack(spacing: 8) {
                Capsule().fill(ink).frame(width: 4, height: 30)
                VStack(alignment: .leading, spacing: 2) {
                    Text(title).font(.system(size: 12, weight: .bold)).foregroundStyle(ink)
                    Text(look == 0 || look > 7 ? tr("Automatic") : Self.names[i][chosen[i]]).font(.system(size: 13, weight: .semibold)).foregroundStyle(colors.onSurface).lineLimit(1)
                }
                Spacer(minLength: 0)
            }
            .padding(.horizontal, 12)
            .frame(maxWidth: .infinity, minHeight: 60)
        }
        .glass(in: .rect(cornerRadius: Radius.small))
    }

    /// Tutto il brano in piccolo, col punto in cui cade la transizione.
    private struct Overview: View {
        let deck: Deck
        let playing: Bool
        @Environment(\.colors) private var colors
        @Environment(Player.self) private var player

        var body: some View {
            TimelineView(.periodic(from: .now, by: 0.25)) { clock in
                let at = player.progress(at: clock.date)
                Canvas { context, size in
                    let (w, h, tall) = (Double(size.width), Double(size.height), 28.0)
                    let wide = w / Double(deck.wave.count)
                    for (i, level) in deck.wave.enumerated() {
                        let x = Double(i) / Double(deck.wave.count)
                        let heard = playing ? x <= deck.mark : x >= deck.mark
                        let box = CGRect(x: x * w, y: (tall - tall * level) / 2, width: max(1, wide - 1), height: tall * level)
                        context.fill(Path(roundedRect: box, cornerRadius: 1), with: .color(heard ? colors.primary : colors.onSurfaceVariant.opacity(0.35)))
                    }
                    for part in deck.sections {
                        let box = CGRect(x: w * part.from + 1, y: tall + 5, width: w * (part.to - part.from) - 2, height: playing ? 7 : 4)
                        let ink = part.kind == 2 ? colors.primary : colors.onSurfaceVariant.opacity(part.kind == 1 ? 0.55 : 0.22)
                        context.fill(Path(roundedRect: box, cornerRadius: 4), with: .color(ink))
                    }
                    context.fill(Path(CGRect(x: w * deck.mark, y: 0, width: 2, height: tall)), with: .color(colors.onSurface))
                    if playing { context.fill(Path(roundedRect: CGRect(x: w * at - 1.5, y: 0, width: 3, height: h), cornerRadius: 1.5), with: .color(colors.tertiary)) }
                }
            }
            .frame(height: 42)
            .overlay {
                if playing {
                    GeometryReader { area in Color.clear.contentShape(.rect).onTapGesture { player.seek($0.x / area.size.width * player.length) } }
                }
            }
            .accessibilityHidden(true)
        }
    }
}

import SwiftUI

/// Le scene della configurazione iniziale: le stesse di `setup.slint`, con le stesse misure.

/// La finestra senza le parti coperte dal telefono, e quanto è grande rispetto a quella per cui sono pensate le misure.
struct SetupRoom: Equatable {
    let width, height, top, bottom: CGFloat

    init(_ area: GeometryProxy) {
        (width, height) = (area.size.width, area.size.height)
        (top, bottom) = (area.safeAreaInsets.top, area.safeAreaInsets.bottom)
    }

    /// Larga: solo su iPad.
    var wide: Bool { width > height * 1.1 }
    var unit: CGFloat {
        if wide { return min(1.5, max(0.45, min(width / 1280, height / 800))) }
        return min(1.6, max(0.7, min(width / 390, height / 800)))
    }
    var edge: CGFloat { wide ? width * 0.065 : 24 * unit }
    var button: CGFloat { max(50, 62 * unit) }
    /// Sotto ai tasti. Dove c'è la barra di iOS lo spazio c'è già.
    var margin: CGFloat { wide ? height * 0.065 : bottom > 0 ? 10 : 18 }
    /// Dove finisce ciò che scorre: da qui in giù ci sono solo i tasti.
    var floor: CGFloat { height - margin - button - 10 }
    var node: CGFloat { (wide ? 98 : 74) * unit }
}

// MARK: I colori

private extension Color {
    init(l: Double, c: Double, hue: Double) {
        let turn = hue * .pi / 180
        let (a, b) = (c * cos(turn), c * sin(turn))
        func cube(_ x: Double) -> Double { x * x * x }
        let x = cube(l + 0.3963377774 * a + 0.2158037573 * b)
        let y = cube(l - 0.1055613458 * a - 0.0638541728 * b)
        let z = cube(l - 0.0894841775 * a - 1.2914855480 * b)
        let red: Double = 4.0767416621 * x - 3.3077115913 * y + 0.2309699292 * z
        let green: Double = -1.2684380046 * x + 2.6097574011 * y - 0.3413193965 * z
        let blue: Double = -0.0041960863 * x - 0.7034186147 * y + 1.7076147010 * z
        func inside(_ x: Double) -> Double { min(1, max(0, x)) }
        self.init(.sRGBLinear, red: inside(red), green: inside(green), blue: inside(blue))
    }
}

/// Chi racconta ha la sua tinta, chi fa scegliere ha i colori dell'app. `own` è quanto valgono quelli dell'app.
struct SetupTone {
    let colors: Palette
    let glow: Color

    init(_ app: Palette, hue: Double, own: Double) {
        guard own < 1 else {
            (colors, glow) = (app, app.glow)
            return
        }
        func tone(_ l: Double, _ c: Double, _ mine: Color) -> Color {
            let told = Color(l: l, c: c, hue: hue)
            return own > 0 ? told.mix(with: mine, by: own, in: .device) : told
        }
        var one = app
        one.surface = tone(0.17, 0.025, app.surface)
        one.containerHigh = tone(0.25, 0.035, app.containerHigh)
        one.containerHighest = tone(0.32, 0.05, app.containerHighest)
        one.onSurface = tone(0.95, 0.02, app.onSurface)
        one.onSurfaceVariant = tone(0.78, 0.035, app.onSurfaceVariant)
        one.primary = tone(0.79, 0.14, app.primary)
        one.onPrimary = tone(0.23, 0.06, app.onPrimary)
        (colors, glow) = (one, tone(0.31, 0.078, app.glow))
    }
}

struct SetupGround: View {
    let glow: Color
    @Environment(\.colors) private var colors

    var body: some View {
        colors.surface.overlay {
            LinearGradient(colors: [glow, glow.opacity(0)], startPoint: UnitPoint(x: 0.7, y: 0), endPoint: UnitPoint(x: 0.3, y: 0.68))
        }
    }
}

// MARK: Il filo

/// Il filo delle cuffie, che attraversa le pagine: spento dove si deve ancora arrivare, acceso fin qui, con una luce che
/// lo percorre. `pieces` è un pezzo per pagina, ognuno con le misure della sua.
struct SetupThread: View {
    let pieces: [Path]
    let at: Double
    let room: SetupRoom
    let still: Bool
    @Environment(\.colors) private var colors

    var body: some View {
        TimelineView(.animation(paused: still)) { clock in
            let beat: Double? = still ? nil : clock.date.timeIntervalSinceReferenceDate.truncatingRemainder(dividingBy: 3.2) / 3.2
            Canvas { context, _ in draw(context, beat) }
        }
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }

    private func draw(_ context: GraphicsContext, _ beat: Double?) {
        let first = max(0, Int(at))
        let seen = first..<max(first, min(pieces.count, first + 2))
        let thick = min(9, max(4, 7 * room.unit))
        for i in seen { line(context, i, 0, 1, colors.containerHighest, thick) }
        for i in seen { line(context, i, 0, at + 1 - Double(i), colors.primary, thick) }
        guard let beat else { return }
        let from = at + beat
        let to = min(at + 1, from + 0.05)
        for i in seen { line(context, i, from - Double(i), to - Double(i), .white.opacity(0.75), thick * 0.42) }
    }

    private func line(_ context: GraphicsContext, _ page: Int, _ from: Double, _ to: Double, _ ink: Color, _ thick: CGFloat) {
        let (from, to) = (max(0, from), min(1, to))
        guard from < to else { return }
        let piece = from == 0 && to == 1 ? pieces[page] : pieces[page].trimmedPath(from: from, to: to)
        let moved = piece.applying(CGAffineTransform(translationX: (Double(page) - at) * room.width, y: 0))
        context.stroke(moved, with: .color(ink), style: StrokeStyle(lineWidth: thick, lineCap: .round, lineJoin: .round))
    }
}

// MARK: Le figure

/// Tre strisce di dischi dietro al coniglio: quella in mezzo va nell'altro verso.
struct SetupStrips: View {
    let room: SetupRoom
    let still: Bool
    @State private var start = Date.now

    private var cell: CGFloat { room.wide ? max(196 * room.unit, room.width / 7.5) : max(136 * room.unit, room.width / 3) }
    private var tall: CGFloat { room.wide ? room.height + room.top + room.bottom : room.height * 0.56 + room.top }

    var body: some View {
        let covers = K.start.covers
        TimelineView(.animation(paused: still)) { clock in
            let time = still ? 4 : clock.date.timeIntervalSince(start)
            ZStack(alignment: .topLeading) {
                ForEach(covers.indices, id: \.self) { i in
                    Cover(song: Song(covers[i]), side: cell).frame(width: cell, height: cell).clipShape(.rect(cornerRadius: cell * 0.15))
                        .offset(place(i, max(1, covers.count / 3), time))
                }
            }
            .frame(width: room.width * 1.16, height: cell * 3.27, alignment: .topLeading)
            .rotationEffect(.degrees(-7))
        }
        .frame(width: room.width, height: tall)
        .clipped()
        .mask { fade }
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }

    private func place(_ i: Int, _ each: Int, _ time: Double) -> CGSize {
        let lane = i / each
        let speed: Double = lane == 1 ? 0.13 : -0.17
        let far: Double = Double(i % each) + time * speed + Double(lane) * 0.4
        let whole = Double(each)
        let along = far - (far / whole).rounded(.down) * whole
        let pace = cell * 1.09
        return CGSize(width: (along - 1) * pace, height: CGFloat(lane) * pace)
    }

    private var fade: LinearGradient {
        if room.wide {
            return LinearGradient(stops: [.init(color: .black.opacity(0.04), location: 0), .init(color: .black.opacity(0.2), location: 0.34), .init(color: .black, location: 0.66)], startPoint: .leading, endPoint: .trailing)
        }
        return LinearGradient(stops: [.init(color: .black, location: 0.62), .init(color: .clear, location: 1)], startPoint: .top, endPoint: .bottom)
    }
}

/// Un marchio (`logo-…`) o un simbolo di iOS, nello stesso spazio.
struct SetupIcon: View {
    let name: String
    let size: CGFloat

    var body: some View {
        image.resizable().scaledToFit().frame(width: size, height: size).accessibilityHidden(true)
    }

    private var image: Image { name.hasPrefix("logo-") ? Image(name).renderingMode(.template) : Image(systemName: name) }
}

/// Una figura attaccata al filo. Accesa diventa tonda e piena.
struct SetupNode: View {
    var icon = ""
    var letter = ""
    var name = ""
    var on = false
    let size: CGFloat
    @Environment(\.colors) private var colors

    var body: some View {
        ZStack {
            if letter.isEmpty { SetupIcon(name: icon, size: size * 0.46) } else {
                Text(letter).font(.system(size: size * 0.48, weight: .black)).accessibilityHidden(true)
            }
        }
        .foregroundStyle(on ? colors.onPrimary : colors.primary)
        .frame(width: size, height: size)
        .background(on ? colors.primary : colors.containerHighest, in: .rect(cornerRadius: on ? size / 2 : size * 0.34))
        .animation(.spring(duration: 0.4, bounce: 0.35), value: on)
        .overlay(alignment: .bottom) {
            if !name.isEmpty {
                Text(name).font(.system(size: 13, weight: .semibold)).foregroundStyle(colors.onSurfaceVariant)
                    .padding(.horizontal, 7).padding(.vertical, 2)
                    // Il filo può passarci sotto.
                    .background(colors.surface.opacity(0.72), in: .rect(cornerRadius: 9))
                    .fixedSize()
                    .alignmentGuide(.bottom) { $0[.top] - 7 }
            }
        }
    }
}

/// Il coniglio nel suo tondo chiaro.
struct SetupRabbit: View {
    var dances = false
    let size: CGFloat
    let still: Bool

    var body: some View {
        Bunny(phase: dances && !still ? 1 : 0, loud: dances ? 0.35 : 0, ink: Color(hex: 0x111111), still: still)
            .frame(width: size, height: size)
            .background(Color(hex: 0xF6EEE4), in: .circle)
    }
}

/// Un disco da guardare: gira anche se non suona niente.
struct SetupDisc: View {
    let song: Song
    let size: CGFloat
    let still: Bool
    @Environment(\.colors) private var colors

    var body: some View {
        Vinyl(song: song, live: false)
            .overlay {
                Spun(on: !still, pace: 2) { angle in
                    Cover(song: song, side: 180).frame(width: size * 0.44, height: size * 0.44).clipShape(.circle).rotationEffect(.degrees(angle))
                }
            }
            .overlay { Circle().fill(colors.surface).frame(width: size * 0.03, height: size * 0.03) }
            .frame(width: size, height: size)
            .accessibilityHidden(true)
    }
}

/// Un piccolo player con le scelte fatte fin qui.
struct SetupSample: View {
    let song: Song
    let still: Bool
    @Environment(\.colors) private var colors

    private var ink: Color { K.look.mono ? colors.onSurface : colors.primary }

    var body: some View {
        ZStack(alignment: .topLeading) {
            Backdrop(song: song)
            cover.offset(x: 27, y: 26)
            VStack(alignment: .leading, spacing: 2) {
                Text(song.title.isEmpty ? tr("Your song") : song.title).font(.system(size: 13, weight: .bold)).foregroundStyle(colors.onSurface)
                Text(song.artist.isEmpty ? tr("Your artist") : song.artist).font(.system(size: 11)).foregroundStyle(colors.onSurfaceVariant)
            }
            .lineLimit(1)
            .frame(width: 142, height: 36, alignment: .leading)
            .offset(x: 18, y: 168)
            line.frame(width: 142, height: 14).offset(x: 18, y: 206)
            keys.frame(width: 178, height: 32).offset(y: 222)
        }
        .frame(width: 178, height: 262, alignment: .topLeading)
        .clipShape(.rect(cornerRadius: 26))
        .animation(still ? nil : .snappy, value: K.look.cover)
        .accessibilityHidden(true)
    }

    @ViewBuilder
    private var cover: some View {
        if K.look.cover == .vinyl {
            SetupDisc(song: song, size: 124, still: still).overlay(alignment: .topLeading) { arm }.transition(.opacity)
        } else {
            Cover(song: song, side: 180).frame(width: 124, height: 124).clipShape(.rect(cornerRadius: K.look.rounder ? 24 : 14)).transition(.opacity)
        }
    }

    /// Il braccio appoggiato sul disco.
    private var arm: some View {
        Canvas { context, _ in
            let metal = Color(hex: 0xCFD0D6)
            var rod = Path()
            rod.move(to: CGPoint(x: 127, y: 25))
            rod.addLine(to: CGPoint(x: 111, y: 80))
            context.stroke(rod, with: .color(metal), lineWidth: 1.5)
            var head = Path()
            head.move(to: CGPoint(x: 111, y: 80))
            head.addLine(to: CGPoint(x: 105, y: 88))
            context.stroke(head, with: .color(colors.primary), style: StrokeStyle(lineWidth: 5, lineCap: .round))
            context.fill(Path(ellipseIn: CGRect(x: 120, y: 18, width: 14, height: 14)), with: .color(metal))
            context.fill(Path(ellipseIn: CGRect(x: 124, y: 22, width: 6, height: 6)), with: .color(colors.surface))
        }
        .frame(width: 150, height: 124)
    }

    private var line: some View {
        let wavy = K.look.wavy
        let thick = K.look.thickness * 0.75
        return TimelineView(.animation(paused: still || !wavy)) { clock in
            let turn: Double = still ? 0 : clock.date.timeIntervalSinceReferenceDate.truncatingRemainder(dividingBy: 1) * 2 * .pi
            Canvas { context, _ in
                var done = Path()
                done.move(to: CGPoint(x: 0, y: 7 + (wavy ? 3 * sin(-turn) : 0)))
                for x in stride(from: 2.0, through: 74.0, by: 2.0) {
                    let angle: Double = x / 24 * 2 * .pi - turn
                    done.addLine(to: CGPoint(x: x, y: 7 + (wavy ? 3 * sin(angle) : 0)))
                }
                var rest = Path()
                rest.move(to: CGPoint(x: 80, y: 7))
                rest.addLine(to: CGPoint(x: 142, y: 7))
                let style = StrokeStyle(lineWidth: thick, lineCap: .round, lineJoin: .round)
                context.stroke(rest, with: .color(ink.opacity(0.3)), style: style)
                context.stroke(done, with: .color(ink), style: style)
            }
        }
    }

    private var keys: some View {
        HStack(spacing: 14) {
            small("backward.end.fill")
            Image(systemName: "pause.fill").font(.system(size: 14))
                .foregroundStyle(K.look.mono ? colors.surface : colors.onPrimary)
                .frame(width: 40, height: 30)
                .background(ink, in: .rect(cornerRadius: K.look.squarePlay ? 10 : 15))
            small("forward.end.fill")
        }
    }

    private func small(_ icon: String) -> some View {
        Image(systemName: icon).font(.system(size: 9)).foregroundStyle(colors.onSurface)
            .frame(width: 22, height: 22).background(colors.onSurface.opacity(0.12), in: .circle)
    }
}

/// Due brani e come si passa dall'uno all'altro: staccati, accavallati, o a tempo.
struct SetupWaves: View {
    let still: Bool
    @Environment(\.colors) private var colors

    var body: some View {
        let mode = K.mix.mode
        let part: Double = mode == .none ? 0.49 : mode == .crossfade ? 0.62 : 0.76
        Bars(part: part, fade: mode == .crossfade ? 1 : 0, first: colors.primary, second: colors.tertiary)
            .animation(still ? nil : .timingCurve(0.5, 0, 0.1, 1, duration: 0.6), value: part)
            .accessibilityHidden(true)
    }

    private struct Bars: View, Animatable {
        var part: Double
        var fade: Double
        let first, second: Color

        var animatableData: AnimatablePair<Double, Double> {
            get { AnimatablePair(part, fade) }
            set { (part, fade) = (newValue.first, newValue.second) }
        }

        var body: some View {
            Canvas { context, size in
                for i in 0..<40 {
                    bar(context, size, i, first: true)
                    bar(context, size, i, first: false)
                }
            }
        }

        private func bar(_ context: GraphicsContext, _ size: CGSize, _ i: Int, first isFirst: Bool) {
            let long = Double(size.width) * part
            let tall = Double(size.height) * 0.42
            let step = long / 40
            let left = isFirst ? 0 : Double(size.width) - long
            let top = isFirst ? 0 : Double(size.height) - tall
            let one: Double = Double(i * 51 + (isFirst ? 0 : 110)) * .pi / 180
            let two: Double = Double(i * 21 + (isFirst ? 0 : 70)) * .pi / 180
            let high = tall * (0.16 + 0.8 * abs(sin(one) * cos(two)))
            let far = Double(isFirst ? 40 - i : i + 1) / 14
            let seen = 1 - fade * (1 - min(1, max(0.12, far)))
            let rect = CGRect(x: left + Double(i) * step, y: top + (tall - high) / 2, width: step * 0.6, height: high)
            context.fill(Path(roundedRect: rect, cornerRadius: step * 0.3), with: .color((isFirst ? first : second).opacity(seen)))
        }
    }
}

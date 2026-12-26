import SwiftUI

/// I disegni di Kalulu arrivano da Rust come comandi SVG, gli stessi di Android e computer.
enum Drawing {
    static func outline(_ id: String) -> Path { take(kalulu_outline(id)) }
    static func melting(_ ms: Double, much: Double) -> Path { take(kalulu_melting(Float(ms), Float(much))) }

    static func bunny(solid: Bool, time: Double, search: Double, loud: Double, dance: Double, joy: Double) -> Path {
        take(kalulu_bunny(solid, Float(time), Float(search), Float(loud), Float(dance), Float(joy)))
    }

    static func intro(solid: Bool, time: Double, leave: Double) -> Path {
        take(kalulu_intro(solid, Float(time), Float(leave)))
    }

    static func stave(_ size: CGSize, time: Double, flow: Double, loud: Double) -> Path {
        take(kalulu_stave(Float(size.width), Float(size.height), Float(time), Float(flow), Float(loud)))
    }

    private static func take(_ text: UnsafeMutablePointer<CChar>) -> Path {
        defer { kalulu_free(text) }
        return Path(svg: UnsafeBufferPointer(start: text, count: strlen(text)))
    }
}

extension Path {
    /// Legge M, L, Q, C, A e Z con le misure assolute: quelli che scrive Kalulu.
    init(svg text: UnsafeBufferPointer<CChar>) {
        self.init()
        var (at, here) = (0, CGPoint.zero)

        func isNumber(_ c: UInt8) -> Bool { c >= 48 && c <= 57 || c == 46 || c == 45 }
        func number() -> CGFloat? {
            while at < text.count, [32, 44, 10].contains(UInt8(bitPattern: text[at])) { at += 1 }
            guard at < text.count, isNumber(UInt8(bitPattern: text[at])) else { return nil }
            var (sign, value, scale, decimals): (CGFloat, CGFloat, CGFloat, Bool) = (1, 0, 1, false)
            if text[at] == 45 { sign = -1; at += 1 }
            while at < text.count {
                let c = UInt8(bitPattern: text[at])
                if c == 46, !decimals {
                    decimals = true
                } else if c >= 48, c <= 57 {
                    value = value * 10 + CGFloat(c - 48)
                    if decimals { scale *= 10 }
                } else {
                    break
                }
                at += 1
            }
            return sign * value / scale
        }
        func point() -> CGPoint? {
            guard let x = number(), let y = number() else { return nil }
            return CGPoint(x: x, y: y)
        }

        var command: UInt8 = 0
        while at < text.count {
            let c = UInt8(bitPattern: text[at])
            if [32, 44, 10].contains(c) { at += 1; continue }
            if !isNumber(c) { command = c; at += 1 }
            switch command {
            case UInt8(ascii: "M"):
                guard let to = point() else { return }
                move(to: to)
                here = to
                command = UInt8(ascii: "L")
            case UInt8(ascii: "L"):
                guard let to = point() else { return }
                addLine(to: to)
                here = to
            case UInt8(ascii: "Q"):
                guard let control = point(), let to = point() else { return }
                addQuadCurve(to: to, control: control)
                here = to
            case UInt8(ascii: "C"):
                guard let first = point(), let second = point(), let to = point() else { return }
                addCurve(to: to, control1: first, control2: second)
                here = to
            case UInt8(ascii: "A"):
                guard let radii = point(), number() != nil, let large = number(), let sweep = number(), let to = point() else { return }
                addEllipse(from: here, to: to, radii: radii, large: large != 0, sweep: sweep != 0)
                here = to
            case UInt8(ascii: "Z"):
                closeSubpath()
                command = 0
            default:
                return
            }
        }
    }

    /// Un arco di ellisse come in SVG, senza rotazione.
    private mutating func addEllipse(from: CGPoint, to: CGPoint, radii: CGPoint, large: Bool, sweep: Bool) {
        var (rx, ry) = (abs(radii.x), abs(radii.y))
        guard rx > 0, ry > 0, from != to else { return addLine(to: to) }
        let (hx, hy) = ((from.x - to.x) / 2, (from.y - to.y) / 2)
        let room = (hx * hx) / (rx * rx) + (hy * hy) / (ry * ry)
        if room > 1 { rx *= room.squareRoot(); ry *= room.squareRoot() }
        let below = rx * rx * hy * hy + ry * ry * hx * hx
        let far = max(0, rx * rx * ry * ry - below) / below
        let side = far.squareRoot() * (large == sweep ? -1 : 1)
        let (cx, cy) = (side * rx * hy / ry, -side * ry * hx / rx)
        let center = CGPoint(x: cx + (from.x + to.x) / 2, y: cy + (from.y + to.y) / 2)
        let start = atan2((hy - cy) / ry, (hx - cx) / rx)
        var turn = atan2((-hy - cy) / ry, (-hx - cx) / rx) - start
        if sweep, turn < 0 { turn += 2 * .pi }
        if !sweep, turn > 0 { turn -= 2 * .pi }
        let steps = max(1, Int((abs(turn) / (.pi / 2)).rounded(.up)))
        let part = turn / CGFloat(steps)
        let pull = 4 / 3 * tan(part / 4)
        func on(_ a: CGFloat, _ k: CGFloat) -> CGPoint {
            CGPoint(x: center.x + rx * (cos(a) - k * sin(a)), y: center.y + ry * (sin(a) + k * cos(a)))
        }
        for i in 0..<steps {
            let a = start + CGFloat(i) * part
            addCurve(to: on(a + part, 0), control1: on(a, pull), control2: on(a + part, -pull))
        }
    }

    /// Porta un disegno da un riquadro di partenza a uno di arrivo.
    func fitted(from box: CGRect, to rect: CGRect) -> Path {
        let scale = min(rect.width / box.width, rect.height / box.height)
        return applying(CGAffineTransform(translationX: -box.midX, y: -box.midY)
            .concatenating(CGAffineTransform(scaleX: scale, y: scale))
            .concatenating(CGAffineTransform(translationX: rect.midX, y: rect.midY)))
    }
}

/// La sagoma di Material 3 di un artista: a ogni artista sempre la sua.
struct ArtistShape: Shape {
    let id: String

    func path(in rect: CGRect) -> Path {
        Drawing.outline(id).fitted(from: CGRect(x: 0, y: 0, width: 100, height: 100), to: rect)
    }
}

/// Il biscotto: un cerchio col bordo a onde.
struct Cookie: Shape {
    var sides: Double = 9
    var depth: Double = 0.05

    func path(in rect: CGRect) -> Path {
        let half = min(rect.width, rect.height) / 2
        return Path { path in
            for i in 0..<120 {
                let angle = Double(i) / 120 * 2 * .pi
                let r = Double(half) * (1 - depth + depth * cos(sides * angle))
                let to = CGPoint(x: Double(rect.midX) + r * cos(angle), y: Double(rect.midY) + r * sin(angle))
                if i == 0 { path.move(to: to) } else { path.addLine(to: to) }
            }
            path.closeSubpath()
        }
    }
}

/// L'indicatore di caricamento che cambia forma.
struct LoadingShape: View {
    var size: CGFloat = 48
    @Environment(\.colors) private var colors
    @State private var start = Date.now

    var body: some View {
        TimelineView(.animation) { clock in
            Canvas { context, area in
                let path = Drawing.melting(clock.date.timeIntervalSince(start) * 1000, much: 1)
                context.fill(path.fitted(from: CGRect(x: 0, y: 0, width: 48, height: 48), to: CGRect(origin: .zero, size: area)), with: .color(colors.primary))
            }
        }
        .frame(width: size, height: size)
        .accessibilityLabel(tr("Loading"))
    }
}

/// Il coniglio a tratti. `phase`: 0 fermo, 1 ascolta e balla, 2 cerca.
struct Bunny: View {
    var phase = 0
    var loud = 0.0
    var joy = 0.0
    var ink: Color
    var still = false
    @State private var start = Date.now
    @State private var changed = Date.distantPast
    @State private var before = 0

    var body: some View {
        TimelineView(.animation(minimumInterval: phase == 0 ? 1 / 15 : 1 / 60, paused: still)) { clock in
            let time = still ? 0 : clock.date.timeIntervalSince(start).truncatingRemainder(dividingBy: 3000)
            let part = min(1, clock.date.timeIntervalSince(changed) / 0.6)
            let eased = part * part * (3 - 2 * part)
            let search = (before == 2 ? 1 - eased : 0) + (phase == 2 ? eased : 0)
            let dance = (before == 1 ? 1 - eased : 0) + (phase == 1 ? eased : 0)
            Canvas { context, size in
                // Le note escono dal riquadro: il disegno è largo 900, il coniglio 560.
                let box = CGRect(x: -120, y: -120, width: 900, height: 900)
                let rect = CGRect(origin: .zero, size: size)
                let line = Drawing.bunny(solid: false, time: time, search: min(1, search), loud: loud, dance: min(1, dance), joy: joy)
                let full = Drawing.bunny(solid: true, time: time, search: min(1, search), loud: loud, dance: min(1, dance), joy: joy)
                context.stroke(line.fitted(from: box, to: rect), with: .color(ink), style: StrokeStyle(lineWidth: size.width * 17 / 900, lineCap: .round, lineJoin: .round))
                context.fill(full.fitted(from: box, to: rect), with: .color(ink))
            }
        }
        .aspectRatio(1, contentMode: .fit)
        .onChange(of: phase) { old, _ in
            before = old
            changed = .now
        }
        .accessibilityHidden(true)
    }
}

/// Il coniglio che saluta all'avvio.
struct Greeting: View {
    var ink: Color
    @State private var start = Date.now

    var body: some View {
        TimelineView(.animation) { clock in
            Canvas { context, size in
                let time = clock.date.timeIntervalSince(start)
                let box = CGRect(x: -120, y: -230, width: 900, height: 900)
                let rect = CGRect(origin: .zero, size: size)
                context.stroke(Drawing.intro(solid: false, time: time, leave: 0).fitted(from: box, to: rect), with: .color(ink), style: StrokeStyle(lineWidth: size.width * 17 / 900, lineCap: .round, lineJoin: .round))
                context.fill(Drawing.intro(solid: true, time: time, leave: 0).fitted(from: box, to: rect), with: .color(ink))
            }
        }
        .aspectRatio(1, contentMode: .fit)
        .accessibilityHidden(true)
    }
}

/// Lo spartito dietro alla ricerca: fermo è un disegno, mentre il coniglio ascolta scorre come la musica.
struct Stave: View {
    var on: Bool
    var loud: Double
    @Environment(\.colors) private var colors
    @State private var start = Date.now

    private struct Note { let x, up: Double; let guest: Bool }
    private static let notes = [
        Note(x: 0.18, up: -0.02, guest: false), Note(x: 0.40, up: -0.045, guest: false), Note(x: 0.62, up: 0.01, guest: false),
        Note(x: 0.86, up: -0.03, guest: false), Note(x: 0.03, up: 0.015, guest: true), Note(x: 0.29, up: 0.02, guest: true),
        Note(x: 0.51, up: -0.05, guest: true), Note(x: 0.74, up: 0.025, guest: true), Note(x: 0.99, up: 0, guest: true),
    ]

    var body: some View {
        TimelineView(.animation(minimumInterval: nil, paused: !on)) { clock in
            Canvas { context, size in
                let time = on ? clock.date.timeIntervalSince(start) : 0
                let flow = on ? min(1, time / 0.9) : 0
                let ink = colors.primary.mix(with: colors.onSurface, by: flow)
                context.stroke(Drawing.stave(size, time: time, flow: flow, loud: loud), with: .color(ink.opacity(0.07 + 0.17 * flow)), lineWidth: 1 + 0.4 * flow)
                var symbol = context.resolve(Image(systemName: "music.note"))
                for note in Self.notes where !note.guest || flow > 0 {
                    let gone: Double = (time * 0.17).truncatingRemainder(dividingBy: 1.2)
                    let at: Double = (note.x + 2.5 - gone).truncatingRemainder(dividingBy: 1.2) - 0.1
                    let line = Double(kalulu_stave_at(Float(at), Float(time), Float(flow), Float(loud)))
                    let angle: Double = (time * 420 + note.x * 700) * Double.pi / 180
                    let hop: Double = 14 * loud * flow * abs(sin(angle))
                    let (x, y) = (Double(size.width) * at - 11, Double(size.height) * (line + note.up) - 15 - hop)
                    symbol.shading = .color(ink.opacity((note.guest ? 0 : 0.09) + (note.guest ? 0.46 : 0.37) * flow))
                    context.draw(symbol, in: CGRect(x: x, y: y, width: 22, height: 30))
                }
            }
        }
        .onChange(of: on) { if on { start = .now } }
        .accessibilityHidden(true)
    }
}

import SwiftUI

/// Le scene che si muovono a tempo. Le bande arriveranno dal motore: qui sono inventate, ma ferme quando la musica è ferma.
struct VisualizerPage: View {
    nonisolated static let styles = ["NCS", "Corona", tr("Bars"), tr("Wave"), tr("Stars"), tr("Mountains")]
    nonisolated static let palettes = [tr("Cover"), "NCS", "Neon", tr("Sunset"), tr("Ocean"), tr("White")]

    @Environment(\.colors) private var colors
    @Environment(\.dismiss) private var dismiss
    @Environment(Player.self) private var player
    @Environment(Prefs.self) private var prefs
    @State private var keys = true

    var body: some View {
        ZStack {
            Color.black.ignoresSafeArea()
            Stage(style: prefs.pick("show-style"), inks: inks).ignoresSafeArea()
        }
        .contentShape(.rect)
        .onTapGesture { withAnimation(.snappy) { keys.toggle() } }
        .overlay(alignment: .top) {
            if keys {
                HStack {
                    RoundButton(tr("Close"), icon: "xmark") { dismiss() }
                    Spacer()
                    Menu {
                        Picker(tr("Visualizer style"), selection: prefs.choice("show-style")) { ForEach(Self.styles.indices, id: \.self) { Text(Self.styles[$0]).tag($0) } }
                        Picker(tr("Visualizer colors"), selection: prefs.choice("show-palette")) { ForEach(Self.palettes.indices, id: \.self) { Text(Self.palettes[$0]).tag($0) } }.pickerStyle(.menu)
                    } label: {
                        Image(systemName: "paintpalette.fill").foregroundStyle(.white).frame(width: 44, height: 44)
                    }
                    .glass(in: Circle())
                    .accessibilityLabel(tr("Visualizer style"))
                }
                .padding(16)
            }
        }
        .overlay(alignment: .bottom) {
            if keys, let song = player.song {
                VStack(spacing: 14) {
                    Text(song.title).font(.system(size: 22, weight: .bold)).foregroundStyle(.white)
                    Text(song.artist).foregroundStyle(.white.opacity(0.7))
                    Transport()
                }
                .padding(.bottom, 24)
            }
        }
        .statusBarHidden(!keys)
        .environment(\.colorScheme, .dark)
    }

    private var inks: [Color] {
        switch prefs.pick("show-palette") {
        case 1: [Color(hex: 0x00E5FF), Color(hex: 0xFF2D95), Color(hex: 0x7CFF6B)]
        case 2: [Color(hex: 0xFF00E6), Color(hex: 0x00FFD1), Color(hex: 0xFFF200)]
        case 3: [Color(hex: 0xFF7A18), Color(hex: 0xFF3D68), Color(hex: 0xFFC857)]
        case 4: [Color(hex: 0x00B4D8), Color(hex: 0x4361EE), Color(hex: 0x90E0EF)]
        case 5: [.white, .white.opacity(0.7), .white.opacity(0.45)]
        default: [colors.primary, colors.tertiary, colors.primaryFixed]
        }
    }

    private struct Stage: View {
        let style: Int
        let inks: [Color]
        @Environment(Player.self) private var player

        /// Quanto è forte una banda in quel punto del brano.
        private func level(_ i: Int, _ t: Double) -> Double {
            let x = Double(i)
            let beat: Double = pow(max(0, 1 - (t * 2.07).truncatingRemainder(dividingBy: 1)), 2)
            let sway: Double = abs(sin(x * 0.53 + t * 2.3) * cos(x * 0.21 - t * 1.7))
            return min(1, 0.12 + 0.5 * sway + 0.38 * beat * exp(-x / 18))
        }

        // I conti sono in Double: mescolarli coi CGFloat fa rinunciare il compilatore.
        var body: some View {
            TimelineView(.animation(paused: !player.playing)) { clock in
                let t = player.position(at: clock.date)
                Canvas { context, size in
                    let (w, h) = (Double(size.width), Double(size.height))
                    switch style {
                    case 0, 1: ring(&context, w, h, t)
                    case 2: bars(&context, w, h, t)
                    case 3: wave(&context, w, h, t)
                    case 4: stars(&context, w, h, t)
                    default: mountains(&context, w, h, t)
                    }
                }
            }
        }

        private func gradient(_ w: Double, _ h: Double) -> GraphicsContext.Shading {
            .linearGradient(Gradient(colors: inks), startPoint: .zero, endPoint: CGPoint(x: w, y: h))
        }

        private func ring(_ context: inout GraphicsContext, _ w: Double, _ h: Double, _ t: Double) {
            let (mx, my, radius) = (w / 2, h * 0.44, min(w, h) * 0.27)
            func on(_ angle: Double, _ far: Double) -> CGPoint { CGPoint(x: mx + cos(angle) * far, y: my + sin(angle) * far) }
            if style == 0 {
                context.addFilter(.shadow(color: inks[0], radius: 18))
                for (n, color) in inks.enumerated() {
                    let (petals, pace) = (Double(3 + n), 1.2 + Double(n) * 0.4)
                    let line = Path { path in
                        for i in 0...180 {
                            let angle: Double = Double(i % 180) / 180 * 2 * Double.pi
                            // Avanti e indietro lungo le bande, così il cerchio si chiude senza scalini.
                            let band = min(i % 180, 180 - i % 180) / 5
                            let swell: Double = 0.16 * level(band, t) * sin(angle * petals + t * pace)
                            let to = on(angle, radius * (1 + swell))
                            if i == 0 { path.move(to: to) } else { path.addLine(to: to) }
                        }
                        path.closeSubpath()
                    }
                    context.stroke(line, with: .color(color), lineWidth: 4)
                }
            } else {
                let ink = gradient(w, h)
                for i in 0..<96 {
                    let angle: Double = Double(i) / 96 * 2 * Double.pi + t * 0.1
                    let far: Double = radius + 6 + level(min(i, 95 - i) / 2, t) * radius * 0.7
                    let line = Path { path in
                        path.move(to: on(angle, radius))
                        path.addLine(to: on(angle, far))
                    }
                    context.stroke(line, with: ink, style: StrokeStyle(lineWidth: 4, lineCap: .round))
                }
            }
        }

        private func bars(_ context: inout GraphicsContext, _ w: Double, _ h: Double, _ t: Double) {
            let (count, ink) = (28, gradient(w, h))
            let wide = w / Double(count)
            for i in 0..<count {
                let tall: Double = level(i, t) * h * 0.42
                let box = CGRect(x: Double(i) * wide + 2, y: h / 2 - tall / 2, width: wide - 4, height: tall)
                context.fill(Path(roundedRect: box, cornerRadius: wide / 2), with: ink)
            }
        }

        private func wave(_ context: inout GraphicsContext, _ w: Double, _ h: Double, _ t: Double) {
            for (n, color) in inks.enumerated() {
                let pace: Double = 2 + Double(n) * 0.6
                let line = Path { path in
                    for i in 0...120 {
                        let x = Double(i) / 120
                        let tall: Double = level(i / 5, t) * h * 0.14 * sin(x * Double.pi)
                        let to = CGPoint(x: x * w, y: h * 0.45 + sin(x * 9 + t * pace) * tall)
                        if i == 0 { path.move(to: to) } else { path.addLine(to: to) }
                    }
                }
                context.stroke(line, with: .color(color), style: StrokeStyle(lineWidth: 5 - Double(n), lineCap: .round))
            }
        }

        private func stars(_ context: inout GraphicsContext, _ w: Double, _ h: Double, _ t: Double) {
            for i in 0..<160 {
                let angle = Double(i) * 2.39996
                let far: Double = (Double(i) * 0.0713 + t * 0.16).truncatingRemainder(dividingBy: 1)
                let r: Double = far * far * h * 0.75
                let side: Double = 1 + far * (4 + 3 * level(0, t))
                let box = CGRect(x: w / 2 + cos(angle) * r, y: h * 0.44 + sin(angle) * r, width: side, height: side)
                context.fill(Path(ellipseIn: box), with: .color(inks[i % inks.count].opacity(far)))
            }
        }

        private func mountains(_ context: inout GraphicsContext, _ w: Double, _ h: Double, _ t: Double) {
            for row in 0..<16 {
                let depth = Double(row) / 16
                let base: Double = h * (0.3 + 0.5 * depth)
                let then: Double = t - (1 - depth) * 1.4
                let line = Path { path in
                    path.move(to: CGPoint(x: 0, y: base))
                    for i in 0...60 {
                        let x = Double(i) / 60
                        let tall: Double = level(abs(i - 30), then) * sin(x * Double.pi) * h * 0.13
                        path.addLine(to: CGPoint(x: x * w, y: base - tall))
                    }
                    path.addLine(to: CGPoint(x: w, y: base))
                }
                context.fill(line, with: .color(.black))
                context.stroke(line, with: .color(inks[row % inks.count].opacity(0.25 + 0.75 * depth)), lineWidth: 1.5)
            }
        }
    }
}

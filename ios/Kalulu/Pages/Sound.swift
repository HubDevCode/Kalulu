import SwiftUI

private extension Path {
    /// Un disegno del motore, che arriva come testo.
    init(drawn text: String) {
        self = text.utf8CString.withUnsafeBufferPointer { Path(svg: $0) }
    }
}

/// Quando i disegni del motore vanno richiesti: è cambiato qualcosa o c'è più spazio.
private struct Need: Hashable {
    let width, height: Double
    let revision: Int
}

struct EqualizerPage: View {
    private static let presets = [
        tr("Flat"), tr("On the go"), tr("Bass boost"), tr("Treble boost"), tr("Vocal"), "Pop", "Rock", tr("Electronic"), tr("Acoustic"), tr("Low volume"), tr("V-shaped"),
    ]

    private enum Tone: Hashable { case none, preset(Int), own(String) }

    @Environment(\.colors) private var colors
    @Environment(Nav.self) private var nav

    var body: some View {
        let sound = K.sound
        ScrollView {
            VStack(spacing: 18) {
                Panel {
                    SwitchLine(title: tr("Equalizer"), note: tr("Drag the points to change the sound"), on: Binding { sound.equalizer } set: { sound.setEqualizer($0) })
                }
                .padding(.horizontal, 16)
                Chips(options: tones, chosen: Binding { tone } set: { choose($0) })
                Graph().padding(.horizontal, 16)
                buttons
                Panel {
                    Fader(title: tr("Profile volume"), value: sound.boost, range: -12...12, step: 0.5, shown: Graph.decibels) { sound.setBoost($0) }
                }
                .padding(.horizontal, 16)
                Heading(tr("Speed and pitch"))
                Panel { TempoControls() }.padding(.horizontal, 16)
                Heading(tr("Sleep timer"))
                SleepControls().padding(.horizontal, 16)
            }
            .padding(.vertical, 12)
        }
        .page(colors)
        .navigationTitle(tr("Equalizer"))
        .onAppear { nav.arrived(.equalizer) }
    }

    private var tones: [Choice<Tone>] {
        let ready = Self.presets.indices.map { Choice(Tone.preset($0), Self.presets[$0]) }
        let own = K.sound.profiles.map { Choice(Tone.own($0.id), $0.name) }
        return ready + own
    }

    private var tone: Tone {
        let sound = K.sound
        guard sound.equalizer else { return .none }
        return sound.preset >= 0 ? .preset(sound.preset) : .own(sound.profile)
    }

    private func choose(_ tone: Tone) {
        switch tone {
        case .none: break
        case let .preset(i): K.sound.choosePreset(i)
        case let .own(id): K.sound.chooseProfile(id)
        }
    }

    private var buttons: some View {
        let sound = K.sound
        return ScrollView(.horizontal) {
            GlassEffectContainer(spacing: 8) {
                HStack(spacing: 8) {
                    WideButton(tr("Add a point"), icon: "plus") { sound.addBand() }
                    WideButton(tr("Undo changes"), icon: "arrow.counterclockwise") { sound.reset() }.disabled(!sound.edited).opacity(sound.edited ? 1 : 0.5)
                    WideButton(tr("Save profile"), icon: "checkmark") { sound.saveProfile("") }.disabled(!sound.edited).opacity(sound.edited ? 1 : 0.5)
                    if sound.preset < 0, !sound.profile.isEmpty { WideButton(tr("Delete profile"), icon: "trash") { sound.deleteProfile(sound.profile) } }
                }
                .padding(.horizontal, 16)
            }
        }
        .scrollIndicators(.hidden)
        .scrollClipDisabled()
    }
}

/// La curva dell'equalizzatore coi punti da trascinare. Dietro si muove la musica.
private struct Graph: View {
    private static let marks: [(at: Double, text: String)] = [(0.233, "100"), (0.566, "1k"), (0.899, "10k")]

    @Environment(\.colors) private var colors
    @State private var line = Path()
    @State private var full = Path()
    /// Il punto toccato per ultimo: di quello si leggono i valori.
    @State private var chosen: Int?
    /// Com'era il punto quando lo si è preso.
    @State private var grabbed: K.Band?

    nonisolated static func decibels(_ gain: Double) -> String {
        (gain > 0 ? "+" : "") + String(format: "%.1f dB", gain)
    }

    var body: some View {
        Panel {
            VStack(spacing: 10) {
                GeometryReader { area in graph(area.size.width, area.size.height) }.frame(height: 260)
                if let chosen, K.sound.bands.indices.contains(chosen) { about(chosen, K.sound.bands[chosen]) }
            }
        }
        .sensoryFeedback(.selection, trigger: grabbed == nil ? 0 : Int(chosen.map { gain($0) } ?? 0))
        .onChange(of: K.sound.bands.count) { chosen = nil }
    }

    private func gain(_ i: Int) -> Double { K.sound.bands.indices.contains(i) ? K.sound.bands[i].gain : 0 }

    private func graph(_ w: Double, _ h: Double) -> some View {
        let sound = K.sound
        let ink = sound.equalizer ? colors.primary : colors.onSurfaceVariant
        let need = Need(width: w, height: h, revision: sound.revision)
        return ZStack(alignment: .topLeading) {
            Levels()
            grid(w, h)
            full.fill(ink.opacity(sound.equalizer ? 0.18 : 0.06))
            line.stroke(ink, style: StrokeStyle(lineWidth: 3, lineCap: .round, lineJoin: .round))
            ForEach(sound.bands.indices, id: \.self) { i in point(i, sound.bands[i], ink, w, h) }
        }
        .frame(width: w, height: h)
        .task(id: need) {
            guard w >= 1, h >= 1 else { return }
            let below = await sound.curve(w, h, true, need.revision)
            let above = await sound.curve(w, h, false, need.revision)
            if !Task.isCancelled { (full, line) = (Path(drawn: below), Path(drawn: above)) }
        }
    }

    /// Dove cade un guadagno, dall'alto.
    private func height(_ gain: Double, _ h: Double) -> Double {
        let span = max(1, K.sound.span)
        return h * (0.5 - min(span, max(-span, gain)) / (2 * span))
    }

    private func grid(_ w: Double, _ h: Double) -> some View {
        ZStack(alignment: .topLeading) {
            ForEach([-10, -5, 0, 5, 10], id: \.self) { db in
                let y = height(Double(db), h)
                Rectangle().fill(colors.outlineVariant.opacity(db == 0 ? 0.8 : 0.3)).frame(width: w, height: 1).offset(y: y)
                Text(db > 0 ? "+\(db)" : "\(db)").offset(x: 2, y: y - 14)
            }
            ForEach(Self.marks, id: \.text) { mark in
                Rectangle().fill(colors.outlineVariant.opacity(0.3)).frame(width: 1, height: h).offset(x: w * mark.at)
                Text(mark.text).offset(x: w * mark.at + 5, y: h - 14)
            }
        }
        .font(.system(size: 10))
        .foregroundStyle(colors.onSurfaceVariant.opacity(0.7))
        .accessibilityHidden(true)
    }

    private func point(_ i: Int, _ band: K.Band, _ ink: Color, _ w: Double, _ h: Double) -> some View {
        let size: CGFloat = chosen == i ? 24 : 18
        return Circle().fill(ink).stroke(colors.container, lineWidth: 3).frame(width: size, height: size)
            .frame(width: 44, height: 44)
            .contentShape(.circle)
            .animation(.snappy, value: chosen)
            .position(x: w * band.at, y: height(band.gain, h))
            .gesture(DragGesture(minimumDistance: 0, coordinateSpace: .global)
                .onChanged { drag(i, $0.translation, w, h) }
                .onEnded { _ in grabbed = nil })
            .accessibilityElement()
            .accessibilityLabel(band.label + " Hz")
            .accessibilityValue(Self.decibels(band.gain))
            .accessibilityAdjustableAction { K.sound.moveBand(i, band.at, band.gain + ($0 == .increment ? 0.5 : -0.5)) }
            .accessibilityAction(named: tr("Remove")) { K.sound.removeBand(i) }
    }

    private func drag(_ i: Int, _ move: CGSize, _ w: Double, _ h: Double) {
        if grabbed == nil || chosen != i {
            guard K.sound.bands.indices.contains(i) else { return }
            (chosen, grabbed) = (i, K.sound.bands[i])
        }
        guard let from = grabbed, move != .zero else { return }
        let span = K.sound.span
        let (dx, dy) = (Double(move.width) / w, Double(move.height) / h)
        let at = min(1, max(0, from.at + dx))
        let gain = min(span, max(-span, from.gain - dy * 2 * span))
        K.sound.moveBand(i, at, gain)
    }

    private func about(_ i: Int, _ band: K.Band) -> some View {
        HStack(spacing: 8) {
            Text(band.label + " Hz").font(.system(size: 15, weight: .semibold)).foregroundStyle(colors.onSurface)
            Text(Self.decibels(band.gain)).font(.system(size: 15, weight: .bold).monospacedDigit()).foregroundStyle(colors.primary)
            Spacer()
            RoundButton(tr("Reset"), icon: "arrow.counterclockwise", size: 38) { K.sound.moveBand(i, band.at, 0) }
            RoundButton(tr("Remove"), icon: "trash", size: 38) { K.sound.removeBand(i) }
        }
    }

    /// Da sole: cambiano a ogni fotogramma e non devono rifare il resto.
    private struct Levels: View {
        @Environment(\.colors) private var colors

        var body: some View {
            let levels = K.sound.levels
            Canvas { context, size in
                let step = Double(size.width) / Double(max(1, levels.count))
                let wide = step * 0.64
                for (i, level) in levels.enumerated() where level > 0 {
                    let tall = max(wide, Double(size.height) * level)
                    let box = CGRect(x: (Double(i) + 0.18) * step, y: Double(size.height) - tall, width: wide, height: tall)
                    let strength: Double = (0.35 + 0.65 * level) * 0.22
                    context.fill(Path(roundedRect: box, cornerRadius: wide / 2), with: .color(colors.primary.opacity(strength)))
                }
            }
            .accessibilityHidden(true)
        }
    }
}

/// Il DJ Mixer: come si passa da un brano all'altro, coi due brani uno sopra all'altro e la transizione in mezzo.
struct MixerPage: View {
    @Environment(\.colors) private var colors
    @Environment(Nav.self) private var nav

    var body: some View {
        let mode = K.mix.mode
        ScrollView {
            VStack(spacing: 18) {
                if mode == .dj { MixEditor() }
                options("w:mix")
                if mode == .dj {
                    Heading(tr("Fine-tuning"))
                    Text(K.mix.preset == 5 ? tr("Manual style: you decide") : tr("The style decides these. Change one and you switch to Manual"))
                        .font(.footnote).foregroundStyle(colors.onSurfaceVariant).frame(maxWidth: .infinity, alignment: .leading).padding(.horizontal, 20)
                    options("w:tuning")
                }
            }
            .padding(.vertical, 12)
            .animation(.snappy, value: mode)
        }
        .page(colors)
        .navigationTitle("DJ Mixer")
        .onAppear { nav.arrived(.dj) }
    }

    /// Le stesse scelte che stanno nelle impostazioni.
    private func options(_ id: String) -> some View {
        Panel { SettingWidget(row: K.Setting(id: id)) }.clipShape(.rect(cornerRadius: Radius.panel)).padding(.horizontal, 16)
    }
}

/// Colori delle linee e delle bande: devono distinguersi con qualunque copertina.
private enum Ink {
    static let volume = Color(hex: 0x74B9F2), eq = Color(hex: 0xF4D35E), effect = Color(hex: 0xDF9BF7)
    static let bands = [Color(hex: 0x3457D5), Color(hex: 0xC0762F), Color(hex: 0xFBEEDD)]
    /// Dalla più bassa alla più alta: effetto, alti, medi, bassi, base, voce, volume.
    static let lines: [(lane: Int, ink: Color)] = [
        (7, effect), (6, eq.opacity(0.6)), (5, eq.opacity(0.6)), (4, eq), (9, Color(hex: 0xFF8F70)), (8, Color(hex: 0x7FE0A3)), (3, volume),
    ]
}

private struct MixEditor: View {
    private static let looks = [tr("Automatic"), "Fade", "Rise", "Blend", "Wave", "Melt", "Slam", tr("Echo"), "Drop", "Mashup", tr("Drop swap")]
    private static let names = [
        [tr("Smooth fade"), tr("Linear fade"), tr("One in, then the other out"), tr("Overlapping"), tr("Cut halfway"), tr("Cut at the end")],
        [tr("None"), tr("Bass swap in the middle"), tr("Bass swap at the start"), tr("Bass swap at the end"), tr("Gradual swap"), tr("Three bands")],
        [tr("None"), tr("Thins out as it leaves"), tr("Opens up as it enters"), tr("Both"), tr("Gets muffled as it leaves"), tr("Echo")],
    ]

    @Environment(\.colors) private var colors

    /// Il DJ sceglie da sé: niente curve fatte a mano.
    private var automatic: Bool { K.mixing.look == 0 || K.mixing.look > 7 }

    var body: some View {
        let (mixing, player) = (K.mixing, K.player)
        let above = mixing.live ? player.before : player.song
        let below = mixing.live ? player.song : player.after
        VStack(spacing: 16) {
            Panel {
                VStack(spacing: 14) {
                    // Finita la transizione il brano di sotto sale al posto di quello di sopra.
                    if !above.id.isEmpty { line(above, player.deck).id(above.id).transition(.move(edge: .bottom).combined(with: .opacity)) }
                    Overview(deck: player.deck, leaving: true, heard: !mixing.live && !player.songs.isEmpty)
                    if mixing.ready { MixStage() } else {
                        Text(mixing.missing).font(.subheadline).foregroundStyle(colors.onSurfaceVariant).multilineTextAlignment(.center).frame(maxWidth: .infinity, minHeight: 120)
                    }
                    Overview(deck: player.nextDeck, leaving: false, heard: mixing.live)
                    if !below.id.isEmpty { line(below, player.nextDeck).id(below.id).transition(.opacity) }
                }
            }
            .padding(.horizontal, 16)
            .animation(.spring(duration: 0.5), value: mixing.moves)
            if mixing.ready {
                Chips(options: Self.looks.indices.map { Choice($0, Self.looks[$0]) }, chosen: Binding { K.mixing.look } set: { K.mixing.chooseLook($0) })
                GlassEffectContainer(spacing: 8) {
                    HStack(spacing: 8) {
                        lane(0, tr("Volume"), Ink.volume, mixing.volume)
                        lane(1, tr("EQ"), Ink.eq, mixing.eq)
                        lane(2, tr("Effect"), Ink.effect, mixing.effect)
                    }
                }
                .padding(.horizontal, 16)
                if !mixing.live, !player.mixFacts.isEmpty { facts }
                Text(note).font(.footnote).foregroundStyle(colors.onSurfaceVariant).frame(maxWidth: .infinity, alignment: .leading).padding(.horizontal, 20)
            }
        }
    }

    private var note: String {
        if K.mixing.live { return tr("They're mixing right now") }
        if automatic { return K.player.mixTitle + ". " + K.player.mixNote }
        return tr("Saved for these two songs. Drag a waveform to move it one beat at a time")
    }

    /// Perché questi due brani, in quale punto e che cosa fa il modello.
    private var facts: some View {
        ScrollView(.horizontal) {
            HStack(spacing: 8) {
                ForEach(Array(K.player.mixFacts.enumerated()), id: \.offset) { i, fact in
                    Text(fact)
                        .font(.system(size: 12, weight: .semibold))
                        .foregroundStyle(i == 0 ? colors.onSecondaryContainer : colors.onSurface)
                        .padding(.horizontal, 12)
                        .frame(height: 28)
                        .background(i == 0 ? colors.secondaryContainer : colors.containerHighest, in: .capsule)
                }
            }
            .padding(.horizontal, 16)
        }
        .scrollIndicators(.hidden)
    }

    private func line(_ raw: K.Song, _ deck: K.DeckInfo) -> some View {
        let song = Song(raw)
        return HStack(spacing: 12) {
            Artwork(song: song, size: 52)
            VStack(alignment: .leading, spacing: 2) {
                Text(song.title).font(.system(size: 16, weight: .bold)).foregroundStyle(colors.onSurface)
                Button { K.nav.showArtists(song.item) } label: {
                    Text(song.artist).font(.system(size: 13)).foregroundStyle(colors.onSurfaceVariant)
                }
                .buttonStyle(.plain)
            }
            .lineLimit(1)
            Spacer(minLength: 0)
            VStack(alignment: .trailing, spacing: 4) {
                Text(deck.tempo.isEmpty ? tr("Analyzing…") : deck.tempo).font(.system(size: 13, weight: .semibold)).foregroundStyle(colors.onSurface)
                HStack(spacing: 6) {
                    if !deck.key.isEmpty {
                        Text(deck.key).font(.system(size: 12, weight: .bold)).foregroundStyle(.black.opacity(0.85)).padding(.horizontal, 8).padding(.vertical, 3).background(Color(hex: deck.chip), in: .rect(cornerRadius: 6))
                    }
                    Text(deck.clock).font(.system(size: 12).monospacedDigit()).foregroundStyle(colors.onSurfaceVariant)
                }
            }
            .fixedSize()
        }
    }

    private func lane(_ i: Int, _ title: String, _ ink: Color, _ chosen: Int) -> some View {
        let names = Self.names[i]
        let now = automatic || !names.indices.contains(chosen) ? tr("Automatic") : names[chosen]
        return Menu {
            Picker(title, selection: Binding { automatic ? -1 : chosen } set: { K.mixing.choose(i, $0) }) {
                ForEach(names.indices, id: \.self) { Text(names[$0]).tag($0) }
            }
        } label: {
            HStack(spacing: 8) {
                Capsule().fill(ink).frame(width: 4, height: 30)
                VStack(alignment: .leading, spacing: 2) {
                    Text(title).font(.system(size: 12, weight: .bold)).foregroundStyle(ink)
                    Text(now).font(.system(size: 13, weight: .semibold)).foregroundStyle(colors.onSurface).lineLimit(1)
                }
                Spacer(minLength: 0)
            }
            .padding(.horizontal, 12)
            .frame(maxWidth: .infinity, minHeight: 60)
        }
        .glass(in: .rect(cornerRadius: Radius.small))
        .accessibilityLabel(title + ": " + now)
    }
}

/// Le due onde con le linee del mixer. Si trascinano di un battito alla volta.
private struct MixStage: View {
    private static let lane = 118.0, height = 296.0

    private struct Shapes {
        var bands: [[Path]] = [[], []]
        var lines: [[Path]] = [[], []]
    }

    @Environment(\.colors) private var colors
    @State private var shapes = Shapes()
    /// Di quanti battiti si è già spostata l'onda che si sta trascinando.
    @State private var pulled = [0, 0]

    var body: some View {
        GeometryReader { area in
            let wide = Double(area.size.width)
            let inside = wide * K.mixing.span
            ZStack(alignment: .topLeading) {
                drawing(inside)
                Playhead()
                VStack(spacing: 0) {
                    grip(0, inside)
                    controls.frame(height: Self.height - 2 * Self.lane - 12)
                    grip(1, inside)
                }
                .padding(.vertical, 6)
            }
            .task(id: Need(width: wide, height: Self.lane, revision: K.mixing.revision)) { await draw(wide, inside) }
        }
        .frame(height: Self.height)
        .sensoryFeedback(.selection, trigger: pulled)
    }

    private func draw(_ wide: Double, _ inside: Double) async {
        guard inside >= 1 else { return }
        let revision = K.mixing.revision
        var fresh = Shapes()
        for deck in 0..<2 {
            for lane in 0..<3 {
                let text = await K.mixing.shape(deck, lane, wide, Self.lane, revision)
                fresh.bands[deck].append(Path(drawn: text))
            }
            for line in Ink.lines {
                let text = await K.mixing.shape(deck, line.lane, inside, Self.lane, revision)
                fresh.lines[deck].append(Path(drawn: text))
            }
        }
        if !Task.isCancelled { shapes = fresh }
    }

    private func drawing(_ inside: Double) -> some View {
        let (shapes, grid, colors) = (self.shapes, K.mixing.grid, self.colors)
        return Canvas { context, size in
            let left = (Double(size.width) - inside) / 2
            let room = CGRect(x: left, y: 0, width: inside, height: Self.height)
            context.fill(Path(roundedRect: room, cornerRadius: Radius.medium), with: .color(colors.containerHighest))
            for at in grid {
                let bar = CGRect(x: left + inside * at, y: 0, width: 1, height: Self.height)
                context.fill(Path(bar), with: .color(colors.onSurface.opacity(0.2)))
            }
            for deck in 0..<2 {
                let top: Double = deck == 0 ? 6 : Self.height - Self.lane - 6
                var layer = context
                layer.translateBy(x: 0, y: top)
                for (path, ink) in zip(shapes.bands[deck], Ink.bands) { layer.fill(path, with: .color(ink)) }
                // Dove questo brano non suona.
                let silent = CGRect(x: deck == 0 ? left + inside : 0, y: 0, width: left, height: Self.lane)
                layer.fill(Path(silent), with: .color(colors.container.opacity(0.72)))
                layer.translateBy(x: left, y: 0)
                for (path, line) in zip(shapes.lines[deck], Ink.lines) { layer.stroke(path, with: .color(line.ink), lineWidth: 2) }
            }
        }
        .accessibilityHidden(true)
    }

    private func grip(_ deck: Int, _ inside: Double) -> some View {
        let beat = max(1, inside / Double(max(1, K.mixing.bars) * 4))
        return Color.clear
            .frame(height: Self.lane)
            .contentShape(.rect)
            .gesture(DragGesture(minimumDistance: 6)
                .onChanged { move in
                    let beats = Int(Double(move.translation.width) / beat)
                    guard beats != pulled[deck] else { return }
                    // Trascinare a destra porta sotto al riquadro una parte precedente.
                    K.mixing.nudge(deck, pulled[deck] - beats)
                    pulled[deck] = beats
                }
                .onEnded { _ in pulled[deck] = 0 })
            .accessibilityElement()
            .accessibilityLabel(deck == 0 ? tr("Exit point") : tr("Entry point"))
            .accessibilityAdjustableAction { K.mixing.nudge(deck, $0 == .increment ? 1 : -1) }
    }

    private var controls: some View {
        let mixing = K.mixing
        let fixed = mixing.live || mixing.look == 8
        return GlassEffectContainer(spacing: 8) {
            HStack(spacing: 8) {
                RoundButton(tr("Shorter transition"), icon: "minus", size: 40) { mixing.setBars(mixing.bars / 2) }.disabled(fixed || mixing.bars <= 1)
                WideButton(mixing.bars == 1 ? tr("1 bar") : trf("%@ bars", mixing.bars), icon: "play.fill") { mixing.listen() }.disabled(mixing.live)
                RoundButton(tr("Longer transition"), icon: "plus", size: 40) { mixing.setBars(mixing.bars * 2) }.disabled(fixed || mixing.bars >= 32)
            }
        }
        .frame(maxWidth: .infinity)
    }

    /// Da solo: si muove di continuo e non deve rifare le onde.
    private struct Playhead: View {
        @Environment(\.colors) private var colors

        var body: some View {
            let at = K.mixing.playhead
            GeometryReader { area in
                if at >= 0, at <= 1 { Rectangle().fill(colors.primary).frame(width: 2).offset(x: area.size.width * at) }
            }
            .allowsHitTesting(false)
            .accessibilityHidden(true)
        }
    }
}

/// Tutto il brano in piccolo, col punto in cui cade la transizione. In quello che suona una linea segue la musica, e
/// toccando l'onda o una delle parti qui sotto ci si va.
private struct Overview: View {
    private static let tall = 28.0

    let deck: K.DeckInfo
    /// Il brano che esce: conta da dove comincia la transizione. Dell'altro, fin dove arriva.
    let leaving: Bool
    let heard: Bool
    @Environment(\.colors) private var colors
    @Environment(Player.self) private var player

    var body: some View {
        VStack(spacing: 2) {
            ZStack {
                drawing
                if heard, !deck.wave.isEmpty { needle }
            }
            .frame(height: heard ? 48 : 36)
            if heard { times }
        }
    }

    private var drawing: some View {
        let (deck, colors, leaving, heard) = (self.deck, self.colors, self.leaving, self.heard)
        return Canvas { context, size in
            let (w, tall) = (Double(size.width), Self.tall)
            let step = w / Double(max(1, deck.wave.count))
            for (i, level) in deck.wave.enumerated() {
                let at = Double(i) / Double(deck.wave.count)
                let inMix = leaving ? at >= deck.mark : at <= deck.mark
                let box = CGRect(x: at * w, y: (tall - tall * level) / 2, width: max(1, step - 1), height: tall * level)
                context.fill(Path(roundedRect: box, cornerRadius: 1), with: .color(inMix ? colors.primary : colors.onSurfaceVariant.opacity(0.35)))
            }
            // Intro e pause sottili, strofe a metà, ritornelli e drop pieni.
            for part in deck.sections {
                let box = CGRect(x: w * part.from + 1, y: tall + (heard ? 7 : 3), width: max(2, w * (part.to - part.from) - 2), height: heard ? 7 : 4)
                let ink = part.kind == 2 ? colors.primary : colors.onSurfaceVariant.opacity(part.kind == 1 ? 0.55 : 0.22)
                context.fill(Path(roundedRect: box, cornerRadius: 4), with: .color(ink))
            }
            if !deck.wave.isEmpty { context.fill(Path(CGRect(x: w * deck.mark, y: 0, width: 2, height: tall)), with: .color(colors.onSurface)) }
        }
        .accessibilityHidden(true)
    }

    private var needle: some View {
        GeometryReader { area in
            let w = Double(area.size.width)
            TimelineView(.animation(minimumInterval: 0.25, paused: !player.playing)) { clock in
                Capsule().fill(colors.tertiary).frame(width: 3).offset(x: w * player.progress(at: clock.date) - 1.5)
            }
            Color.clear
                .contentShape(.rect)
                .onTapGesture { go($0, w) }
                .accessibilityChildren {
                    ForEach(deck.sections, id: \.from) { part in Button(name(part)) { K.player.seek(part.from) } }
                }
        }
    }

    private var times: some View {
        HStack {
            TimelineView(.periodic(from: .now, by: 0.5)) { now in
                Text(clock(player.position(at: now.date))).fontWeight(.bold).foregroundStyle(colors.tertiary)
            }
            Spacer()
            Text(clock(player.length)).foregroundStyle(colors.onSurfaceVariant)
        }
        .font(.system(size: 12).monospacedDigit())
        .accessibilityHidden(true)
    }

    /// Sull'onda si va dove si tocca, sotto all'inizio di quella parte.
    private func go(_ point: CGPoint, _ w: Double) {
        let at = Double(point.x) / w
        let part = deck.sections.first { at >= $0.from && at < $0.to }
        player.seek((Double(point.y) > Self.tall ? part?.from ?? at : at) * player.length)
    }

    private func name(_ part: K.SectionInfo) -> String {
        let kind = part.kind == 2 ? tr(", chorus or drop") : part.kind == 1 ? tr(", verse") : tr(", intro or break")
        return tr("Go to") + " " + clock(part.from * player.length) + kind
    }
}

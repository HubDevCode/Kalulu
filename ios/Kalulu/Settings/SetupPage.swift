import SwiftUI

/// La configurazione iniziale, uguale a quella di Android: un foglio solo che scorre, attraversato dal filo delle cuffie.
/// I passi li scrive il motore, con le righe delle impostazioni, così ciò che si sceglie vale subito e si ritrova là. Il
/// passo è `K.nav.setupStep`: lo cambia anche il motore, dopo aver ripreso una copia.
struct SetupPage: View {
    @Environment(Look.self) private var look
    @Environment(\.accessibilityReduceMotion) private var calm
    /// Dove stanno le figure di ogni pagina, e il suo pezzo di filo: cambiano solo con la finestra.
    @State private var pins: [String: [K.Pin]] = [:]
    @State private var thread: [Path] = []

    private struct Drawn: Equatable { let room: SetupRoom; let kinds: [String] }

    private var step: Int { min(max(0, K.nav.setupStep), max(0, K.start.steps.count - 1)) }

    var body: some View {
        let steps = K.start.steps
        let still = calm || K.look.minimal
        GeometryReader { area in
            let room = SetupRoom(area)
            ZStack {
                if steps.isEmpty { LoadingShape().frame(maxWidth: .infinity, maxHeight: .infinity) } else {
                    SetupRoll(at: Double(step), step: step, room: room, pins: pins, thread: thread, still: still)
                        .animation(still ? nil : .timingCurve(0.5, 0, 0.12, 1, duration: 0.85), value: step)
                }
            }
            .task(id: Drawn(room: room, kinds: steps.map(\.kind))) { await draw(room, steps.map(\.kind)) }
        }
        .ignoresSafeArea(.keyboard)
        // Chi racconta è sempre scuro.
        .preferredColorScheme(step < K.start.choicesFrom ? .dark : look.scheme)
        .sensoryFeedback(.selection, trigger: step)
        // Arrivati alla pagina delle copie, Kalulu le cerca da solo.
        .onChange(of: steps.isEmpty ? "" : steps[step].kind, initial: true) { _, kind in
            if kind == "backup" { K.restoring.search() }
        }
    }

    private func draw(_ room: SetupRoom, _ kinds: [String]) async {
        guard room.width > 1, room.height > 1, !kinds.isEmpty else { return }
        let shape = room.wide ? 1 : 0
        var places: [String: [K.Pin]] = [:]
        var pieces: [Path] = []
        for (i, kind) in kinds.enumerated() {
            places[kind] = await K.start.figures(kind, shape)
            let page = Double(i)
            let text = await K.start.thread(kinds.count, Double(room.width), Double(room.height), shape, page, page, page + 1)
            pieces.append(text.withCString { Path(svg: UnsafeBufferPointer(start: $0, count: strlen($0))) })
        }
        if !Task.isCancelled { (pins, thread) = (places, pieces) }
    }
}

/// Tutte le pagine una accanto all'altra. `at` è quella che si vede, anche a metà tra due: colori, filo e pagine si
/// muovono insieme.
private struct SetupRoll: View, Animatable {
    var at: Double
    let step: Int
    let room: SetupRoom
    let pins: [String: [K.Pin]]
    let thread: [Path]
    let still: Bool
    @Environment(\.colors) private var app
    @Namespace private var drops

    var animatableData: Double {
        get { at }
        set { at = newValue }
    }

    private var last: Int { K.start.steps.count - 1 }

    private var tone: SetupTone {
        let steps = K.start.steps
        let before = min(last, max(0, Int(at)))
        let after = min(last, before + 1)
        let hue = steps[before].hue + (steps[after].hue - steps[before].hue) * (at - Double(before))
        return SetupTone(app, hue: hue, own: min(1, max(0, at - Double(K.start.choicesFrom) + 1)))
    }

    var body: some View {
        let steps = K.start.steps
        let tone = self.tone
        ZStack(alignment: .topLeading) {
            SetupGround(glow: tone.glow).frame(width: room.width, height: room.height + room.top + room.bottom).offset(y: -room.top)
            // Il filo sta dietro alle figure e davanti ai dischi.
            if at < 0.999 {
                SetupStrips(room: room, still: still).offset(x: -at * room.width, y: -room.top).transition(.identity)
            }
            SetupThread(pieces: thread, at: at, room: room, still: still).frame(width: room.width, height: room.height)
            ForEach(steps.indices, id: \.self) { i in
                if abs(Double(i) - at) < 0.999 {
                    SetupStepView(step: steps[i], pins: pins[steps[i].kind] ?? [], room: room, glow: tone.glow, still: still)
                        .frame(width: room.width, height: room.height)
                        .offset(x: (Double(i) - at) * room.width)
                        .transition(.identity)
                }
            }
            top
            keys(steps[step].kind)
        }
        .frame(width: room.width, height: room.height, alignment: .topLeading)
        .environment(\.colors, tone.colors)
        .tint(tone.colors.primary)
    }

    // MARK: In alto

    private var top: some View {
        let ink = tone.colors.onSurface
        let count = CGFloat(last + 1)
        let one = max(1, (room.width - 32 - (count - 1) * 5) / (count + 1.6))
        return VStack(alignment: .trailing, spacing: 0) {
            HStack(alignment: .top, spacing: 5) {
                ForEach(0...last, id: \.self) { i in
                    Capsule().fill(ink.opacity(i <= step ? 1 : 0.28)).frame(width: i == step ? one * 2.6 : one, height: i == step ? 6 : 4)
                }
            }
            .frame(height: 6, alignment: .top)
            .animation(still ? nil : .timingCurve(0.2, 0, 0, 1, duration: 0.35), value: step)
            .accessibilityElement()
            .accessibilityLabel("\(step + 1) / \(last + 1)")
            // Si salta solo dove si sceglie: tutto resta com'è.
            if step >= K.start.choicesFrom, step < last {
                Button { K.nav.setupStep = last } label: {
                    Text(tr("Skip")).font(.system(size: 14, weight: .semibold)).foregroundStyle(tone.colors.onSurfaceVariant)
                        .padding(.horizontal, 12).frame(height: 44).contentShape(.rect)
                }
                .buttonStyle(.plain)
                .transition(.opacity)
            }
        }
        .padding(.horizontal, 16)
        .padding(.top, 10)
    }

    // MARK: In basso

    private func keys(_ kind: String) -> some View {
        GlassEffectContainer(spacing: 12) {
            HStack(spacing: 12) {
                // Indietro si stacca dal tasto grande dalla seconda pagina.
                if step > 0 {
                    RoundButton(tr("Back"), icon: "chevron.left", size: room.button) { K.nav.setupStep = step - 1 }
                        .glassEffectID("back", in: drops)
                }
                Button { if step >= last { finish() } else { K.nav.setupStep = step + 1 } } label: {
                    Text(next(kind)).font(.system(size: 18, weight: .bold)).lineLimit(1).minimumScaleFactor(0.7)
                        .foregroundStyle(tone.colors.onPrimary)
                        .padding(.horizontal, 16)
                        .frame(maxWidth: room.wide ? min(max(170, 260 * room.unit), room.width * 0.3) : .infinity)
                        .frame(height: room.button)
                        .contentShape(.capsule)
                }
                .buttonStyle(.plain)
                .glass(tone.colors.primary)
                .glassEffectID("next", in: drops)
            }
        }
        .animation(still ? nil : .timingCurve(0.2, 0, 0, 1, duration: 0.35), value: step > 0)
        .padding(.horizontal, room.edge)
        .padding(.bottom, room.margin)
        .frame(width: room.width, height: room.height, alignment: .bottomLeading)
    }

    private func next(_ kind: String) -> String {
        if step == 0 { return tr("Let's start") }
        if step == last { return tr("Listen") }
        if kind == "backup" { return tr("Start from scratch") }
        if kind == "accounts", K.accounts.google.isEmpty, K.accounts.spotify.isEmpty { return tr("Continue without") }
        return tr("Continue")
    }

    private func finish() {
        K.nav.setup = false
        K.nav.setupDone()
    }
}

/// Una pagina: la scena attaccata al filo, poi le parole e le scelte, che se non ci stanno scorrono.
private struct SetupStepView: View {
    let step: K.SetupStep
    let pins: [K.Pin]
    let room: SetupRoom
    let glow: Color
    let still: Bool
    @Environment(\.colors) private var colors
    @Environment(Player.self) private var player
    @ScaledMetric(relativeTo: .body) private var letters: CGFloat = 1
    /// L'elenco dei paesi è lungo: aperto, prende il posto del resto.
    @State private var listing = false

    private static let soft: CGFloat = 14
    private var kind: String { step.kind }
    private var unit: CGFloat { room.unit }
    /// Con le scritte grandi le parole scorrono, ma devono restarcene abbastanza.
    private var big: CGFloat { min(letters, 1.7) }
    private var option: CGFloat { max(44, 50 * unit) * min(1.4, max(1, letters)) }

    private var above: CGFloat {
        if room.wide { return 44 }
        switch kind {
        case "language", "look", "sound", "accounts": return room.height * 0.43
        case "backup": return room.height * 0.42
        default: return room.height * 0.54
        }
    }

    var body: some View {
        ZStack(alignment: .topLeading) {
            words
            fades
            scene.frame(width: room.width, height: room.height).allowsHitTesting(false)
        }
    }

    private var words: some View {
        let tall = max(0, room.floor - above + Self.soft)
        let side = room.wide ? room.width * 0.065 : 28 * unit
        let gap = max(9, (room.wide ? 18 : 13) * unit)
        return ScrollView {
            VStack(alignment: .leading, spacing: gap) {
                Text(step.title).font(.system(size: (room.wide ? max(26, 58 * unit) : max(27, 37 * unit)) * min(big, 1.3), weight: .heavy))
                    .foregroundStyle(colors.onSurface).accessibilityAddTraits(.isHeader)
                if !step.text.isEmpty, !listing {
                    Text(step.text).font(.system(size: max(13, (room.wide ? 19 : 16.5) * unit) * big)).foregroundStyle(colors.onSurfaceVariant)
                }
                choices
            }
            .padding(.top, Self.soft)
            .padding(.bottom, Self.soft * 2)
            .frame(maxWidth: .infinity, minHeight: tall, alignment: room.wide ? .leading : .topLeading)
        }
        .scrollIndicators(.hidden)
        .scrollBounceBehavior(.basedOnSize)
        .frame(width: room.wide ? room.width * 0.37 : max(0, room.width - side * 2), height: tall)
        .offset(x: side, y: above - Self.soft)
    }

    /// Ciò che scorre sfuma nel fondo prima dei tasti e sotto alla scena. È il fondo stesso e non una maschera, che
    /// spegnerebbe il vetro delle scelte.
    private var fades: some View {
        SetupGround(glow: glow)
            .frame(width: room.width, height: room.height + room.top + room.bottom)
            .offset(y: -room.top)
            .frame(width: room.width, height: room.height, alignment: .top)
            .mask(alignment: .top) {
                VStack(spacing: 0) {
                    LinearGradient(colors: [.black, .clear], startPoint: .top, endPoint: .bottom).frame(height: Self.soft)
                    Spacer(minLength: 0)
                    LinearGradient(colors: [.clear, .black], startPoint: .top, endPoint: .bottom).frame(height: Self.soft * 2)
                }
                .frame(height: max(0, room.floor - above + Self.soft))
                .offset(y: above - Self.soft)
            }
            .allowsHitTesting(false)
    }

    // MARK: La scena

    private func spot(_ i: Int) -> CGPoint { CGPoint(x: room.width * pins[i].x, y: room.height * pins[i].y) }

    /// Uno dei dischi pronti; finché non ci sono, il brano che suona.
    private func ready(_ i: Int) -> Song {
        K.start.covers.indices.contains(i) ? Song(K.start.covers[i]) : player.song ?? Song(K.Song())
    }

    @ViewBuilder
    private var scene: some View {
        if kind == "language" { greetings } else if pins.count >= need { figures }
    }

    private var need: Int {
        switch kind {
        case "sources": 5
        case "backup", "name", "follow", "accounts": 3
        default: 1
        }
    }

    @ViewBuilder
    private var figures: some View {
        let node = room.node
        let disc = node * (room.wide ? 2.5 : 1.95)
        ZStack {
            switch kind {
            case "backup":
                SetupNode(icon: "square.stack.fill", name: tr("Playlists"), size: node).position(spot(0))
                SetupNode(icon: "heart.fill", name: tr("Liked songs"), size: node).position(spot(1))
                SetupNode(icon: "clock.arrow.circlepath", name: tr("History"), size: node * 1.3).position(spot(2))
            case "sources":
                SetupNode(icon: "logo-youtube-music", name: "YouTube Music", size: node).position(spot(0))
                SetupNode(icon: "logo-spotify", name: "Spotify", size: node).position(spot(1))
                SetupNode(icon: "music.note", name: tr("Your files"), size: node).position(spot(2))
                SetupNode(icon: "mic.fill", name: tr("Podcasts"), size: node).position(spot(3))
                SetupDisc(song: ready(1), size: disc, still: still).position(spot(4))
            case "name":
                SetupNode(icon: "headphones", name: tr("One app for every source"), size: node * 1.15).position(spot(0))
                SetupNode(letter: "K", name: tr("A name said as a joke"), size: node * 1.15).position(spot(1))
                SetupRabbit(size: node * 1.6, still: still).position(spot(2))
            case "follow":
                SetupNode(icon: "iphone", name: tr("Phone"), size: node).position(spot(0))
                SetupNode(icon: "laptopcomputer", name: tr("Computer"), size: node).position(spot(1))
                SetupDisc(song: ready(5), size: disc, still: still).position(spot(2))
            case "look":
                SetupSample(song: player.song ?? ready(1), still: still).scaleEffect((room.wide ? 1.95 : 1.2) * unit).position(spot(0))
            case "sound":
                SetupWaves(still: still)
                    .frame(width: room.width * (room.wide ? 0.44 : 0.84), height: room.height * (room.wide ? 0.6 : 0.33))
                    .position(spot(0))
            case "accounts":
                SetupNode(icon: "logo-youtube-music", on: !K.accounts.google.isEmpty, size: node * 1.45).position(spot(0))
                SetupNode(icon: "logo-spotify", on: !K.accounts.spotify.isEmpty, size: node * 1.45).position(spot(1))
                SetupNode(icon: "logo-discord", on: K.presence.signed, size: node * 1.45).position(spot(2))
            case "ready": SetupRabbit(dances: true, size: node * (room.wide ? 3.6 : 2.9), still: still).position(spot(0))
            default: SetupRabbit(size: node * (room.wide ? 2.7 : 2.2), still: still).position(spot(0))
            }
        }
    }

    private var greetings: some View {
        ZStack {
            hello("Hello", 0.2, 0.1)
            hello("Hola", 0.74, 0.08)
            hello("Bonjour", 0.78, 0.37)
            hello("你好", 0.2, 0.38)
            Text(tr("Hi!")).font(.system(size: (room.wide ? 150 : 88) * unit, weight: .black)).foregroundStyle(colors.onSurface)
                .position(x: (room.wide ? 0.73 : 0.5) * room.width, y: (room.wide ? 0.45 : 0.215) * room.height)
        }
        .accessibilityHidden(true)
    }

    private func hello(_ word: String, _ x: CGFloat, _ y: CGFloat) -> some View {
        let at = room.wide ? CGPoint(x: 0.46 + x * 0.54, y: 0.08 + y * 2.1) : CGPoint(x: x, y: y)
        return Text(word).font(.system(size: (room.wide ? 32 : 22) * unit, weight: .bold)).foregroundStyle(colors.onSurfaceVariant.opacity(0.38))
            .position(x: at.x * room.width, y: at.y * room.height)
    }

    // MARK: Le scelte

    @ViewBuilder
    private var choices: some View {
        switch kind {
        case "backup": RestoringView(starting: true)
        case "sources":
            Flow() {
                feature(tr("Synced lyrics"), "text.alignleft")
                feature("DJ Mixer", "headphones")
                feature(tr("Listen together"), "person.2.fill")
            }
        case "language": if step.rows.count > 1 { language(step.rows[0], step.rows[1]) }
        case "look": look
        case "sound": sound
        case "accounts": services
        default: EmptyView()
        }
    }

    private func feature(_ text: String, _ icon: String) -> some View {
        HStack(spacing: 8) {
            Image(systemName: icon).foregroundStyle(colors.primary).accessibilityHidden(true)
            Text(text).foregroundStyle(colors.onSurface)
        }
        .font(.system(size: 14 * min(big, 1.4), weight: .semibold))
        .padding(.horizontal, 14)
        .frame(minHeight: 38)
        .background(colors.containerHigh, in: .capsule)
    }

    private func caption(_ text: String) -> some View {
        Text(text).font(.system(size: 13 * big, weight: .semibold)).foregroundStyle(colors.primary)
    }

    private func segments(_ options: [String], _ chosen: Int, small: Bool = false, _ pick: @escaping (Int) -> Void) -> some View {
        Segments(options: options, chosen: chosen, tall: option, letters: (small ? 13 : 15) * min(big, 1.4), pick: pick)
    }

    private func segments(_ row: K.Setting, small: Bool = false) -> some View {
        segments(row.options, row.chosen, small: small) { K.prefs.picked(row.id, $0) }
    }

    @ViewBuilder
    private func language(_ tongue: K.Setting, _ country: K.Setting) -> some View {
        if listing {
            LongChoice(setting: country, letters: 15 * min(big, 1.4)) { open(false) }
        } else {
            VStack(alignment: .leading, spacing: 7) {
                caption(tr("Language"))
                segments(tongue)
            }
            VStack(alignment: .leading, spacing: 7) {
                caption(tr("Recommendations and charts from"))
                segments([shown(country), tr("Another country…")], 0) { if $0 == 1 { open(true) } }
            }
        }
    }

    private func open(_ list: Bool) { withAnimation(still ? nil : .snappy) { listing = list } }

    private func shown(_ row: K.Setting) -> String {
        if !row.shown.isEmpty { return row.shown }
        return row.options.indices.contains(row.chosen) ? row.options[row.chosen] : ""
    }

    @ViewBuilder
    private var look: some View {
        let minimal = K.look.minimal
        if let mode = step.rows.first(where: { $0.id == "mode" }) { segments(mode, small: true) }
        if !minimal {
            segments([tr("Vinyl"), tr("Cover")], K.look.cover == .vinyl ? 0 : 1) {
                K.look.cover = $0 == 0 ? .vinyl : .rounded
                K.nav.settingsChanged()
            }
        }
        VStack(alignment: .leading, spacing: 6) {
            segments([tr("Complete"), tr("Minimal")], minimal ? 1 : 0) {
                if ($0 == 1) != K.look.minimal { K.prefs.toggled("minimal", $0 == 1) }
            }
            Text(minimal ? tr("Nothing moves: light, for older devices and long batteries.") : tr("Animations, visualizer and DJ Mixer: everything Kalulu can do."))
                .font(.system(size: 12.5 * big)).foregroundStyle(colors.onSurfaceVariant)
        }
        SettingSeeds(chosen: K.start.seed) { K.start.paint($0) }
    }

    @ViewBuilder
    private var sound: some View {
        // Per preparare i passaggi il DJ scarica e analizza i brani.
        let modes: [K.Transition] = K.look.minimal ? [.none, .crossfade] : [.none, .crossfade, .dj]
        let names = [tr("None"), tr("Crossfade"), "DJ Mixer"]
        segments(Array(names.prefix(modes.count)), modes.firstIndex(of: K.mix.mode) ?? modes.count - 1) {
            K.mix.mode = modes[$0]
            K.nav.settingsChanged()
        }
        if let quality = step.rows.first {
            VStack(alignment: .leading, spacing: 7) {
                caption(tr("Audio quality"))
                segments(quality)
            }
        }
    }

    // MARK: I servizi

    private var services: some View {
        let discord = K.presence.name.isEmpty ? "Discord" : K.presence.name
        return GlassEffectContainer(spacing: 2) {
            LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: 7), count: 3), spacing: 7) {
                service("YouTube Music", "logo-youtube-music", K.accounts.google, .google)
                service("Spotify", "logo-spotify", K.accounts.spotify, .spotify)
                service("Discord", "logo-discord", K.presence.signed ? discord : "", .discord)
                service("Last.fm", "logo-lastfm", K.accounts.lastfm, .lastfm)
                service("ListenBrainz", "logo-listenbrainz", K.accounts.listenbrainz, .listenbrainz)
                service("Sonosphere", "waveform.circle.fill", K.accounts.sonosphere, .sonosphere)
                // Si entra con un account di Bluesky.
                service("teal.fm", "logo-bluesky", K.accounts.teal, .teal)
                service("NetEase", "logo-netease", K.accounts.netease, .netease)
                service("QQ Music", "music.note", K.accounts.qqmusic, .qqmusic)
            }
        }
    }

    /// Chi è collegato si scollega dalle impostazioni, non per sbaglio da qui.
    private func service(_ title: String, _ icon: String, _ who: String, _ dialog: K.Dialog) -> some View {
        let on = !who.isEmpty
        return Button {
            if on { return }
            if dialog == .discord { return K.presence.login() }
            K.accounts.error = ""
            K.nav.dialog = dialog
        } label: {
            VStack(spacing: 5) {
                SetupIcon(name: icon, size: 22).foregroundStyle(on ? colors.onPrimary : colors.primary)
                Text(on ? who : title).font(.system(size: 12 * min(big, 1.4), weight: .semibold)).lineLimit(1).minimumScaleFactor(0.7)
                    .foregroundStyle(on ? colors.onPrimary : colors.onSurface)
            }
            .padding(.horizontal, 4)
            .frame(maxWidth: .infinity, minHeight: max(52, 57 * unit) * min(1.4, max(1, letters)))
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .glass(on ? colors.primary : colors.containerHigh, in: .rect(cornerRadius: on ? Radius.large : 18))
        .accessibilityLabel(on ? title + ": " + who : title)
        .accessibilityAddTraits(on ? .isSelected : [])
    }
}

/// Una scelta fra poche: riempie la riga in parti uguali. Le forme sono quelle di Material 3, il vetro quello di iOS.
private struct Segments: View {
    let options: [String]
    let chosen: Int
    let tall: CGFloat
    let letters: CGFloat
    let pick: (Int) -> Void
    @Environment(\.colors) private var colors

    var body: some View {
        GlassEffectContainer(spacing: 2) {
            HStack(spacing: 5) { ForEach(options.indices, id: \.self) { one($0) } }
        }
        .animation(K.look.minimal ? nil : .snappy(duration: 0.25), value: chosen)
    }

    private func one(_ i: Int) -> some View {
        let on = i == chosen
        return Button { pick(i) } label: {
            Text(options[i]).font(.system(size: letters, weight: .semibold)).lineLimit(2).minimumScaleFactor(0.7).multilineTextAlignment(.center)
                .foregroundStyle(on ? colors.onPrimary : colors.onSurface)
                .padding(.horizontal, 6)
                .frame(maxWidth: .infinity)
                .frame(height: tall)
                .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .glass(on ? colors.primary : colors.containerHigh, in: shape(i, on))
        .accessibilityAddTraits(on ? .isSelected : [])
    }

    private func shape(_ i: Int, _ on: Bool) -> UnevenRoundedRectangle {
        let inner = on ? tall / 2 : 10
        let left = i == 0 ? tall / 2 : inner
        let right = i == options.count - 1 ? tall / 2 : inner
        return UnevenRoundedRectangle(topLeadingRadius: left, bottomLeadingRadius: left, bottomTrailingRadius: right, topTrailingRadius: right)
    }
}

/// Un elenco lungo, come i paesi: si scorre nel suo riquadro e si apre su quello scelto.
private struct LongChoice: View {
    let setting: K.Setting
    let letters: CGFloat
    let done: () -> Void
    @Environment(\.colors) private var colors

    var body: some View {
        VStack(spacing: 8) {
            HStack {
                Text(setting.title).foregroundStyle(colors.primary)
                Spacer(minLength: 8)
                Text(setting.shown).foregroundStyle(colors.onSurface)
            }
            .font(.system(size: letters - 1, weight: .semibold))
            .padding(.horizontal, 4)
            ScrollViewReader { scroll in
                ScrollView {
                    LazyVStack(spacing: 4) { ForEach(setting.options.indices, id: \.self) { row($0) } }.padding(6)
                }
                .onAppear { scroll.scrollTo(setting.chosen, anchor: .center) }
            }
            .frame(height: 200)
            .background(colors.containerHigh)
            .clipShape(.rect(cornerRadius: Radius.medium))
        }
    }

    private func row(_ i: Int) -> some View {
        let on = i == setting.chosen
        return Button {
            K.prefs.picked(setting.id, i)
            done()
        } label: {
            HStack {
                Text(setting.options[i]).font(.system(size: letters)).multilineTextAlignment(.leading)
                Spacer(minLength: 8)
                if on { Image(systemName: "checkmark").font(.system(size: 14, weight: .bold)).accessibilityHidden(true) }
            }
            .foregroundStyle(on ? colors.onSecondaryContainer : colors.onSurface)
            .padding(.horizontal, 14)
            .frame(minHeight: 44)
            .background(on ? colors.secondaryContainer : .clear, in: .rect(cornerRadius: 14))
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .id(i)
        .accessibilityAddTraits(on ? .isSelected : [])
    }
}

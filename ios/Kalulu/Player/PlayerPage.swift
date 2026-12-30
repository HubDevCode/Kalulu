import SwiftUI

/// Il lettore a tutto schermo. Il videoclip in grande e il visualizer gli stanno sopra, così le finestre dal basso
/// continuano ad aprirsi.
struct PlayerPage: View {
    @Environment(Look.self) private var look
    @Environment(Player.self) private var player
    @Environment(\.dismiss) private var dismiss
    @Environment(\.colorScheme) private var scheme

    var body: some View {
        // Sopra al Canvas e al video le scritte restano chiare.
        let dark = K.player.canvasOn || K.cinema.open
        ZStack {
            if K.cinema.open { CinemaView().transition(.opacity) } else { PlayerStage().transition(.opacity) }
            if K.show.full { VisualizerPage().transition(.opacity) }
        }
        .animation(.easeInOut(duration: 0.3), value: K.cinema.open)
        .animation(.easeInOut(duration: 0.3), value: K.show.full)
        .environment(\.colors, dark ? look.night : look.palette)
        .environment(\.colorScheme, dark ? .dark : scheme)
        .interactiveDismissDisabled(K.cinema.open || K.show.full)
        // Finita la coda, o aperta un'altra pagina dal motore, il lettore se ne va.
        .onChange(of: player.song == nil) { _, empty in if empty { dismiss() } }
        .onChange(of: K.nav.expanded) { _, up in if !up { dismiss() } }
    }
}

private struct PlayerStage: View {
    @Environment(\.colors) private var colors
    @Environment(\.dismiss) private var dismiss
    @Environment(Player.self) private var player
    @Environment(Nav.self) private var nav
    /// Con VoiceOver i comandi non spariscono da soli.
    @Environment(\.accessibilityVoiceOverEnabled) private var talking
    @State private var pull = Pull()
    /// Quanto è largo lo schermo: tanto corre una copertina per andarsene.
    @State private var wide: CGFloat = 400
    @State private var touches = 0

    /// Di quanto il dito ha spostato un brano. Arrivato quello nuovo non vale più.
    private struct Pull {
        var song = ""
        var by: CGFloat = 0

        func of(_ song: Song) -> CGFloat { song.id == self.song ? by : 0 }
    }

    private var filmed: Bool { K.player.canvasOn }
    /// Resta solo il Canvas, con titolo e barra: si tocca, o arriva da sé dopo tre secondi.
    private var bare: Bool { filmed && K.player.canvasBare }

    var body: some View {
        if let song = player.song {
            VStack(spacing: 0) {
                if !bare {
                    top.transition(.opacity)
                    if K.player.hasVideo { ModeSwitch().padding(.top, 10).transition(.opacity) }
                }
                Spacer(minLength: 8)
                if !bare, K.look.lineShown, K.look.lineAbove, K.lyrics.synced { CurrentLine().padding(.bottom, 8) }
                if filmed {
                    Color.clear.contentShape(.rect)
                        .onTapGesture { strip(!bare) }
                        .gesture(change(song), isEnabled: K.mini.swipeCover)
                        .accessibilityElement()
                        .accessibilityLabel("Canvas")
                        .accessibilityAddTraits(.isButton)
                } else {
                    stage(song)
                }
                Spacer(minLength: 8)
                if bare, K.lyrics.synced { CurrentLine().padding(.bottom, 14) }
                titles(song)
                Timeline().padding(.top, 14)
                if !bare {
                    VStack(spacing: 0) {
                        Transport().padding(.top, 10)
                        if !K.devices.elsewhere.isEmpty { RemoteVolume().padding(.top, 12) }
                        bottom.padding(.top, 16)
                        lyrics.padding(.top, 14)
                    }
                    .transition(.opacity.combined(with: .offset(y: 30)))
                }
            }
            .padding(.bottom, bare ? 12 : 0)
            .padding(.horizontal, 20)
            .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { wide = $0 }
            .background {
                ZStack {
                    if filmed { CanvasBack(song: song, other: beside(song), shift: pull.of(song)).transition(.opacity) } else { Backdrop(song: song).transition(.opacity) }
                }
                .ignoresSafeArea()
            }
            .animation(.easeInOut(duration: 0.3), value: filmed)
            .animation(.easeInOut(duration: 0.3), value: bare)
            .statusBarHidden(bare)
            .simultaneousGesture(TapGesture().onEnded { touches += 1 })
            .task(id: Quiet(song: song.id, touches: touches, on: quiet)) {
                guard quiet, !talking else { return }
                try? await Task.sleep(for: .seconds(3))
                if !Task.isCancelled { strip(true) }
            }
            .onChange(of: song.id) { pull = Pull() }
            .overlay { if K.tilt.open { Zoomed(song: song) } }
            .persistentSystemOverlays(.hidden)
        }
    }

    /// Che cosa fa ripartire i tre secondi.
    private struct Quiet: Hashable {
        let song: String
        let touches: Int
        let on: Bool
    }

    private var quiet: Bool { filmed && K.player.playing && !bare && !K.show.full && !K.tilt.open && nav.sheet == nil }

    private func strip(_ on: Bool) { K.player.canvasBare = on }

    private var top: some View {
        HStack {
            RoundButton(tr("Close"), icon: "chevron.down") { dismiss() }
            Spacer()
            Text(K.devices.elsewhere.isEmpty ? tr("Now playing") : trf("On %@", K.devices.elsewhere)).font(.system(size: 15, weight: .semibold)).foregroundStyle(colors.onSurface).lineLimit(1)
            Spacer()
            RoundButton(tr("More"), icon: "ellipsis") { K.nav.openPlayerMenu(0, 0) }
        }
        .padding(.top, 6)
    }

    // MARK: La copertina e il trascinamento

    /// Il brano che arriva da quella parte mentre si trascina.
    private func beside(_ song: Song) -> Song? {
        let by = pull.of(song)
        let other = by < 0 ? K.player.after : K.player.before
        return by == 0 || other.title.isEmpty ? nil : Song(other)
    }

    private func stage(_ song: Song) -> some View {
        GeometryReader { area in
            let side = min(area.size.width, area.size.height)
            let shift = pull.of(song)
            ZStack {
                if let other = beside(song) {
                    cover(other, side).offset(x: shift + (shift < 0 ? wide : -wide)).opacity(clear(wide - abs(shift)))
                }
                Group {
                    if K.player.videoOn, K.player.video.shown { video } else { cover(song, side, live: true) }
                }
                .id(song.id)
                .transition(.asymmetric(insertion: .scale(scale: 0.9).combined(with: .opacity), removal: .opacity))
                .offset(x: shift)
                .opacity(clear(shift))
            }
            .frame(width: area.size.width, height: area.size.height)
            .contentShape(.rect)
            .onTapGesture(perform: zoom)
            .gesture(change(song), isEnabled: K.mini.swipeCover)
        }
        // Trascinata, la copertina nuova è già al suo posto.
        .animation(pull.by == 0 ? .spring(duration: 0.45) : nil, value: song.id)
        .accessibilityElement(children: K.player.videoOn ? .contain : .ignore)
        .accessibilityLabel(song.title + ", " + song.artist)
        .accessibilityAction(named: tr("Enlarge the cover"), zoom)
    }

    private func clear(_ far: CGFloat) -> Double { max(0, 1 - Double(abs(far) / max(1, wide)) * 0.7) }

    private func zoom() {
        guard K.look.coverZoom, !(K.player.videoOn && K.player.video.shown) else { return }
        withAnimation(.spring(duration: 0.45, bounce: 0.2)) { K.tilt.open = true }
    }

    @ViewBuilder
    private func cover(_ song: Song, _ side: CGFloat, live: Bool = false) -> some View {
        if K.look.cover == .vinyl {
            Vinyl(song: song, live: live).frame(width: side * 0.86, height: side * 0.86).offset(x: -side * 0.04)
        } else {
            Face(song: song, side: 360).frame(width: side * 0.94, height: side * 0.94).clipShape(.rect(cornerRadius: Radius.sheet))
                .modifier(Leaning(on: live && K.look.coverLive))
                .shadow(color: .black.opacity(0.35), radius: 24, y: 12)
        }
    }

    private var video: some View {
        PictureView(picture: K.player.video, mode: .fit)
            .clipShape(.rect(cornerRadius: Radius.medium))
            .overlay(alignment: .bottomTrailing) {
                Button { K.cinema.start() } label: {
                    Image(systemName: "arrow.up.left.and.arrow.down.right").font(.system(size: 14, weight: .bold)).foregroundStyle(.white)
                        .frame(width: 44, height: 36)
                        .background(.black.opacity(0.45), in: .capsule)
                        .padding(8)
                }
                .buttonStyle(.plain)
                .accessibilityLabel(tr("Full screen"))
            }
    }

    /// Di lato cambia brano. In giù lo chiude iOS, che riporta il lettore nel mini.
    private func change(_ song: Song) -> some Gesture {
        DragGesture(minimumDistance: 16)
            .onChanged { move in
                let by = move.translation
                if pull.by != 0 || abs(by.width) > abs(by.height) { pull = Pull(song: song.id, by: by.width) }
            }
            .onEnded { move in
                guard pull.by != 0 else { return }
                let (by, speed) = (move.translation.width, move.velocity.width)
                let far = min(80, wide * 0.22) * CGFloat(K.mini.reach)
                guard beside(song) != nil, abs(by) > far || abs(speed) > 600 && speed * by > 0 else { return back() }
                let way: CGFloat = by < 0 ? -1 : 1
                withAnimation(.easeOut(duration: 0.22)) { pull.by = way * wide } completion: { K.player.change(by < 0 ? 1 : -1) }
                // Se il brano non cambia, per esempio perché è ricominciato, si torna al posto.
                Task {
                    try? await Task.sleep(for: .seconds(0.9))
                    if pull.song == song.id, abs(pull.by) == wide { back() }
                }
            }
    }

    private func back() { withAnimation(.spring(duration: 0.4)) { pull = Pull() } }

    // MARK: Sotto alla copertina

    private func titles(_ song: Song) -> some View {
        HStack(spacing: 10) {
            if filmed {
                Button { if K.look.coverZoom { withAnimation(.spring(duration: 0.45, bounce: 0.2)) { K.tilt.open = true } } } label: {
                    Cover(song: song, side: 60).frame(width: 56, height: 56).clipShape(.rect(cornerRadius: Radius.medium))
                }
                .buttonStyle(.plain)
                .accessibilityLabel(tr("Enlarge the cover"))
                .padding(.trailing, 2)
            }
            VStack(alignment: .leading, spacing: 3) {
                Text(song.title).font(.system(size: 24, weight: .bold)).foregroundStyle(colors.onSurface).lineLimit(1).minimumScaleFactor(0.75)
                Singer(size: 16, ink: colors.primary)
            }
            Spacer(minLength: 0)
            if !bare {
                GlassEffectContainer(spacing: 8) {
                    HStack(spacing: 8) {
                        RoundButton(tr("Share"), icon: "square.and.arrow.up") { K.nav.share(song.item) }
                        RoundButton(tr("Like"), icon: player.liked ? "heart.fill" : "heart", on: player.liked) { K.player.like() }
                    }
                }
                .animation(.snappy, value: player.liked)
            }
        }
        .sensoryFeedback(.impact, trigger: player.liked)
    }

    private var bottom: some View {
        let away = !K.devices.elsewhere.isEmpty
        return GlassEffectContainer(spacing: 8) {
            HStack(spacing: 8) {
                if !K.look.minimal {
                    Button { nav.open(.dj) } label: {
                        Label("DJ", systemImage: "headphones").font(.system(size: 15, weight: .semibold)).foregroundStyle(colors.onSecondaryContainer).padding(.horizontal, 18).frame(height: 44)
                    }
                    .buttonStyle(.plain)
                    .glass(colors.secondaryContainer)
                }
                Spacer()
                if K.look.castButton || away { RoundButton(tr("Devices"), icon: "airplayaudio", on: away) { nav.sheet = .dialog(.devices) } }
                RoundButton(tr("Sleep timer"), icon: "moon.fill", on: !K.sound.sleepLeft.isEmpty) { nav.sheet = .dialog(.sleep) }
                RoundButton(tr("Queue"), icon: "list.bullet") { nav.sheet = .queue }
            }
        }
    }

    /// Il testo che si affaccia dal fondo: si tocca o si tira su.
    private var lyrics: some View {
        let place = K.lyrics.align == 0 ? Alignment.leading : K.lyrics.align == 1 ? .center : .trailing
        return Button { nav.sheet = .lyrics } label: {
            VStack(spacing: 4) {
                Capsule().fill(colors.onSecondaryContainer.opacity(0.5)).frame(width: 32, height: 4)
                if K.look.lyricsLabel { Text(tr("Lyrics")).font(.system(size: 12, weight: .semibold)).opacity(0.75).frame(maxWidth: .infinity, alignment: place) }
                Text(Sung.strip).font(.system(size: 16, weight: .bold)).lineLimit(1).contentTransition(.opacity).frame(maxWidth: .infinity, alignment: place)
            }
            .animation(.easeInOut(duration: 0.25), value: Sung.strip)
            .foregroundStyle(colors.onSecondaryContainer)
            .padding(.horizontal, 20)
            .padding(.top, 8)
            .padding(.bottom, 14)
            .frame(maxWidth: .infinity, minHeight: 64, alignment: .top)
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .glass(colors.secondaryContainer.opacity(0.8), in: .rect(cornerRadius: Radius.panel))
        .simultaneousGesture(DragGesture(minimumDistance: 20).onEnded { if $0.translation.height < -30 { nav.sheet = .lyrics } })
        .accessibilityLabel(tr("Lyrics"))
        .accessibilityValue(Sung.strip)
    }
}

// MARK: I pezzi

/// La riga che si sta cantando, secondo il motore.
@MainActor
enum Sung {
    private static func words(_ i: Int) -> String {
        guard K.lyrics.verses.indices.contains(i) else { return "" }
        return K.lyrics.verses[i].gap ? "•  •  •" : K.lyrics.verses[i].text
    }

    /// Vuota prima della prima parola.
    static var line: String { K.lyrics.synced ? words(K.lyrics.line) : "" }
    /// Quella in fondo al lettore: c'è sempre, o dice perché il testo non c'è.
    static var strip: String { K.lyrics.verses.isEmpty ? K.lyrics.note : words(max(0, K.lyrics.line)) }
}

/// Va a capo, e il posto di due righe c'è sempre: così il resto non balla.
private struct CurrentLine: View {
    @Environment(\.colors) private var colors

    var body: some View {
        let line = Sung.line
        Text(line)
            .font(.system(size: 18, weight: .bold))
            .foregroundStyle(colors.onSurface)
            .multilineTextAlignment(.center)
            .lineLimit(3)
            .contentTransition(.opacity)
            .frame(maxWidth: .infinity, minHeight: 48)
            .animation(.easeInOut(duration: 0.4), value: line)
    }
}

/// Il nome sotto al titolo, o come va il caricamento. Un artista apre la sua pagina, di più si scelgono.
struct Singer: View {
    let size: CGFloat
    let ink: Color
    /// Prima di aprire: per chiudere ciò che sta sopra alla pagina.
    var opening: () -> Void = {}

    var body: some View {
        let note = K.player.note
        Button { opening(); K.singers.ask() } label: {
            Text(note.isEmpty ? K.player.song.artist : note).font(.system(size: size)).foregroundStyle(ink).lineLimit(1).contentShape(.rect)
        }
        .buttonStyle(.plain)
        .allowsHitTesting(note.isEmpty && K.singers.some)
    }
}

/// Canzone o videoclip.
private struct ModeSwitch: View {
    var body: some View {
        Picker(tr("Video"), selection: Binding { K.player.videoOn } set: { K.player.showVideo($0) }) {
            Image(systemName: "music.note").accessibilityLabel(tr("Song")).tag(false)
            Image(systemName: "play.rectangle.fill").accessibilityLabel(tr("Video")).tag(true)
        }
        .pickerStyle(.segmented)
        .frame(width: 112)
        .overlay(alignment: .trailing) { if K.player.videoOn, K.player.videoBusy { LoadingShape(size: 26).offset(x: 36) } }
    }
}

/// Il volume dell'apparecchio su cui suona: quello di questo telefono lo fanno i suoi tasti.
private struct RemoteVolume: View {
    @Environment(\.colors) private var colors

    var body: some View {
        HStack(spacing: 12) {
            Image(systemName: "speaker.fill")
            Slider(value: Binding { K.player.volume } set: { K.player.volume = $0; K.player.setVolume($0) }, in: 0...1).accessibilityLabel(tr("Volume"))
            Image(systemName: "speaker.wave.3.fill")
        }
        .font(.system(size: 13))
        .foregroundStyle(colors.onSurfaceVariant)
        .tint(colors.primary)
    }
}

/// L'indicatore di caricamento del colore che serve.
struct Loading: View {
    let size: CGFloat
    let ink: Color

    var body: some View { LoadingShape(size: size).transformEnvironment(\.colors) { $0.primary = ink } }
}

/// Un'immagine del motore che riempie il posto che le si dà, senza sporgere.
struct Filled: View {
    let picture: Picture

    var body: some View { Color.clear.overlay { PictureView(picture: picture) }.clipped() }
}

/// La copertina di un brano; quella del brano in ascolto si muove, se ce n'è una animata.
struct Face: View {
    let song: Song
    let side: CGFloat

    var body: some View {
        if K.player.film.shown, song.id == K.player.song.id { Filled(picture: K.player.film) } else { Cover(song: song, side: side) }
    }
}

/// Tiene il conto dei gradi di ciò che gira: fermandosi resta dov'è, ripartendo non salta.
struct Spun<Content: View>: View {
    let on: Bool
    /// Secondi per un giro.
    let pace: Double
    @ViewBuilder let content: (Double) -> Content
    @State private var turned = 0.0
    @State private var since: Date?

    private func angle(_ now: Date) -> Double { turned + (since.map { max(0, now.timeIntervalSince($0)) } ?? 0) / pace * 360 }

    var body: some View {
        TimelineView(.animation(minimumInterval: 1 / 30, paused: !on)) { clock in content(angle(clock.date)) }
            .onChange(of: on, initial: true) { _, on in
                let now = Date.now
                turned = angle(now).truncatingRemainder(dividingBy: 360)
                since = on ? now : nil
            }
    }
}

/// Si inclina col telefono: i gradi li dice il motore, che ascolta i sensori solo quando serve.
private struct Leaning: ViewModifier {
    let on: Bool

    func body(content: Content) -> some View {
        content
            .rotation3DEffect(.degrees(on ? K.tilt.y : 0), axis: (x: 0, y: 1, z: 0))
            .rotation3DEffect(.degrees(on ? K.tilt.x : 0), axis: (x: 1, y: 0, z: 0))
    }
}

/// Il Canvas dietro al lettore, con l'ombra che tiene leggibili le scritte. Finché non arriva c'è la copertina.
private struct CanvasBack: View {
    let song: Song
    /// Il brano che arriva mentre si trascina.
    let other: Song?
    let shift: CGFloat

    var body: some View {
        GeometryReader { area in
            let wide = area.size.width
            ZStack {
                Color.black
                if let other { Cover(song: other, side: 360).offset(x: shift + (shift < 0 ? wide : -wide)) }
                Group {
                    if K.player.canvas.shown { Filled(picture: K.player.canvas) } else { Cover(song: song, side: 360) }
                }
                .offset(x: shift)
            }
        }
        .clipped()
        .overlay {
            LinearGradient(stops: [
                .init(color: .black.opacity(0.65), location: 0), .init(color: .black.opacity(0.45), location: 0.12),
                .init(color: .black.opacity(0.2), location: 0.3), .init(color: .black.opacity(0.2), location: 0.48),
                .init(color: .black.opacity(0.65), location: 0.64), .init(color: .black.opacity(0.8), location: 1),
            ], startPoint: .top, endPoint: .bottom)
        }
        .accessibilityHidden(true)
    }
}

/// La copertina già sfocata dal motore: ce ne sono due, per sfumare dall'una all'altra. `mist` è quella tonda che
/// svanisce ai bordi.
struct Haze: View {
    var mist = false

    var body: some View {
        let even = K.player.hazeSide > 0.5
        ZStack {
            Filled(picture: mist ? K.player.mistOdd : K.player.hazeOdd).opacity(even ? 0 : 1)
            Filled(picture: mist ? K.player.mistEven : K.player.hazeEven).opacity(even ? 1 : 0)
        }
        .animation(.easeInOut(duration: 0.9), value: even)
    }
}

/// Lo sfondo del lettore: 0 sfumatura, 1 copertina sfocata, 2 liquido, 3 tinta unita.
struct Backdrop: View {
    let song: Song
    @Environment(\.colors) private var colors
    @Environment(\.accessibilityReduceMotion) private var calm

    var body: some View {
        let style = K.look.backdrop
        ZStack {
            colors.surface
            if style != 3 { LinearGradient(colors: [colors.glow, colors.surface], startPoint: .top, endPoint: .bottom) }
            if style == 1 || style == 2 {
                if !K.player.hazeOdd.shown, !K.player.hazeEven.shown {
                    Cover(song: song).blur(radius: 50, opaque: true)
                } else if style == 1 {
                    Haze()
                } else {
                    liquid
                }
                // Le scritte devono restare leggibili anche su una copertina chiara.
                LinearGradient(colors: [colors.surface.opacity(0.45), colors.surface.opacity(0.78)], startPoint: .top, endPoint: .bottom)
            }
        }
        .accessibilityHidden(true)
    }

    /// Tre macchie che girano piano, una contro l'altra: un giro ogni tre minuti.
    private var liquid: some View {
        Spun(on: K.player.playing && !calm && !K.look.minimal, pace: 180) { angle in
            GeometryReader { area in
                let (w, h) = (area.size.width, area.size.height)
                let big = max(w, h) * 1.5
                ZStack {
                    Haze().frame(width: big, height: big).rotationEffect(.degrees(angle)).position(x: w * 0.5, y: h * 0.5)
                    Haze(mist: true).frame(width: big * 0.62, height: big * 0.62).rotationEffect(.degrees(angle * -1.6)).position(x: w * 0.12, y: h * 0.2).opacity(0.7)
                    Haze(mist: true).frame(width: big * 0.7, height: big * 0.7).rotationEffect(.degrees(angle * 1.3)).position(x: w * 0.9, y: h * 0.85).opacity(0.7)
                }
            }
        }
        .clipped()
    }
}

/// Il disco col braccio che segue il minutaggio: parte dal bordo e a fine brano arriva alla copertina.
struct Vinyl: View {
    let song: Song
    /// È quello in ascolto: gli altri, che passano trascinando, stanno fermi e senza braccio.
    var live = true
    @Environment(\.colors) private var colors
    @Environment(Player.self) private var player

    var body: some View {
        let on = live && player.playing
        GeometryReader { area in
            let d = min(area.size.width, area.size.height)
            ZStack {
                Circle().fill(RadialGradient(stops: [
                    .init(color: colors.surface, location: 0), .init(color: Color(hex: 0x0B0A0A), location: 0.6), .init(color: colors.containerHigh, location: 1),
                ], center: .center, startRadius: 0, endRadius: d / 2))
                Circle().stroke(colors.primary.opacity(0.25), lineWidth: 1)
                ForEach([0.93, 0.84, 0.76, 0.68, 0.6, 0.52], id: \.self) { part in
                    Circle().stroke(colors.primary.opacity(0.28), lineWidth: 1).frame(width: d * part, height: d * part)
                }
                // 33 giri al minuto sarebbero 198 gradi al secondo: qui 180, come nel resto di Kalulu.
                Spun(on: on && !K.look.minimal, pace: 2) { angle in
                    Face(song: song, side: 180).frame(width: d * 0.44, height: d * 0.44).clipShape(.circle).rotationEffect(.degrees(angle))
                }
                if live, K.look.coverLive { Gleam().clipShape(.circle) }
                Circle().fill(colors.surface).frame(width: d * 0.03, height: d * 0.03)
                if live {
                    TimelineView(.animation(minimumInterval: 0.5, paused: !on)) { clock in
                        Arm(down: on ? 1 : 0, progress: player.progress(at: clock.date), metal: Color(hex: 0xCFD0D6), head: colors.primary)
                            .animation(.easeInOut(duration: 0.45), value: on)
                    }
                }
            }
            .frame(width: d, height: d)
            .shadow(color: .black.opacity(0.4), radius: 20, y: 10)
        }
        .aspectRatio(1, contentMode: .fit)
    }

    /// Sul vinile, che resta piatto, scorre solo la luce.
    private struct Gleam: View {
        var body: some View {
            let band: Double = 0.5 + K.tilt.y * 0.024 - K.tilt.x * 0.015
            let middle = min(0.95, max(0.05, band))
            LinearGradient(stops: [
                .init(color: .clear, location: max(0, middle - 0.22)), .init(color: .white.opacity(0.25), location: middle), .init(color: .clear, location: min(1, middle + 0.22)),
            ], startPoint: UnitPoint(x: 0, y: 0.25), endPoint: UnitPoint(x: 1, y: 0.75))
            .allowsHitTesting(false)
        }
    }

    /// Si anima solo l'alzata: il minutaggio cambia di continuo.
    private struct Arm: View, Animatable {
        var down: Double
        var progress: Double
        let metal, head: Color

        var animatableData: Double {
            get { down }
            set { down = newValue }
        }

        var body: some View {
            Canvas { context, size in
                // Il disegno è largo due volte il disco, perché il perno sporge.
                let d = Double(size.width) / 2
                let reach: Double = 0.62 - (0.14 + 0.24 * progress) * down
                let bend: Double = (0.7008 - reach * reach) / 0.698
                let swing: Double = 147.91 * Double.pi / 180 - acos(min(1, max(-1, bend)))
                let pivot = CGPoint(x: d / 2 + d * 1.04, y: d / 2 + d * 0.2)
                let elbow = CGPoint(x: Double(pivot.x) + cos(swing) * d * 0.49, y: Double(pivot.y) + sin(swing) * d * 0.49)
                let bent: Double = swing + 22 * Double.pi / 180
                let tip = CGPoint(x: Double(elbow.x) + cos(bent) * d * 0.08, y: Double(elbow.y) + sin(bent) * d * 0.08)
                context.stroke(Path { $0.move(to: pivot); $0.addLine(to: elbow) }, with: .color(metal), style: StrokeStyle(lineWidth: d * 0.014, lineCap: .round))
                context.stroke(Path { $0.move(to: elbow); $0.addLine(to: tip) }, with: .color(head), lineWidth: d * 0.036)
                let round = { (part: Double) -> Path in
                    let side: Double = d * part
                    return Path(ellipseIn: CGRect(x: Double(pivot.x) - side / 2, y: Double(pivot.y) - side / 2, width: side, height: side))
                }
                context.fill(round(0.11), with: .color(metal))
                context.fill(round(0.055), with: .color(Color(hex: 0x77787E)))
            }
            .modifier(Doubled())
            .allowsHitTesting(false)
        }
    }

    /// Dà a chi sta dentro il doppio del posto, senza spostare ciò che c'è attorno.
    private struct Doubled: ViewModifier {
        func body(content: Content) -> some View {
            GeometryReader { area in
                content.frame(width: area.size.width * 2, height: area.size.height * 2).position(x: area.size.width / 2, y: area.size.height / 2)
            }
        }
    }
}

/// La copertina ingrandita, che si inclina col telefono e sotto al dito, con la luce che ci scorre sopra.
private struct Zoomed: View {
    let song: Song
    @State private var lean = CGSize.zero

    private func close() { withAnimation(.spring(duration: 0.4)) { K.tilt.open = false } }

    var body: some View {
        let (x, y) = (K.tilt.x - lean.height / 8, K.tilt.y + lean.width / 8)
        ZStack {
            Rectangle().fill(.ultraThinMaterial).ignoresSafeArea().onTapGesture(perform: close)
            GeometryReader { area in
                let side = max(0, min(area.size.width, area.size.height) - 40)
                Face(song: song, side: 360)
                    .frame(width: side, height: side)
                    .overlay {
                        LinearGradient(colors: [.clear, .white.opacity(0.35), .clear], startPoint: .topLeading, endPoint: .bottomTrailing)
                            .offset(x: y * 16, y: x * -16)
                            .blendMode(.plusLighter)
                    }
                    .clipShape(.rect(cornerRadius: Radius.sheet))
                    .rotation3DEffect(.degrees(y), axis: (x: 0, y: 1, z: 0))
                    .rotation3DEffect(.degrees(x), axis: (x: 1, y: 0, z: 0))
                    .shadow(color: .black.opacity(0.5), radius: 40, y: 20)
                    .position(x: area.size.width / 2, y: area.size.height / 2)
                    .gesture(DragGesture().onChanged { lean = $0.translation }.onEnded { _ in withAnimation(.spring(duration: 0.6, bounce: 0.4)) { lean = .zero } })
                    .onTapGesture(perform: close)
            }
        }
        .transition(.opacity.combined(with: .scale(scale: 0.9)))
        .accessibilityAddTraits(.isModal)
        .accessibilityAction(.escape, close)
    }
}

// MARK: I comandi

/// Riproduzione casuale, indietro, play, avanti, ripeti: gocce di vetro che si fondono quando si toccano.
struct Transport: View {
    @Environment(\.colors) private var colors
    @Environment(Player.self) private var player

    var body: some View {
        let mono = K.look.mono
        let square = player.playing || K.look.squarePlay
        let ink = mono ? colors.surface : colors.onPrimary
        let turns = K.player.repeat
        GlassEffectContainer(spacing: 14) {
            HStack(spacing: 14) {
                RoundButton(tr("Shuffle"), icon: "shuffle", size: 46, on: K.player.shuffle) { K.player.toggleShuffle() }
                Step(tr("Previous"), icon: "backward.end.fill", by: -1)
                Button { K.player.toggle() } label: {
                    ZStack {
                        if K.player.waiting {
                            Loading(size: 56, ink: ink)
                        } else {
                            Image(systemName: player.playing ? "pause.fill" : "play.fill").font(.system(size: 30, weight: .bold)).foregroundStyle(ink).contentTransition(.symbolEffect(.replace))
                        }
                    }
                    .frame(width: 78, height: 78)
                }
                .buttonStyle(.plain)
                .glass(mono ? colors.onSurface : colors.primary, in: .rect(cornerRadius: square ? 24 : 39))
                .accessibilityLabel(player.playing ? tr("Pause") : tr("Play"))
                Step(tr("Next"), icon: "forward.end.fill", by: 1)
                RoundButton(turns == 2 ? tr("Repeat song") : tr("Repeat"), icon: turns == 2 ? "repeat.1" : "repeat", size: 46, on: turns > 0) { K.player.cycleRepeat() }
            }
        }
        .animation(.spring(duration: 0.35, bounce: 0.3), value: square)
        .animation(.snappy, value: K.player.shuffle)
        .animation(.snappy, value: turns)
        .sensoryFeedback(.impact, trigger: player.playing)
    }

    /// Un tocco può spostare e basta, negli episodi; tenuto premuto cambia brano sempre.
    private struct Step: View {
        let label, icon: String
        let by: Int
        @State private var held = false

        init(_ label: String, icon: String, by: Int) { (self.label, self.icon, self.by) = (label, icon, by) }

        var body: some View {
            RoundButton(label, icon: icon, size: 56) {
                if held { held = false } else { K.player.skip(by) }
            }
            .simultaneousGesture(LongPressGesture(minimumDuration: 0.5).onEnded { _ in
                held = true
                K.nav.buzz()
                K.player.change(by)
                // Se il dito se ne va altrove il tasto non scatta: non deve restare muto.
                Task {
                    try? await Task.sleep(for: .seconds(1))
                    held = false
                }
            })
        }
    }
}

/// La barra del tempo: un'onda che scorre finché suona e si distende in pausa.
struct Timeline: View {
    @Environment(\.colors) private var colors
    @Environment(Player.self) private var player
    /// Dove tiene il dito, da 0 a 1.
    @State private var held: Double?
    @State private var height = 1.0

    var body: some View {
        let wavy = K.look.wavy && !K.look.minimal
        TimelineView(.animation(minimumInterval: wavy ? nil : 0.2, paused: !player.playing)) { clock in
            let progress = held ?? player.progress(at: clock.date)
            HStack(spacing: 10) {
                time(progress * player.length)
                GeometryReader { area in
                    Bar(progress: progress, height: wavy ? height : 0, phase: clock.date.timeIntervalSinceReferenceDate * 40, thick: K.look.thickness, ink: K.look.mono ? colors.onSurface : colors.primary, rest: colors.secondaryContainer)
                        .contentShape(.rect)
                        .gesture(DragGesture(minimumDistance: 0)
                            .onChanged {
                                held = min(1, max(0, $0.location.x / area.size.width))
                                if !K.player.dragging { K.player.dragging = true }
                            }
                            .onEnded { _ in
                                K.player.dragging = false
                                if let held { player.seek(held * player.length) }
                                held = nil
                            })
                }
                .frame(height: 32)
                time(Double(K.player.seconds))
            }
            .accessibilityElement()
            .accessibilityLabel(tr("Position"))
            .accessibilityValue(clock_(progress * player.length))
            .accessibilityAdjustableAction { K.player.jump($0 == .increment ? 10 : -10) }
        }
        .onChange(of: player.playing, initial: true) { _, on in withAnimation(.easeInOut(duration: 0.4)) { height = on ? 1 : 0 } }
        .sensoryFeedback(.selection, trigger: held == nil)
    }

    /// `clock` qui dentro è l'ora del fotogramma.
    private func clock_(_ seconds: Double) -> String { Kalulu.clock(seconds) }

    private func time(_ seconds: Double) -> some View {
        Text(clock_(seconds)).font(.system(size: 12).monospacedDigit()).foregroundStyle(colors.onSurfaceVariant).frame(minWidth: 34)
    }

    private struct Bar: View, Animatable {
        let progress: Double
        var height: Double
        let phase, thick: Double
        let ink, rest: Color

        var animatableData: Double {
            get { height }
            set { height = newValue }
        }

        var body: some View {
            Canvas { context, size in
                let (x, middle, shift) = (Double(size.width) * progress, Double(size.height) / 2, phase.truncatingRemainder(dividingBy: 40))
                let style = StrokeStyle(lineWidth: thick, lineCap: .round, lineJoin: .round)
                if x - 8 > 2 {
                    let wave = Path { path in
                        for at in stride(from: thick / 2, through: x - 8, by: 2) {
                            // Vicino alle estremità l'onda si spegne.
                            let edge: Double = min(1, at / 12, max(0, x - 8 - at) / 12)
                            let turn: Double = (at + shift) / 40 * 2 * Double.pi
                            let to = CGPoint(x: at, y: middle + sin(turn) * 3 * height * edge)
                            if path.isEmpty { path.move(to: to) } else { path.addLine(to: to) }
                        }
                    }
                    context.stroke(wave, with: .color(ink), style: style)
                }
                if x + 8 < size.width - thick {
                    context.stroke(Path { $0.move(to: CGPoint(x: x + 8, y: middle)); $0.addLine(to: CGPoint(x: size.width - thick / 2, y: middle)) }, with: .color(rest), style: style)
                }
                context.fill(Path(roundedRect: CGRect(x: x - 2, y: middle - 10, width: 4, height: 20), cornerRadius: 2), with: .color(ink))
            }
        }
    }
}

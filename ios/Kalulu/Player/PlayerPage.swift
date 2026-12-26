import AVFoundation
import SwiftUI

/// Il lettore a tutto schermo.
struct PlayerPage: View {
    @Environment(Look.self) private var look
    @Environment(Player.self) private var player
    @Environment(Prefs.self) private var prefs

    var body: some View {
        // Il Canvas sta al posto della copertina; col videoclip acceso si vede quello.
        let filmed = prefs.flag("canvas") && !player.video && player.song?.hasCanvas == true
        PlayerStage(filmed: filmed)
            .environment(\.colors, filmed ? look.night : look.palette)
            .environment(\.colorScheme, filmed ? .dark : scheme)
    }

    @Environment(\.colorScheme) private var scheme
}

private struct PlayerStage: View {
    let filmed: Bool
    @Environment(\.colors) private var colors
    @Environment(\.dismiss) private var dismiss
    @Environment(Player.self) private var player
    @Environment(Library.self) private var library
    @Environment(Nav.self) private var nav
    @Environment(Prefs.self) private var prefs
    @State private var pull: CGFloat = 0
    @State private var zoomed = false
    @State private var show = false
    /// Resta solo il Canvas, con titolo e barra: si tocca, o arriva da sé dopo tre secondi.
    @State private var bare = false
    /// Con VoiceOver i comandi non spariscono da soli.
    @Environment(\.accessibilityVoiceOverEnabled) private var talking

    var body: some View {
        if let song = player.song {
            VStack(spacing: 0) {
                if !bare {
                    top(song).transition(.opacity)
                    Picker(tr("Song or video"), selection: Bindable(player).video.animation(.snappy)) {
                        Image(systemName: "music.note").accessibilityLabel(tr("Song")).tag(false)
                        Image(systemName: "play.rectangle.fill").accessibilityLabel(tr("Video")).tag(true)
                    }
                    .pickerStyle(.segmented)
                    .frame(width: 112)
                    .padding(.top, 10)
                    .transition(.opacity)
                }
                Spacer(minLength: 8)
                if !bare, prefs.flag("line-shown"), prefs.flag("line-above") { CurrentLine().padding(.bottom, 8) }
                if filmed {
                    Color.clear.contentShape(.rect)
                        .onTapGesture { strip(!bare) }
                        .gesture(change, isEnabled: prefs.flag("swipe-cover"))
                        .accessibilityElement()
                        .accessibilityLabel("Canvas")
                        .accessibilityAddTraits(.isButton)
                } else {
                    stage(song)
                }
                Spacer(minLength: 8)
                if bare { CurrentLine().foregroundStyle(colors.onSurface).padding(.bottom, 14) }
                titles(song)
                Timeline().padding(.top, 14)
                if !bare {
                    VStack(spacing: 0) {
                        Transport().padding(.top, 10)
                        bottom.padding(.top, 16)
                        lyrics.padding(.top, 14)
                    }
                    .transition(.opacity.combined(with: .offset(y: 30)))
                }
            }
            .padding(.bottom, bare ? 12 : 0)
            .padding(.horizontal, 20)
            .background {
                Group { if filmed { CanvasBack(song: song).id(song.id) } else { Backdrop(song: song) } }.transition(.opacity).ignoresSafeArea()
            }
            .animation(.easeInOut(duration: 0.3), value: filmed)
            .statusBarHidden(bare)
            .task(id: Quiet(song: song.id, on: filmed && player.playing && !bare && !show && nav.sheet == nil)) {
                guard filmed, player.playing, !bare, !show, nav.sheet == nil, !talking else { return }
                try? await Task.sleep(for: .seconds(3))
                if !Task.isCancelled { strip(true) }
            }
            .onChange(of: filmed) { _, on in if !on { strip(false) } }
            .onChange(of: player.playing) { _, on in if !on { strip(false) } }
            .overlay { if zoomed { Zoomed(song: song) { withAnimation(.spring(duration: 0.4)) { zoomed = false } } } }
            .fullScreenCover(isPresented: $show) { VisualizerPage() }
            .persistentSystemOverlays(.hidden)
        }
    }

    /// Che cosa fa ripartire i tre secondi.
    private struct Quiet: Hashable {
        let song: String
        let on: Bool
    }

    private func strip(_ on: Bool) {
        withAnimation(.easeInOut(duration: 0.3)) { bare = on }
    }

    private func top(_ song: Song) -> some View {
        HStack {
            RoundButton(tr("Close"), icon: "chevron.down") { dismiss() }
            Spacer()
            Text(player.device.map { trf("On %@", $0.name) } ?? tr("Now playing")).font(.system(size: 15, weight: .semibold)).foregroundStyle(colors.onSurface)
            Spacer()
            Menu {
                SongMenu(song: song)
                Section {
                    Button(tr("Listen together"), systemImage: "person.2") { nav.open(.together) }
                    Button(tr("Equalizer"), systemImage: "slider.vertical.3") { nav.open(.equalizer) }
                    Button("Visualizer", systemImage: "waveform") { show = true }
                    Button(tr("Speed and pitch"), systemImage: "speedometer") { nav.sheet = .tempo }
                    Button(tr("Sleep timer"), systemImage: "moon") { nav.sheet = .sleep }
                }
            } label: {
                Image(systemName: "ellipsis").font(.system(size: 18, weight: .semibold)).foregroundStyle(colors.onSurface).frame(width: 44, height: 44)
            }
            .glass(in: Circle())
            .accessibilityLabel(tr("More"))
        }
        .padding(.top, 6)
    }

    private func stage(_ song: Song) -> some View {
        GeometryReader { area in
            let side = min(area.size.width, area.size.height)
            Group {
                if player.video {
                    Cover(song: song).aspectRatio(16 / 9, contentMode: .fit).clipShape(.rect(cornerRadius: Radius.medium))
                } else if prefs.pick("cover") == 1 {
                    Vinyl(song: song).frame(width: side * 0.86, height: side * 0.86).offset(x: -side * 0.04)
                } else {
                    Cover(song: song).frame(width: side * 0.94, height: side * 0.94).clipShape(.rect(cornerRadius: Radius.sheet))
                        .shadow(color: .black.opacity(0.35), radius: 24, y: 12)
                }
            }
            .id(song.id)
            .transition(.asymmetric(insertion: .scale(scale: 0.9).combined(with: .opacity), removal: .opacity))
            .offset(x: pull)
            .rotationEffect(.degrees(pull / 40))
            .frame(width: area.size.width, height: area.size.height)
            .contentShape(.rect)
            .onTapGesture { if prefs.flag("cover-zoom"), !player.video { withAnimation(.spring(duration: 0.45, bounce: 0.2)) { zoomed = true } } }
            .gesture(change, isEnabled: prefs.flag("swipe-cover"))
        }
        .animation(.spring(duration: 0.45), value: song.id)
        .accessibilityElement()
        .accessibilityLabel(song.title + ", " + song.artist)
    }

    /// Di lato cambia brano. In giù lo chiude iOS, che riporta il lettore nel mini.
    private var change: some Gesture {
        DragGesture(minimumDistance: 16)
            .onChanged { move in
                if pull != 0 || abs(move.translation.width) > abs(move.translation.height) { pull = move.translation.width }
            }
            .onEnded { move in
                let far = 160 - prefs.number("swipe")
                if move.translation.width < -far { player.skip(1) } else if move.translation.width > far { player.skip(-1) }
                withAnimation(.spring(duration: 0.4)) { pull = 0 }
            }
    }

    private func titles(_ song: Song) -> some View {
        HStack(spacing: 10) {
            if filmed { Cover(song: song).frame(width: 56, height: 56).clipShape(.rect(cornerRadius: Radius.medium)).padding(.trailing, 2) }
            VStack(alignment: .leading, spacing: 3) {
                Text(song.title).font(.system(size: 24, weight: .bold)).foregroundStyle(colors.onSurface).lineLimit(1).minimumScaleFactor(0.75)
                Button(song.artist) { nav.open(.collection(song.artistItem)) }.buttonStyle(.plain).font(.system(size: 16)).foregroundStyle(colors.onSurfaceVariant).lineLimit(1)
            }
            Spacer(minLength: 0)
            GlassEffectContainer(spacing: 8) {
                HStack(spacing: 8) {
                    RoundButton(tr("Share"), icon: "square.and.arrow.up") { nav.sheet = .share(song) }
                    RoundButton(tr("Like"), icon: library.isLiked(song) ? "heart.fill" : "heart", on: library.isLiked(song)) { withAnimation(.snappy) { library.like(song) } }
                }
            }
        }
        .sensoryFeedback(.impact, trigger: library.isLiked(song))
    }

    private var bottom: some View {
        GlassEffectContainer(spacing: 8) {
            HStack(spacing: 8) {
                Button { nav.open(.dj) } label: {
                    Label("DJ", systemImage: "headphones").font(.system(size: 15, weight: .semibold)).foregroundStyle(colors.onSecondaryContainer).padding(.horizontal, 18).frame(height: 44)
                }
                .buttonStyle(.plain)
                .glass(colors.secondaryContainer)
                Spacer()
                if prefs.flag("cast-button") { RoundButton(tr("Devices"), icon: "airplayaudio", on: player.device != nil) { nav.sheet = .devices } }
                RoundButton(tr("Sleep timer"), icon: "moon.fill", on: player.sleepAt != nil || player.sleepsAfterSong) { nav.sheet = .sleep }
                RoundButton(tr("Queue"), icon: "list.bullet") { nav.sheet = .queue }
            }
        }
    }

    /// Il testo che si affaccia dal fondo: si tocca o si tira su.
    private var lyrics: some View {
        Button { nav.sheet = .lyrics } label: {
            VStack(alignment: .leading, spacing: 4) {
                Capsule().fill(colors.onSecondaryContainer.opacity(0.5)).frame(width: 32, height: 4).frame(maxWidth: .infinity)
                if prefs.flag("lyrics-label") { Text(tr("Lyrics")).font(.system(size: 12, weight: .semibold)).opacity(0.75) }
                if prefs.flag("line-shown"), !prefs.flag("line-above") { CurrentLine() }
            }
            .foregroundStyle(colors.onSecondaryContainer)
            .padding(.horizontal, 20)
            .padding(.top, 8)
            .padding(.bottom, 14)
            .frame(maxWidth: .infinity, minHeight: 64, alignment: .topLeading)
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .glass(colors.secondaryContainer.opacity(0.8), in: .rect(cornerRadius: Radius.panel))
        .simultaneousGesture(DragGesture(minimumDistance: 20).onEnded { if $0.translation.height < -30 { nav.sheet = .lyrics } })
        .accessibilityLabel(tr("Lyrics"))
    }
}

/// La riga che si sta cantando.
private struct CurrentLine: View {
    @Environment(\.colors) private var colors
    @Environment(Player.self) private var player

    var body: some View {
        TimelineView(.periodic(from: .now, by: 0.2)) { clock in
            let now = player.position(at: clock.date)
            let line = player.verses.last { $0.start <= now && !$0.gap }?.text ?? player.verses.first { !$0.gap }?.text ?? tr("No lyrics")
            Text(line).font(.system(size: 16, weight: .bold)).lineLimit(1).id(line).transition(.opacity).animation(.easeInOut(duration: 0.25), value: line)
        }
    }
}

/// Il Canvas dietro al lettore, con l'ombra che tiene leggibili le scritte.
private struct CanvasBack: View {
    let song: Song
    @Environment(Player.self) private var player

    var body: some View {
        Color.black
            .overlay {
                if let film = song.film {
                    Film(url: film, playing: player.playing)
                } else if let asset = song.filmAsset {
                    Image(asset).resizable().scaledToFill()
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

/// Un filmato muto che ricomincia da capo.
private struct Film: UIViewRepresentable {
    let url: URL
    let playing: Bool

    final class Screen: UIView {
        override static var layerClass: AnyClass { AVPlayerLayer.self }
        let player = AVQueuePlayer()
        var looper: AVPlayerLooper?
    }

    func makeUIView(context: Context) -> Screen {
        let screen = Screen()
        screen.player.isMuted = true
        // Lo schermo si spegne come sempre: è uno sfondo.
        screen.player.preventsDisplaySleepDuringVideoPlayback = false
        screen.looper = AVPlayerLooper(player: screen.player, templateItem: AVPlayerItem(url: url))
        if let layer = screen.layer as? AVPlayerLayer { (layer.player, layer.videoGravity) = (screen.player, .resizeAspectFill) }
        return screen
    }

    func updateUIView(_ screen: Screen, context: Context) {
        if playing { screen.player.play() } else { screen.player.pause() }
    }
}

/// Lo sfondo del lettore.
struct Backdrop: View {
    let song: Song
    @Environment(\.colors) private var colors
    @Environment(Player.self) private var player
    @Environment(Prefs.self) private var prefs
    @Environment(\.accessibilityReduceMotion) private var calm

    var body: some View {
        ZStack {
            colors.surface
            switch prefs.pick("backdrop") {
            case 0:
                LinearGradient(colors: [colors.glow, colors.surface], startPoint: .top, endPoint: .bottom)
            case 1:
                Cover(song: song).blur(radius: 50, opaque: true)
                LinearGradient(colors: [colors.surface.opacity(0.45), colors.surface.opacity(0.78)], startPoint: .top, endPoint: .bottom)
            case 3:
                EmptyView()
            default:
                liquid
                LinearGradient(colors: [colors.surface.opacity(0.45), colors.surface.opacity(0.78)], startPoint: .top, endPoint: .bottom)
            }
        }
    }

    /// Due copertine sfocate che girano piano una contro l'altra: un giro ogni tre minuti.
    private var liquid: some View {
        TimelineView(.animation(minimumInterval: 1 / 30, paused: !player.playing || calm)) { clock in
            let angle = clock.date.timeIntervalSinceReferenceDate / 180 * 360
            GeometryReader { area in
                let side = max(area.size.width, area.size.height) * 1.3
                ZStack {
                    Cover(song: song).frame(width: side, height: side).rotationEffect(.degrees(angle))
                    Cover(song: song).frame(width: side * 0.8, height: side * 0.8).clipShape(.circle).rotationEffect(.degrees(-angle * 2)).offset(x: side * 0.2, y: side * 0.15).opacity(0.7)
                }
                .blur(radius: 70, opaque: true)
                .position(x: area.size.width / 2, y: area.size.height / 2)
            }
        }
    }
}

/// Il disco col braccio che segue il minutaggio: parte dal bordo e a fine brano arriva alla copertina.
struct Vinyl: View {
    let song: Song
    @Environment(\.colors) private var colors
    @Environment(Player.self) private var player
    @State private var turned = 0.0
    @State private var since = Date.now

    var body: some View {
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
                TimelineView(.animation(paused: !player.playing)) { clock in
                    // 33 giri al minuto sarebbero 198 gradi al secondo: qui 180, come nel resto di Kalulu.
                    let angle = turned + (player.playing ? max(0, clock.date.timeIntervalSince(since)) * 180 : 0)
                    Cover(song: song).frame(width: d * 0.44, height: d * 0.44).clipShape(.circle).rotationEffect(.degrees(angle))
                }
                Circle().fill(colors.surface).frame(width: d * 0.03, height: d * 0.03)
                TimelineView(.periodic(from: .now, by: 0.5)) { clock in
                    Arm(down: player.playing ? 1 : 0, progress: player.progress(at: clock.date), metal: Color(hex: 0xCFD0D6), head: colors.primary)
                        .animation(.easeInOut(duration: 0.45), value: player.playing)
                }
            }
            .frame(width: d, height: d)
            .shadow(color: .black.opacity(0.4), radius: 20, y: 10)
        }
        .aspectRatio(1, contentMode: .fit)
        .onChange(of: player.playing) { _, on in
            if on { since = .now } else { turned = (turned + Date.now.timeIntervalSince(since) * 180).truncatingRemainder(dividingBy: 360) }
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

/// La copertina ingrandita, che si inclina sotto al dito con la luce che ci scorre sopra.
private struct Zoomed: View {
    let song: Song
    let close: () -> Void
    @State private var lean = CGSize.zero

    var body: some View {
        ZStack {
            Rectangle().fill(.ultraThinMaterial).ignoresSafeArea().onTapGesture(perform: close)
            GeometryReader { area in
                let side = area.size.width - 40
                Cover(song: song)
                    .frame(width: side, height: side)
                    .overlay {
                        LinearGradient(colors: [.clear, .white.opacity(0.35), .clear], startPoint: .topLeading, endPoint: .bottomTrailing)
                            .offset(x: lean.width * 2, y: lean.height * 2)
                            .blendMode(.plusLighter)
                    }
                    .clipShape(.rect(cornerRadius: Radius.sheet))
                    .rotation3DEffect(.degrees(lean.width / 8), axis: (x: 0, y: 1, z: 0))
                    .rotation3DEffect(.degrees(-lean.height / 8), axis: (x: 1, y: 0, z: 0))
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

/// Riproduzione casuale, indietro, play, avanti, ripeti: gocce di vetro che si fondono quando si toccano.
struct Transport: View {
    @Environment(\.colors) private var colors
    @Environment(Player.self) private var player
    @Environment(Prefs.self) private var prefs

    var body: some View {
        let mono = prefs.flag("mono")
        let square = player.playing || prefs.flag("square-play")
        GlassEffectContainer(spacing: 14) {
            HStack(spacing: 14) {
                RoundButton(tr("Shuffle"), icon: "shuffle", size: 46, on: player.shuffled) { withAnimation(.snappy) { player.shuffle() } }
                RoundButton(tr("Previous"), icon: "backward.end.fill", size: 56) { player.skip(-1) }
                Button { withAnimation(.spring(duration: 0.35, bounce: 0.3)) { player.toggle() } } label: {
                    Image(systemName: player.playing ? "pause.fill" : "play.fill")
                        .font(.system(size: 30, weight: .bold))
                        .foregroundStyle(mono ? colors.surface : colors.onPrimary)
                        .contentTransition(.symbolEffect(.replace))
                        .frame(width: 78, height: 78)
                }
                .buttonStyle(.plain)
                .glass(mono ? colors.onSurface : colors.primary, in: .rect(cornerRadius: square ? 24 : 39))
                .accessibilityLabel(player.playing ? tr("Pause") : tr("Play"))
                RoundButton(tr("Next"), icon: "forward.end.fill", size: 56) { player.skip(1) }
                RoundButton(tr("Repeat"), icon: player.repeating == .one ? "repeat.1" : "repeat", size: 46, on: player.repeating != .off) { withAnimation(.snappy) { player.cycleRepeat() } }
            }
        }
        .sensoryFeedback(.impact, trigger: player.playing)
    }
}

/// La barra del tempo: un'onda che scorre finché suona e si distende in pausa.
struct Timeline: View {
    @Environment(\.colors) private var colors
    @Environment(Player.self) private var player
    @Environment(Prefs.self) private var prefs
    /// Dove tiene il dito, da 0 a 1.
    @State private var held: Double?
    @State private var height = 1.0

    var body: some View {
        TimelineView(.animation(minimumInterval: nil, paused: !player.playing && held == nil && height == 0)) { clock in
            let progress = held ?? player.progress(at: clock.date)
            HStack(spacing: 10) {
                time(progress * player.length)
                GeometryReader { area in
                    Bar(progress: progress, height: prefs.pick("slider") == 0 ? height : 0, phase: clock.date.timeIntervalSinceReferenceDate * 40, thick: prefs.number("thickness"), ink: colors.primary, rest: colors.secondaryContainer)
                        .contentShape(.rect)
                        .gesture(DragGesture(minimumDistance: 0)
                            .onChanged { held = min(1, max(0, $0.location.x / area.size.width)) }
                            .onEnded { _ in
                                if let held { player.seek(held * player.length) }
                                held = nil
                            })
                }
                .frame(height: 32)
                time(player.length)
            }
            .accessibilityElement()
            .accessibilityLabel(tr("Position"))
            .accessibilityValue(clock_(progress * player.length))
            .accessibilityAdjustableAction { direction in
                player.seek(player.position() + (direction == .increment ? 10 : -10))
            }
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

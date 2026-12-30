import SwiftUI

/// Com'è andata col coniglio: il brano riconosciuto, quelli possibili, o niente.
struct MatchView: View {
    /// Quanto posto c'è: se basta, tutto sta in mezzo.
    let tall: CGFloat
    @Environment(\.colors) private var colors
    @Environment(\.accessibilityReduceMotion) private var still
    @State private var top = ScrollPosition(edge: .top)

    var body: some View {
        ScrollView {
            VStack(spacing: 24) {
                if K.match.state != 1 { lost } else {
                    if K.match.unsure { guesses } else { found }
                    again
                    if !K.match.unsure, !K.match.others.isEmpty { others }
                }
            }
            .frame(maxWidth: 460)
            .padding(.vertical, 24)
            .frame(maxWidth: .infinity, minHeight: tall)
        }
        .scrollPosition($top)
        .scrollIndicators(.hidden)
    }

    // MARK: Trovato

    private var found: some View {
        let song = Song(K.match.song)
        return VStack(spacing: 14) {
            Label(K.match.sure.isEmpty ? tr("Match found") : trf("%@ match", K.match.sure), systemImage: "checkmark")
                .font(.system(size: 14, weight: .semibold))
                .foregroundStyle(colors.onSecondaryContainer)
                .padding(.horizontal, 12)
                .padding(.vertical, 6)
                .background(colors.secondaryContainer, in: .rect(cornerRadius: 10))
            Cover(song: song, side: 210).frame(width: 210, height: 210).clipShape(.rect(cornerRadius: Radius.sheet)).shadow(color: Color(hex: song.tint).opacity(0.5), radius: 30)
            VStack(spacing: 4) {
                Text(song.title).font(.system(size: 24, weight: .bold)).foregroundStyle(colors.onSurface).accessibilityAddTraits(.isHeader)
                Button(song.artist) { K.nav.showArtists(song.item) }
                    .font(.system(size: 16, weight: .medium))
                    .foregroundStyle(colors.primary)
                    .disabled(!K.match.playable)
                if !K.match.album.isEmpty { note(K.match.album) }
                if !K.match.playable, !K.match.resolving { note(tr("I can't find this song on YouTube Music")).padding(.top, 8) }
            }
            .buttonStyle(.plain)
            .multilineTextAlignment(.center)
            .padding(.horizontal, 24)
            actions(song)
        }
    }

    @ViewBuilder private func actions(_ song: Song) -> some View {
        if K.match.resolving {
            HStack(spacing: 10) {
                LoadingShape(size: 24)
                note(tr("Looking for it on YouTube Music…"))
            }
            .frame(minHeight: 46)
        } else if K.match.playable {
            GlassEffectContainer(spacing: 10) {
                HStack(spacing: 10) {
                    WideButton(tr("Play on Kalulu"), icon: "play.fill", main: true) { K.match.play() }
                    RoundButton(tr("Like"), icon: K.match.liked ? "heart.fill" : "heart", size: 46, on: K.match.liked) { K.match.like() }
                    RoundButton(tr("Add to a playlist"), icon: "text.badge.plus", size: 46) {
                        K.nav.subject = song.item
                        K.nav.menuOpened()
                        K.nav.dialog = .playlist
                    }
                }
            }
        } else {
            WideButton(tr("Search in Kalulu"), icon: "magnifyingglass", main: true) { K.match.search() }
        }
    }

    private var again: some View {
        GlassEffectContainer(spacing: 10) {
            HStack(spacing: 10) {
                WideButton(K.match.scanned ? tr("Scan another") : tr("Listen again"), icon: K.match.scanned ? "camera.fill" : "mic.fill") { K.match.again() }
                RoundButton(tr("Close"), icon: "xmark", size: 46) { K.match.close() }
            }
        }
    }

    // MARK: Altri possibili

    private var guesses: some View {
        VStack(spacing: 6) {
            Text(tr("It could be one of these")).font(.system(size: 22, weight: .bold)).foregroundStyle(colors.onSurface).accessibilityAddTraits(.isHeader)
            note(tr("I'm not sure. Tap the one you had in mind."))
            SongList(songs: K.match.others.boxes) { pick($0) }.padding(.top, 14)
        }
        .multilineTextAlignment(.center)
    }

    /// Toccandone uno prende il posto di quello grande, che è il numero zero.
    private var others: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text(tr("It could also be")).font(.system(size: 15, weight: .semibold)).foregroundStyle(colors.primary).padding(.horizontal, 16).accessibilityAddTraits(.isHeader)
            SongList(songs: K.match.others.boxes) { pick($0 + 1) }
        }
    }

    private func pick(_ at: Int) {
        K.match.pick(at)
        withAnimation(still ? nil : .snappy) { top.scrollTo(edge: .top) }
    }

    // MARK: Niente

    private var lost: some View {
        VStack(spacing: 12) {
            Bunny(ink: colors.onPrimaryContainer).frame(width: 236).frame(width: 184, height: 184).background(colors.primaryContainer, in: Circle())
            Text(K.match.state == 3 ? tr("Recognition error") : tr("No match")).font(.system(size: 22, weight: .bold)).foregroundStyle(colors.onSurface).accessibilityAddTraits(.isHeader)
            note(K.match.message)
            GlassEffectContainer(spacing: 10) {
                HStack(spacing: 10) {
                    WideButton(tr("Try again"), icon: "mic.fill", main: true) { K.match.again() }
                    WideButton(tr("Close"), icon: "xmark") { K.match.close() }
                }
            }
            .padding(.top, 8)
        }
        .multilineTextAlignment(.center)
        .padding(.horizontal, 24)
    }

    private func note(_ text: String) -> some View {
        Text(text).font(.system(size: 14)).foregroundStyle(colors.onSurfaceVariant)
    }
}

/// Il lettore dei codici: le barre di Spotify e i QR delle stanze.
struct ScanView: View {
    let tall: CGFloat
    @Environment(\.colors) private var colors

    private var title: String {
        switch K.scan.phase {
        case 1: tr("Looking for it…")
        case 2: tr("No code read")
        default: tr("Scan a code")
        }
    }

    private var note: String {
        switch K.scan.phase {
        case 0: tr("The bars next to Spotify's logo, or the QR of a Listen Together room")
        case 2: K.scan.message
        default: ""
        }
    }

    var body: some View {
        let height = min(420, max(120, tall - 280))
        let width = max(260, height * 0.82)
        VStack(spacing: 12) {
            VStack(spacing: 4) {
                Text(title).font(.system(size: 22, weight: .bold)).foregroundStyle(colors.onSurface).accessibilityAddTraits(.isHeader)
                if !note.isEmpty { Text(note).font(.system(size: 14)).foregroundStyle(colors.onSurfaceVariant) }
            }
            .multilineTextAlignment(.center)
            .padding(.horizontal, 24)
            VStack(spacing: 5) {
                // Mai a filo dei bordi dello schermo.
                Finder().frame(maxWidth: width).frame(height: height).padding(.horizontal, 32)
                ScanBars()
            }
            ways
        }
        .frame(maxHeight: .infinity)
        .sensoryFeedback(.error, trigger: K.scan.phase) { _, now in now == 2 }
    }

    private var ways: some View {
        let failed = K.scan.phase == 2
        return GlassEffectContainer(spacing: 8) {
            VStack(spacing: 8) {
                HStack(spacing: 8) {
                    if failed { WideButton(tr("Try again"), icon: "camera.fill", main: true) { K.scan.start() } }
                    WideButton(tr("Choose an image"), icon: "photo", main: !failed) { K.scan.choose() }.disabled(K.scan.phase == 1).opacity(K.scan.phase == 1 ? 0.5 : 1)
                }
                WideButton(tr("Listen instead"), icon: "mic.fill") {
                    K.scan.leave()
                    K.scan.listen()
                }
            }
        }
    }
}

/// Il riquadro con ciò che vede la fotocamera.
private struct Finder: View {
    @Environment(\.colors) private var colors

    var body: some View {
        let (phase, picture) = (K.scan.phase, K.scan.picture)
        let shape = RoundedRectangle(cornerRadius: Radius.large, style: .continuous)
        ZStack {
            colors.containerHigh
            // Riempie il riquadro senza allargarlo.
            Color.clear.overlay { PictureView(picture: picture) }.clipped().opacity(phase == 0 ? 1 : 0.4)
            if phase == 1 || (phase == 0 && !K.scan.live) { LoadingShape(size: 56) }
            if phase == 2, !picture.shown { Image(systemName: "camera.fill").font(.system(size: 36)).foregroundStyle(colors.onSurfaceVariant) }
        }
        .clipShape(shape)
        .overlay { shape.stroke(phase == 1 ? colors.primary : phase == 2 ? colors.outlineVariant : colors.onSurface, lineWidth: 3) }
        .overlay(alignment: .topLeading) { RoundButton(tr("Close"), icon: "xmark") { K.scan.leave() }.padding(12) }
        .overlay(alignment: .topTrailing) {
            if K.scan.hasTorch, K.scan.live {
                RoundButton(tr("Flashlight"), icon: K.scan.torch ? "flashlight.on.fill" : "flashlight.off.fill", on: K.scan.torch) {
                    K.scan.torch.toggle()
                    K.scan.light(K.scan.torch)
                }
                .padding(12)
            }
        }
        .animation(.snappy, value: phase)
    }
}

/// Le barrette sotto al riquadro, come quelle di un codice: si muovono mentre cerca.
private struct ScanBars: View {
    @Environment(\.colors) private var colors

    var body: some View {
        let (searching, moving) = (K.scan.phase == 1, K.scan.live || K.scan.phase == 1)
        let ink = searching ? colors.primary : K.scan.phase == 2 ? colors.outlineVariant : colors.onSurface
        TimelineView(.animation(minimumInterval: 1 / 30, paused: !moving)) { clock in
            let time = clock.date.timeIntervalSinceReferenceDate.truncatingRemainder(dividingBy: 3600)
            HStack(spacing: 5) {
                ForEach(0..<11) { i in
                    let turn: Double = time * (searching ? 8.7 : 3.1) + Double(i) * 1.17
                    let beat: Double = moving ? 0.5 + 0.5 * sin(turn) : 0.6
                    let far: Double = 1 - Double(abs(i - 5)) / 6.5
                    Capsule().fill(ink).frame(width: 4, height: 4 + 25 * far * (0.45 + 0.55 * beat))
                }
            }
            .frame(height: 30)
        }
        .accessibilityHidden(true)
    }
}

/// Tutti i brani riconosciuti, divisi per giorno.
struct RecognizedSheet: View {
    @Environment(\.colors) private var colors

    var body: some View {
        SheetPage(title: tr("Recognized songs")) {
            ScrollView {
                if K.match.days.isEmpty { Nothing(title: tr("No songs recognized yet"), note: tr("Songs you identify will show up here.")) }
                LazyVStack(alignment: .leading, spacing: 3) {
                    ForEach(K.match.days, id: \.title) { day in
                        Text(day.title).font(.system(size: 15, weight: .semibold)).foregroundStyle(colors.primary).padding(.top, 16).padding(.bottom, 4).accessibilityAddTraits(.isHeader)
                        ForEach(day.rows, id: \.key) { row($0, first: $0 == day.rows.first, last: $0 == day.rows.last) }
                    }
                }
                .padding(.horizontal, 16)
                .padding(.bottom, 16)
            }
        }
        .onAppear { K.match.load() }
    }

    /// Non è una `SongRow`: di questi il motore conosce la chiave e non il brano, quindi niente menu e niente coda.
    private func row(_ one: K.Played, first: Bool, last: Bool) -> some View {
        HStack(spacing: 4) {
            Button { K.match.playPast(one.key) } label: {
                HStack(spacing: 12) {
                    Artwork(song: Song(one.song), size: 48)
                    VStack(alignment: .leading, spacing: 2) {
                        Text(one.song.title).font(.system(size: 15, weight: .semibold)).foregroundStyle(colors.onSurface)
                        Text(one.song.artist).font(.system(size: 13)).foregroundStyle(colors.onSurfaceVariant)
                    }
                    .lineLimit(1)
                    Spacer(minLength: 0)
                    Text(one.when).font(.system(size: 12).monospacedDigit()).foregroundStyle(colors.onSurfaceVariant)
                }
                .contentShape(.rect)
            }
            Button { withAnimation(.snappy) { K.match.forget(one.key) } } label: {
                Image(systemName: "xmark").font(.system(size: 14, weight: .semibold)).foregroundStyle(colors.onSurfaceVariant).frame(width: 40, height: 44).contentShape(.rect)
            }
            .accessibilityLabel(tr("Remove"))
        }
        .buttonStyle(.plain)
        .padding(.leading, 8)
        .frame(minHeight: 64)
        .background(colors.containerHigh.opacity(0.6), in: UnevenRoundedRectangle(topLeadingRadius: first ? 20 : 4, bottomLeadingRadius: last ? 20 : 4, bottomTrailingRadius: last ? 20 : 4, topTrailingRadius: first ? 20 : 4))
    }
}

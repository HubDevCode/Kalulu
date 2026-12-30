import SwiftUI

/// Il mini lettore: sta nel posto che iOS 26 gli tiene sopra alla barra, e scorrendo ci si infila dentro.
/// Le scelte sono quelle di `mini.slint`: espressivo, moderno o vintage, coi loro tasti e sfondi.
struct MiniPlayer: View {
    let open: () -> Void
    @Environment(\.colors) private var colors
    @Environment(\.tabViewBottomAccessoryPlacement) private var placement
    @Environment(Player.self) private var player
    @State private var pull = CGSize.zero

    private var small: Bool { placement == .inline }
    private var ink: Color { Color(hex: K.mini.ink) }

    var body: some View {
        if let song = player.song {
            HStack(spacing: 10) {
                art(song)
                words(song)
                Spacer(minLength: 0)
                keys
            }
            .padding(.leading, small ? 8 : 10)
            .padding(.trailing, 8)
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .background { back(song) }
            .overlay(alignment: .bottom) { if K.mini.kind == .vintage { line } }
            .offset(pull)
            .contentShape(.rect)
            .onTapGesture(perform: open)
            .gesture(drag)
            .animation(.snappy, value: song.id)
            .accessibilityElement(children: .contain)
            .accessibilityAction(named: tr("Open the player"), open)
        }
    }

    private func words(_ song: Song) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            Text(song.title).font(.system(size: small ? 13 : 15, weight: K.mini.kind == .vintage ? .bold : .semibold)).foregroundStyle(ink)
            if !small { Text(under(song)).font(.system(size: 12)).foregroundStyle(ink.opacity(0.7)) }
        }
        .lineLimit(1)
        .id(song.id)
        .transition(.opacity)
    }

    private func under(_ song: Song) -> String {
        if !K.player.note.isEmpty { return K.player.note }
        return K.devices.elsewhere.isEmpty ? song.artist : trf("On %@", K.devices.elsewhere)
    }

    @ViewBuilder
    private func back(_ song: Song) -> some View {
        let tint = Color(hex: song.tint)
        if K.mini.flat {
            Color(hex: K.mini.fill).opacity(0.5)
        } else if K.mini.back == .blurred {
            Haze().overlay(.black.opacity(0.45))
        } else if K.mini.back == .gradient {
            LinearGradient(colors: [tint, tint.mix(with: .black, by: 0.4), .black], startPoint: .leading, endPoint: .trailing).overlay(.black.opacity(0.15))
        } else {
            Color.black
        }
    }

    // MARK: La copertina

    private func art(_ song: Song) -> some View {
        let size: CGFloat = small ? 30 : 38
        let kind = K.mini.kind
        let plays = kind == .modern || kind == .expressive && K.mini.tapCover
        return ZStack {
            switch kind {
            case .modern:
                Sleeve(song: song).frame(width: size - 4, height: size - 4)
                    .overlay {
                        if K.player.waiting || K.mini.guest || !K.player.playing { Color.black.opacity(0.4) }
                        if K.player.waiting {
                            Loading(size: 22, ink: .white)
                        } else if K.mini.guest || !K.player.playing {
                            Image(systemName: PlayKey.icon).font(.system(size: 13, weight: .bold)).foregroundStyle(.white)
                        }
                    }
                    .clipShape(.circle)
                ring.frame(width: size + 2, height: size + 2)
            case .vintage:
                Sleeve(song: song).frame(width: size, height: size).clipShape(.rect(cornerRadius: 8))
            case .expressive:
                spun(song).frame(width: size, height: size).overlay { if K.player.waiting { Loading(size: 22, ink: K.mini.ring ? .white : ink) } }
                if K.mini.ring, K.player.seconds > 0 { ring.frame(width: size + 6, height: size + 6) }
            }
        }
        .contentShape(.circle)
        .onTapGesture { if plays { K.mini.pressPlay() } else { open() } }
        .accessibilityElement()
        .accessibilityLabel(plays ? PlayKey.label : tr("Open the player"))
        .accessibilityAddTraits(.isButton)
    }

    /// Il biscotto gira in venti secondi: gira la forma e non il disegno, che resta dritto.
    @ViewBuilder
    private func spun(_ song: Song) -> some View {
        if K.mini.cookie {
            Spun(on: K.mini.spin && K.player.playing && !K.look.minimal, pace: 20) { angle in
                Face(song: song, side: 48).clipShape(Cookie().rotation(.degrees(angle)))
            }
        } else {
            Face(song: song, side: 48).clipShape(.circle)
        }
    }

    private var ring: some View {
        TimelineView(.animation(minimumInterval: 0.25, paused: !K.player.playing)) { clock in
            ZStack {
                Circle().stroke(ink.opacity(0.2), lineWidth: 2.5)
                Circle().trim(from: 0, to: player.progress(at: clock.date)).stroke(K.mini.expressive ? ink : colors.primary, style: StrokeStyle(lineWidth: 2.5, lineCap: .round)).rotationEffect(.degrees(-90))
            }
        }
        .accessibilityHidden(true)
    }

    /// Vintage: quanto è già scaricato e quanto se n'è sentito.
    private var line: some View {
        TimelineView(.animation(minimumInterval: 0.25, paused: !K.player.playing)) { clock in
            GeometryReader { area in
                ZStack(alignment: .leading) {
                    ink.opacity(0.08)
                    colors.primary.opacity(0.38).frame(width: area.size.width * min(1, max(0, K.mini.loaded)))
                    colors.primary.frame(width: area.size.width * player.progress(at: clock.date))
                }
            }
        }
        .frame(height: 3)
        .accessibilityHidden(true)
    }

    // MARK: I tasti

    @ViewBuilder
    private var keys: some View {
        switch K.mini.kind {
        case .expressive:
            if small {
                if K.mini.keyPlay { play }
            } else if many > 0 {
                // Al massimo metà della pastiglia: se sono di più si scorrono.
                ScrollView(.horizontal) {
                    HStack(spacing: 6) {
                        if K.mini.keyPrevious { key(tr("Back"), "backward.fill", on: K.mini.canPrevious) { K.player.skip(-1) } }
                        if K.mini.keyPlay { play }
                        if K.mini.keyNext { next }
                        if K.mini.keyAdd { add }
                        if K.mini.keyFollow { follow }
                        if K.mini.keyLike { like }
                    }
                }
                .scrollIndicators(.hidden)
                .scrollBounceBehavior(.basedOnSize, axes: .horizontal)
                .frame(width: min(156, CGFloat(many) * 40 - 6), height: 34)
            }
        case .modern:
            if !small {
                if K.mini.add { add }
                if K.mini.follow, K.mini.canFollow { follow }
                if K.mini.like { like }
            }
        case .vintage:
            play
            if !small { next }
        }
    }

    private var many: Int { [K.mini.keyPrevious, K.mini.keyPlay, K.mini.keyNext, K.mini.keyAdd, K.mini.keyFollow, K.mini.keyLike].filter { $0 }.count }

    @ViewBuilder
    private var play: some View {
        let strong = K.mini.kind == .expressive
        // Sulla copertina dell'espressivo l'attesa si vede già.
        if K.player.waiting, !strong {
            Loading(size: 28, ink: ink).frame(width: 34, height: 34)
        } else {
            key(PlayKey.label, PlayKey.icon, main: strong) { K.mini.pressPlay() }
        }
    }

    private var next: some View { key(tr("Next"), "forward.fill", on: K.mini.canNext) { K.player.skip(1) } }

    private var add: some View { key(tr("Add to playlist"), "text.badge.plus") { K.mini.addSong() } }

    private var follow: some View {
        let on = K.mini.followed
        return key(on ? tr("Unfollow artist") : tr("Follow artist"), on ? "person.fill.checkmark" : "person.badge.plus", on: K.mini.canFollow, tint: on ? colors.primary : nil) { K.mini.toggleFollow() }
    }

    private var like: some View {
        let on = K.player.liked
        return key(tr("Like"), on ? "heart.fill" : "heart", tint: on ? Color(hex: K.mini.likeInk) : nil) { K.player.like() }
            .accessibilityAddTraits(on ? .isSelected : [])
    }

    private func key(_ label: String, _ icon: String, main: Bool = false, on: Bool = true, tint: Color? = nil, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Image(systemName: icon)
                .font(.system(size: 14, weight: .bold))
                .foregroundStyle(main ? colors.onPrimary : tint ?? ink)
                .frame(width: 34, height: 34)
                .background(main ? colors.primary : ink.opacity(0.1), in: .circle)
                .contentTransition(.symbolEffect(.replace))
        }
        .buttonStyle(.plain)
        .disabled(!on)
        .opacity(on ? 1 : 0.38)
        .accessibilityLabel(label)
    }

    /// Di lato cambia brano, in su apre il lettore, in giù lo chiude con la musica.
    private var drag: some Gesture {
        DragGesture(minimumDistance: 12)
            .onChanged { move in
                let by = move.translation
                if abs(by.width) > abs(by.height) {
                    // Solo dove c'è un brano.
                    let there = by.width < 0 ? K.mini.canNext : K.mini.hasPrevious
                    pull = CGSize(width: there ? by.width * 0.6 : 0, height: 0)
                } else {
                    pull = CGSize(width: 0, height: max(0, by.height * 0.6))
                }
            }
            .onEnded { move in
                let by = move.translation
                if abs(by.width) > abs(by.height) {
                    if abs(pull.width) > 60 * CGFloat(K.mini.reach) {
                        K.nav.buzz()
                        K.player.change(pull.width < 0 ? 1 : -1)
                    }
                } else if by.height < -24 {
                    open()
                } else if by.height > 60 {
                    K.nav.buzz()
                    K.player.close()
                }
                withAnimation(.spring(duration: 0.35)) { pull = .zero }
            }
    }
}

/// Il tasto play del mini: per gli ospiti di una stanza toglie e rimette solo la voce.
@MainActor
private enum PlayKey {
    static var label: String {
        if K.mini.guest { return K.mini.muted ? tr("Unmute") : tr("Mute") }
        return K.player.playing ? tr("Pause") : tr("Play")
    }

    static var icon: String {
        if K.mini.guest { return K.mini.muted ? "speaker.slash.fill" : "speaker.wave.2.fill" }
        return K.player.playing ? "pause.fill" : "play.fill"
    }
}

/// La copertina di Moderno e Vintage: mentre due brani si mescolano sfuma dall'uno all'altro, e se si vuole ci passa
/// il videoclip.
private struct Sleeve: View {
    let song: Song

    var body: some View {
        let live = K.mixing.live
        let other = Song(live ? K.player.before : K.player.after)
        ZStack {
            Face(song: song, side: 48)
            if K.mini.mix > 0, !other.title.isEmpty { Cover(song: other, side: 48).opacity(live ? 1 - K.mini.mix : K.mini.mix) }
            if K.mini.videos, K.player.videoOn, K.player.video.shown { Filled(picture: K.player.video) }
        }
    }
}

import SwiftUI

/// Le voci del menu di un brano o di una raccolta: le stesse di `menu.rs`, nel menu di vetro di iOS.
struct SongMenu: View {
    let song: Song
    /// Che cosa fare per toglierlo da dove si trova, se si può.
    var remove: (() -> Void)?
    @Environment(Player.self) private var player
    @Environment(Library.self) private var library
    @Environment(Nav.self) private var nav

    var body: some View {
        ControlGroup {
            if song.kind == .song {
                Button(tr("Start radio"), systemImage: "dot.radiowaves.left.and.right") { player.radio(from: song) }
            } else {
                Button(tr("Shuffle"), systemImage: "shuffle") { open { player.play($0.shuffled()) } }
            }
            Button(tr("Add to playlist"), systemImage: "text.badge.plus") { nav.sheet = .addTo(song) }
            Button(tr("Share"), systemImage: "square.and.arrow.up") { nav.sheet = .share(song) }
        }
        Section {
            Button(tr("Play next"), systemImage: "text.line.first.and.arrowtriangle.forward") { open { player.next($0) } }
            Button(tr("Add to queue"), systemImage: "text.append") { open { player.enqueue($0) } }
        }
        if let remove {
            Button(tr("Remove from playlist"), systemImage: "minus.circle", role: .destructive, action: remove)
        }
        Section {
            Button(library.pinned.contains(song) ? tr("Unpin from Quick access") : tr("Pin to Quick access"), systemImage: "pin") { library.pin(song) }
            Button(library.isLiked(song) ? tr("Remove from liked") : tr("Like"), systemImage: library.isLiked(song) ? "heart.slash" : "heart") { library.like(song) }
            Button(library.isDownloaded(song) ? tr("Remove download") : tr("Download"), systemImage: "arrow.down.circle") { library.download(song) }
            if song.kind == .song {
                Button(tr("Don't like"), systemImage: "hand.thumbsdown") { nav.say(tr("You won't hear it again")) }
            }
        }
        if song.kind == .song {
            Section {
                Button(tr("Go to artist"), systemImage: "person") { nav.open(.collection(song.artistItem)) }
                if !song.album.isEmpty {
                    Button(tr("Go to album"), systemImage: "opticaldisc") { nav.open(.collection(song.albumItem)) }
                }
            }
            Button(tr("Details"), systemImage: "info.circle") { nav.sheet = .details(song) }
        }
    }

    private func open(_ use: @escaping @MainActor ([Song]) -> Void) {
        if song.kind == .song { return use([song]) }
        Task { @MainActor in use(await player.engine.collection(song).songs) }
    }
}

extension Song {
    var artistItem: Song { Song(id: artist, title: artist, artist: tr("Artist"), kind: .artist, tint: tint, shade: shade) }
    var albumItem: Song { Song(id: "album:" + album, title: album, artist: artist, kind: .album, tint: tint, shade: shade) }
}

/// Una riga di un elenco. Il brano che suona si riempie del colore della copertina e si arrotonda.
struct SongRow: View {
    let song: Song
    var first = true
    var last = true
    var number: Int?
    /// Al posto della durata.
    var note: String?
    var picked: Bool?
    var remove: (() -> Void)?
    let action: () -> Void
    @Environment(\.colors) private var colors
    @Environment(Player.self) private var player
    @Environment(Library.self) private var library
    @Environment(Prefs.self) private var prefs
    @State private var pull: CGFloat = 0

    var body: some View {
        let current = song.kind == .song && player.song?.id == song.id
        let ends: (CGFloat, CGFloat) = current ? (32, 32) : (first ? 16 : 4, last ? 16 : 4)
        let shape = UnevenRoundedRectangle(topLeadingRadius: ends.0, bottomLeadingRadius: ends.1, bottomTrailingRadius: ends.1, topTrailingRadius: ends.0)
        HStack(spacing: 12) {
            if let picked {
                Image(systemName: picked ? "checkmark.circle.fill" : "circle")
                    .font(.system(size: 22))
                    .foregroundStyle(picked ? colors.primary : colors.onSurfaceVariant)
            }
            ZStack {
                if current {
                    Cover(song: song).frame(width: 48, height: 48).modifier(Turning(on: player.playing, shape: Cookie()))
                    Circle().fill(.black.opacity(0.4)).frame(width: 28, height: 28)
                    Image(systemName: "waveform").font(.system(size: 13, weight: .bold)).foregroundStyle(.white)
                        .symbolEffect(.variableColor.iterative, isActive: player.playing)
                } else {
                    Artwork(song: song, size: 48)
                    if let number {
                        Text("\(number)").font(.system(size: 13, weight: .bold)).foregroundStyle(.white).shadow(radius: 3)
                    }
                }
            }
            VStack(alignment: .leading, spacing: 2) {
                Text(song.title)
                    .font(.system(size: 15, weight: .semibold))
                    .foregroundStyle(current ? colors.onPrimaryContainer : colors.onSurface)
                    .lineLimit(prefs.flag("long-titles") ? 3 : 1)
                HStack(spacing: 4) {
                    if song.explicit { Image(systemName: "e.square.fill").font(.system(size: 11)) }
                    if library.isDownloaded(song) { Image(systemName: "arrow.down.circle.fill").font(.system(size: 11)) }
                    Text(song.artist).lineLimit(1)
                }
                .font(.system(size: 13))
                .foregroundStyle(current ? colors.onPrimaryContainer.opacity(0.8) : colors.onSurfaceVariant)
            }
            Spacer(minLength: 0)
            Text(note ?? (song.kind == .song ? clock(song.seconds) : ""))
                .font(.system(size: 12).monospacedDigit())
                .foregroundStyle(current ? colors.onPrimaryContainer.opacity(0.8) : colors.onSurfaceVariant)
            Menu {
                SongMenu(song: song, remove: remove)
            } label: {
                Image(systemName: "ellipsis").font(.system(size: 16, weight: .semibold)).foregroundStyle(current ? colors.onPrimaryContainer.opacity(0.8) : colors.onSurfaceVariant).frame(width: 32, height: 44).contentShape(.rect)
            }
            .accessibilityLabel(tr("More"))
        }
        .padding(.leading, 8)
        .padding(.trailing, 6)
        .frame(minHeight: 64)
        .background(current ? colors.primaryContainer : colors.container, in: shape)
        .contentShape(.rect)
        .onTapGesture(perform: action)
        .contextMenu { SongMenu(song: song, remove: remove) }
        .offset(x: pull)
        .background(alignment: pull > 0 ? .leading : .trailing) {
            if pull != 0 {
                Image(systemName: pull > 0 ? "text.line.first.and.arrowtriangle.forward" : "text.append")
                    .font(.system(size: 20, weight: .semibold))
                    .foregroundStyle(colors.primary)
                    .padding(.horizontal, 22)
                    .opacity(min(1, abs(pull) / 60))
            }
        }
        .simultaneousGesture(swipe, isEnabled: song.kind == .song && picked == nil)
        .sensoryFeedback(.impact, trigger: abs(pull) > 70) { _, far in far }
        .animation(.snappy, value: current)
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(.isButton)
        .accessibilityAction(.default, action)
    }

    /// Verso destra suona dopo, verso sinistra va in fondo alla coda.
    private var swipe: some Gesture {
        DragGesture(minimumDistance: 24)
            .onChanged { move in
                let (x, y) = (move.translation.width, move.translation.height)
                guard pull != 0 || abs(x) > abs(y) * 2 else { return }
                pull = max(-110, min(110, x * 0.7))
            }
            .onEnded { _ in
                if pull > 70 { player.next([song]) }
                if pull < -70 { player.enqueue([song]) }
                withAnimation(.spring(duration: 0.35)) { pull = 0 }
            }
    }
}

/// Una colonna di brani con gli angoli da gruppo.
struct SongList: View {
    let songs: [Song]
    var numbered = false

    @Environment(Player.self) private var player

    var body: some View {
        LazyVStack(spacing: 3) {
            ForEach(Array(songs.enumerated()), id: \.element.id) { i, song in
                SongRow(song: song, first: i == 0, last: i == songs.count - 1, number: numbered ? i + 1 : nil) { player.play(songs, at: i) }
            }
        }
        .padding(.horizontal, 16)
    }
}

/// Una casella con copertina, titolo e artista. Toccarla apre la raccolta o suona il brano.
struct Tile: View {
    let song: Song
    var size: CGFloat = 148
    var play: (() -> Void)?
    @Environment(\.colors) private var colors
    @Environment(Player.self) private var player
    @Environment(Nav.self) private var nav

    var body: some View {
        Button {
            if let play { play() } else if song.kind == .song { player.play([song]) } else { nav.open(.collection(song)) }
        } label: {
            VStack(alignment: song.kind == .artist ? .center : .leading, spacing: 8) {
                Artwork(song: song, size: size)
                VStack(alignment: song.kind == .artist ? .center : .leading, spacing: 1) {
                    Text(song.title).font(.system(size: 14, weight: .semibold)).foregroundStyle(colors.onSurface)
                    Text(song.artist).font(.system(size: 12)).foregroundStyle(colors.onSurfaceVariant)
                }
                .lineLimit(1)
            }
            .frame(width: size)
        }
        .buttonStyle(.plain)
        .contextMenu { SongMenu(song: song) }
    }
}

/// Fa girare una copertina ritagliata: gira la forma e non il disegno, che resta dritto.
struct Turning<S: Shape>: ViewModifier {
    let on: Bool
    let shape: S
    /// Secondi per un giro.
    var pace = 20.0
    @State private var turned = 0.0
    @State private var since = Date.now

    func body(content: Content) -> some View {
        TimelineView(.animation(minimumInterval: 1 / 30, paused: !on)) { clock in
            let angle = turned + (on ? max(0, clock.date.timeIntervalSince(since)) / pace * 360 : 0)
            content.clipShape(shape.rotation(.degrees(angle)))
        }
        .onChange(of: on) {
            if on { since = .now } else { turned += Date.now.timeIntervalSince(since) / pace * 360 }
        }
    }
}

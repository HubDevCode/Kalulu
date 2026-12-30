import SwiftUI

extension View {
    /// Si tocca per aprire, si tiene premuto per il menu del motore.
    func press(_ song: Song, _ action: @escaping () -> Void) -> some View {
        contentShape(.rect)
            .onTapGesture(perform: action)
            .onLongPressGesture(minimumDuration: 0.4) {
                UIImpactFeedbackGenerator(style: .medium).impactOccurred()
                K.nav.openMenuAt(song.item, 0, 0)
            }
            .accessibilityElement(children: .combine)
            .accessibilityAddTraits(.isButton)
            .accessibilityAction(.default, action)
            .accessibilityAction(named: tr("More")) { K.nav.openMenuAt(song.item, 0, 0) }
    }
}

/// Una riga di un elenco. Il brano che suona si riempie del colore della copertina e si arrotonda.
struct SongRow: View {
    let song: Song
    var first = true
    var last = true
    var number: Int?
    /// Al posto della durata.
    var note: String?
    /// Mentre se ne scelgono molti: se questo è scelto.
    var picked: Bool?
    /// Dove si scorre già di lato lo scorrimento della riga darebbe fastidio.
    var swipes = true
    let action: () -> Void
    @Environment(\.colors) private var colors
    @Environment(Player.self) private var player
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
                    // Gira la forma e non il disegno, che resta dritto.
                    Spun(on: player.playing, pace: 20) { angle in
                        Cover(song: song, side: 48).frame(width: 48, height: 48).clipShape(Cookie().rotation(.degrees(angle)))
                    }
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
                    .lineLimit(K.look.longTitles ? 3 : 1)
                HStack(spacing: 4) {
                    if song.spotify { Image("logo-spotify").resizable().scaledToFit().frame(width: 13, height: 13).accessibilityLabel("Spotify") }
                    Text(song.artist).lineLimit(1)
                }
                .font(.system(size: 13))
                .foregroundStyle(current ? colors.onPrimaryContainer.opacity(0.8) : colors.onSurfaceVariant)
            }
            Spacer(minLength: 0)
            Text(note ?? song.length)
                .font(.system(size: 12).monospacedDigit())
                .foregroundStyle(current ? colors.onPrimaryContainer.opacity(0.8) : colors.onSurfaceVariant)
            Button { K.nav.openMenuAt(song.item, 0, 0) } label: {
                Image(systemName: "ellipsis").font(.system(size: 16, weight: .semibold)).foregroundStyle(current ? colors.onPrimaryContainer.opacity(0.8) : colors.onSurfaceVariant).frame(width: 32, height: 44).contentShape(.rect)
            }
            .buttonStyle(.plain)
            .accessibilityLabel(tr("More"))
        }
        .padding(.leading, 8)
        .padding(.trailing, 6)
        .frame(minHeight: 64)
        .background(current ? colors.primaryContainer : colors.container, in: shape)
        .opacity(song.gone ? 0.5 : 1)
        .press(song, action)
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
        .simultaneousGesture(swipe, isEnabled: swipes && song.kind == .song && picked == nil)
        .sensoryFeedback(.impact, trigger: abs(pull) > 70) { _, far in far }
        .animation(.snappy, value: current)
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
                if pull > 70 { K.player.playNext(song.raw) }
                if pull < -70 { K.player.enqueue(song.raw) }
                withAnimation(.spring(duration: 0.35)) { pull = 0 }
            }
    }
}

/// Il campo di vetro per cercare dentro a una pagina.
struct FindField: View {
    let hint: String
    @Binding var text: String
    @Environment(\.colors) private var colors

    var body: some View {
        HStack(spacing: 8) {
            Image(systemName: "magnifyingglass").foregroundStyle(colors.onSurfaceVariant).accessibilityHidden(true)
            TextField(hint, text: $text).foregroundStyle(colors.onSurface).submitLabel(.search).autocorrectionDisabled()
            if !text.isEmpty {
                Button { text = "" } label: { Image(systemName: "xmark.circle.fill").foregroundStyle(colors.onSurfaceVariant) }.buttonStyle(.plain).accessibilityLabel(tr("Clear"))
            }
        }
        .padding(.horizontal, 14)
        .frame(height: 44)
        .glass()
    }
}

/// Una colonna di brani con gli angoli da gruppo. `play` riceve il posto di quello toccato.
struct SongList: View {
    let songs: [Song]
    var numbered = false
    let play: (Int) -> Void

    var body: some View {
        LazyVStack(spacing: 3) {
            ForEach(placed(songs)) { one in
                SongRow(song: one.song, first: one.at == 0, last: one.at == songs.count - 1, number: numbered ? one.at + 1 : nil) { play(one.at) }
            }
        }
        .padding(.horizontal, 16)
    }
}

/// Una casella con copertina, titolo e artista. Toccarla apre la raccolta o suona il brano.
struct Tile: View {
    let song: Song
    var size: CGFloat = 148
    var action: (() -> Void)?
    @Environment(\.colors) private var colors
    @Environment(Nav.self) private var nav

    var body: some View {
        VStack(alignment: song.kind == .artist ? .center : .leading, spacing: 8) {
            Artwork(song: song, size: size)
            VStack(alignment: song.kind == .artist ? .center : .leading, spacing: 1) {
                Text(song.title).font(.system(size: 14, weight: .semibold)).foregroundStyle(colors.onSurface)
                Text(song.artist).font(.system(size: 12)).foregroundStyle(colors.onSurfaceVariant)
            }
            .lineLimit(1)
        }
        .frame(width: size)
        .press(song) { if let action { action() } else { nav.tap(song) } }
    }
}

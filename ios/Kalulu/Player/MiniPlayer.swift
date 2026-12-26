import SwiftUI

/// Il mini lettore: sta nel posto che iOS 26 gli tiene sopra alla barra, e scorrendo ci si infila dentro.
struct MiniPlayer: View {
    let open: () -> Void
    @Environment(\.colors) private var colors
    @Environment(\.tabViewBottomAccessoryPlacement) private var placement
    @Environment(Player.self) private var player
    @Environment(Library.self) private var library
    @Environment(Prefs.self) private var prefs
    @State private var pull: CGFloat = 0

    var body: some View {
        let small = placement == .inline
        if let song = player.song {
            HStack(spacing: 10) {
                art(song, size: small ? 30 : 38)
                VStack(alignment: .leading, spacing: 0) {
                    Text(song.title).font(.system(size: small ? 13 : 15, weight: .semibold)).foregroundStyle(colors.onSurface)
                    if !small {
                        Text(player.device.map { trf("On %@", $0.name) } ?? song.artist).font(.system(size: 12)).foregroundStyle(colors.onSurfaceVariant)
                    }
                }
                .lineLimit(1)
                .id(song.id)
                .transition(.opacity)
                Spacer(minLength: 0)
                if !small, prefs.flag("mini-key-previous") { key(tr("Back"), "backward.fill") { player.skip(-1) } }
                if prefs.flag("mini-key-play") {
                    key(player.playing ? tr("Pause") : tr("Play"), player.playing ? "pause.fill" : "play.fill", main: true) { player.toggle() }
                }
                if !small, prefs.flag("mini-key-next") { key(tr("Next"), "forward.fill") { player.skip(1) } }
                if !small, prefs.flag("mini-key-like") || prefs.pick("mini-kind") == 1 {
                    key(tr("Like"), library.isLiked(song) ? "heart.fill" : "heart") { library.like(song) }
                }
            }
            .padding(.leading, small ? 8 : 10)
            .padding(.trailing, 8)
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .background(colors.primaryContainer.opacity(0.5))
            .offset(x: pull)
            .contentShape(.rect)
            .onTapGesture(perform: open)
            .gesture(drag)
            .animation(.snappy, value: song.id)
            .accessibilityElement(children: .contain)
            .accessibilityAction(named: tr("Open the player"), open)
        }
    }

    @ViewBuilder
    private func art(_ song: Song, size: CGFloat) -> some View {
        let cover = Cover(song: song).frame(width: size, height: size)
        ZStack {
            switch prefs.pick("mini-kind") {
            case 1:
                cover.clipShape(.circle).padding(3).overlay { ring }
            case 2:
                cover.clipShape(.rect(cornerRadius: 6))
            default:
                if prefs.flag("mini-cookie") {
                    cover.modifier(Turning(on: player.playing && prefs.flag("mini-spin"), shape: Cookie()))
                } else {
                    cover.clipShape(.circle)
                }
                if prefs.flag("mini-ring") { ring.frame(width: size + 6, height: size + 6) }
            }
        }
        .onTapGesture { if prefs.flag("mini-tap") { player.toggle() } else { open() } }
    }

    private var ring: some View {
        TimelineView(.animation(minimumInterval: 0.25, paused: !player.playing)) { clock in
            ZStack {
                Circle().stroke(colors.onSurface.opacity(0.18), lineWidth: 2.5)
                Circle().trim(from: 0, to: player.progress(at: clock.date)).stroke(colors.primary, style: StrokeStyle(lineWidth: 2.5, lineCap: .round)).rotationEffect(.degrees(-90))
            }
        }
    }

    private func key(_ label: String, _ icon: String, main: Bool = false, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Image(systemName: icon)
                .font(.system(size: 14, weight: .bold))
                .foregroundStyle(main ? colors.onPrimary : colors.onSurface)
                .frame(width: 34, height: 34)
                .background(main ? colors.primary : colors.onSurface.opacity(0.1), in: .circle)
                .contentTransition(.symbolEffect(.replace))
        }
        .buttonStyle(.plain)
        .accessibilityLabel(label)
    }

    /// Di lato cambia brano, in su apre il lettore.
    private var drag: some Gesture {
        DragGesture(minimumDistance: 12)
            .onChanged { move in
                if abs(move.translation.width) > abs(move.translation.height) { pull = move.translation.width * 0.6 }
            }
            .onEnded { move in
                if move.translation.height < -24, abs(move.translation.height) > abs(move.translation.width) { open() }
                if pull < -50 { player.skip(1) } else if pull > 50 { player.skip(-1) }
                withAnimation(.spring(duration: 0.35)) { pull = 0 }
            }
    }
}

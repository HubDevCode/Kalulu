import SwiftUI

/// Il videoclip a tutto schermo, col telefono di lato: un tocco mostra i comandi, da soli spariscono dopo cinque secondi.
struct CinemaView: View {
    @Environment(\.colors) private var colors
    @Environment(Player.self) private var player
    @Environment(Nav.self) private var nav
    /// Dove si è portata la riga dei sottotitoli.
    @State private var moved = CGSize.zero
    @GestureState private var drag = CGSize.zero

    private var beside: Bool { K.cinema.aside == .lyrics }

    var body: some View {
        if let song = player.song {
            HStack(spacing: 0) {
                ZStack {
                    screen(song)
                    if K.cinema.subtitles, !beside { subtitle }
                    if K.cinema.controls { controls(song).transition(.opacity) }
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                if beside {
                    LyricsView()
                        .containerRelativeFrame(.horizontal) { width, _ in width * 0.42 }
                        .background(.black.opacity(0.3), in: .rect(cornerRadius: Radius.sheet))
                        .padding(.vertical, 16)
                        .transition(.move(edge: .trailing).combined(with: .opacity))
                }
            }
            // Dietro resta un'ombra della copertina.
            .background { Color.black.overlay { Haze().opacity(0.35) }.clipped().ignoresSafeArea() }
            .animation(.easeInOut(duration: 0.25), value: K.cinema.controls)
            .animation(.spring(duration: 0.4), value: beside)
            .task(id: Quiet(stirs: K.cinema.stirs, on: quiet)) {
                guard quiet, !UIAccessibility.isVoiceOverRunning else { return }
                try? await Task.sleep(for: .seconds(5))
                if !Task.isCancelled { K.cinema.controls = false }
            }
            .statusBarHidden()
            .persistentSystemOverlays(.hidden)
            .accessibilityAction(.escape) { K.cinema.leave() }
        }
    }

    /// Che cosa fa ripartire i cinque secondi.
    private struct Quiet: Hashable {
        let stirs: Int
        let on: Bool
    }

    private var quiet: Bool { K.cinema.controls && player.playing && !K.player.waiting && !K.player.dragging && nav.sheet == nil }

    /// Il brano dopo può non avere un video: resta la copertina.
    private func screen(_ song: Song) -> some View {
        ZStack {
            if K.player.videoOn, K.player.video.shown {
                PictureView(picture: K.player.video, mode: .fit).clipShape(.rect(cornerRadius: beside ? Radius.large : 0))
            } else {
                Face(song: song, side: 360).aspectRatio(1, contentMode: .fit).clipShape(.rect(cornerRadius: Radius.sheet)).padding(32)
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .padding(beside ? 16 : 0)
        .ignoresSafeArea(edges: beside ? [] : .all)
        .contentShape(.rect)
        .onTapGesture { K.cinema.controls.toggle() }
    }

    /// La riga cantata, da spostare col dito; due tocchi e torna al suo posto.
    @ViewBuilder
    private var subtitle: some View {
        let (line, verses) = (K.lyrics.line, K.lyrics.verses)
        if K.lyrics.synced, verses.indices.contains(line), !verses[line].gap, !verses[line].text.isEmpty {
            Text(verses[line].text)
                .font(.system(size: 18, weight: .semibold))
                .foregroundStyle(.white)
                .multilineTextAlignment(.center)
                .padding(.horizontal, 24)
                .padding(.vertical, 10)
                .background(colors.secondaryContainer.mix(with: .black, by: 0.75).opacity(0.88), in: .rect(cornerRadius: Radius.large))
                .frame(maxWidth: 600)
                .offset(x: moved.width + drag.width, y: moved.height + drag.height)
                .gesture(DragGesture()
                    .updating($drag) { move, drag, _ in drag = move.translation }
                    .onEnded { moved = CGSize(width: moved.width + $0.translation.width, height: moved.height + $0.translation.height) })
                .onTapGesture(count: 2) { withAnimation(.snappy) { moved = .zero } }
                .frame(maxHeight: .infinity, alignment: .bottom)
                .padding(.horizontal, 32)
                .padding(.bottom, 48)
        }
    }

    private func controls(_ song: Song) -> some View {
        VStack(spacing: 10) {
            HStack(spacing: 14) {
                RoundButton(tr("Exit full screen"), icon: "chevron.down") { K.cinema.leave() }
                VStack(alignment: .leading, spacing: 2) {
                    Text(song.title).font(.system(size: 20, weight: .bold)).foregroundStyle(.white).lineLimit(1)
                    Singer(size: 15, ink: .white.opacity(0.7)) { K.cinema.leave() }
                }
                Spacer(minLength: 0)
                RoundButton(tr("More"), icon: "ellipsis") { K.nav.openPlayerMenu(0, 0) }
            }
            Spacer(minLength: 0)
            Transport()
            Spacer(minLength: 0)
            Timeline()
            // Stretto, per esempio col testo di lato, si scorre.
            ScrollView(.horizontal) {
                GlassEffectContainer(spacing: 8) { HStack(spacing: 8) { keys(song) } }
            }
            .scrollIndicators(.hidden)
            .scrollClipDisabled()
            .scrollBounceBehavior(.basedOnSize, axes: .horizontal)
        }
        .padding(16)
        .background { Color.black.opacity(0.5).ignoresSafeArea().onTapGesture { K.cinema.controls = false } }
        .simultaneousGesture(TapGesture().onEnded { K.cinema.stirred() })
    }

    @ViewBuilder
    private func keys(_ song: Song) -> some View {
        let away = !K.devices.elsewhere.isEmpty
        RoundButton(tr("Like"), icon: player.liked ? "heart.fill" : "heart", on: player.liked) { K.player.like() }
        RoundButton(tr("Share"), icon: "square.and.arrow.up") { K.nav.share(song.item) }
        RoundButton(tr("Queue"), icon: "list.bullet") { nav.sheet = .queue }
        RoundButton(tr("Lyrics"), icon: "quote.bubble.fill", on: beside) { K.cinema.aside = beside ? .none : .lyrics }
        RoundButton(tr("Subtitles"), icon: "captions.bubble.fill", on: K.cinema.subtitles) { K.cinema.subtitles.toggle() }
        RoundButton(tr("Sleep timer"), icon: "moon.fill", on: !K.sound.sleepLeft.isEmpty) { nav.sheet = .dialog(.sleep) }
        RoundButton(tr("Devices"), icon: "airplayaudio", on: away) { nav.sheet = .dialog(.devices) }
    }
}

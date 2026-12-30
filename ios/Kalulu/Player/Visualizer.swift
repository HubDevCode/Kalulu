import SwiftUI

/// Le scene che si muovono a tempo: le disegna il motore, qui si mostrano e si scelgono.
struct VisualizerPage: View {
    @Environment(\.colors) private var colors
    @Environment(Player.self) private var player
    @State private var keys = true
    @State private var tuning = false
    @State private var touches = 0

    var body: some View {
        ZStack {
            Color(hex: 0x08080C)
            PictureView(picture: K.show.scene)
            if K.show.core > 0, let song = player.song {
                Face(song: song, side: 200).frame(width: K.show.core, height: K.show.core).clipShape(.circle)
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .clipped()
        .contentShape(.rect)
        .onTapGesture { withAnimation(.snappy) { if tuning { tuning = false } else { keys.toggle() } } }
        // La stanza è tutto lo schermo, anche sotto ai bordi; nella misura di SwiftUI, su cui il motore tara i tratti.
        .onGeometryChange(for: CGSize.self) { $0.size } action: { K.show.room($0.width, $0.height) }
        .ignoresSafeArea()
        .accessibilityLabel("Visualizer")
        .accessibilityAction(.escape) { K.show.setFull(false) }
        .overlay(alignment: .top) { if keys { top.transition(.opacity) } }
        .overlay(alignment: .bottom) { if keys, let song = player.song { bottom(song).transition(.opacity) } }
        .simultaneousGesture(TapGesture().onEnded { touches += 1 })
        .task(id: Quiet(touches: touches, on: keys && !tuning)) {
            guard keys, !tuning, !UIAccessibility.isVoiceOverRunning else { return }
            try? await Task.sleep(for: .seconds(3))
            if !Task.isCancelled { withAnimation(.easeInOut(duration: 0.35)) { keys = false } }
        }
        .statusBarHidden(!keys)
        .persistentSystemOverlays(.hidden)
        .environment(\.colorScheme, .dark)
    }

    /// Che cosa fa ripartire i tre secondi.
    private struct Quiet: Hashable {
        let touches: Int
        let on: Bool
    }

    private var top: some View {
        VStack(alignment: .trailing, spacing: 12) {
            HStack {
                RoundButton(tr("Close"), icon: "xmark") { K.show.setFull(false) }
                Spacer()
                RoundButton(tr("Visualizer look"), icon: "paintpalette.fill", on: tuning) { withAnimation(.snappy) { tuning.toggle() } }
            }
            if tuning { tools.transition(.scale(scale: 0.9, anchor: .topTrailing).combined(with: .opacity)) }
        }
        .padding(16)
    }

    private var tools: some View {
        VStack(alignment: .leading, spacing: 14) {
            Text(tr("Style")).bold()
            Chips(options: K.show.styles.enumerated().map { Choice($0.offset, $0.element) }, chosen: chosen(\.style)).padding(.horizontal, -20)
            Text(tr("Colors")).bold()
            Chips(options: K.show.palettes.enumerated().map { Choice($0.offset, $0.element) }, chosen: chosen(\.palette)).padding(.horizontal, -20)
            HStack(spacing: 16) {
                Text(tr("Intensity"))
                Slider(value: chosen(\.power), in: 0.5...1.5).accessibilityLabel(tr("Intensity"))
            }
            Toggle(tr("Cover in the center"), isOn: chosen(\.cover))
            Toggle(tr("Particles"), isOn: chosen(\.dust))
        }
        .foregroundStyle(.white)
        .tint(colors.primary)
        .padding(20)
        .background(Color(hex: 0x16161E).opacity(0.91), in: .rect(cornerRadius: Radius.large))
        .clipShape(.rect(cornerRadius: Radius.large))
        .frame(maxWidth: 440)
    }

    private func chosen<T>(_ what: ReferenceWritableKeyPath<K.Show, T>) -> Binding<T> {
        Binding { K.show[keyPath: what] } set: { K.show[keyPath: what] = $0; K.show.changedLook() }
    }

    private func bottom(_ song: Song) -> some View {
        VStack(spacing: 14) {
            Text(song.title).font(.system(size: 22, weight: .bold)).foregroundStyle(.white).lineLimit(1)
            Singer(size: 16, ink: .white.opacity(0.7)) { K.show.setFull(false) }
            Transport()
        }
        .padding(.horizontal, 20)
        .padding(.bottom, 24)
        .frame(maxWidth: .infinity)
        .background { LinearGradient(colors: [.clear, .black.opacity(0.75)], startPoint: .top, endPoint: .bottom).ignoresSafeArea() }
    }
}

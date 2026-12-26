import SwiftUI

/// La configurazione iniziale: le scelte che cambiano di più Kalulu, un passo alla volta. Le righe sono quelle delle
/// impostazioni, così ciò che si sceglie vale subito e si ritrova là.
struct SetupPage: View {
    private struct Step {
        let kind, title, text: String
        var rows: [String] = []
    }

    private static let steps = [
        Step(kind: "rabbit", title: tr("Welcome to Kalulu"), text: tr("A few choices, each with a preview, and you're off. You can change them anytime in settings.")),
        Step(kind: "language", title: tr("What music should I show you?"), text: tr("The language and country of titles, recommendations and charts."), rows: ["content-language", "content-country"]),
        Step(kind: "theme", title: tr("Pick your colors"), text: tr("Light or dark, with the colors of the cover you're playing or the one you like best."), rows: ["mode", "material-you", "dynamic", "seed", "palette", "rounder"]),
        Step(kind: "player", title: tr("The player's style"), text: tr("Tap the options and watch it change."), rows: ["cover", "backdrop", "slider", "thickness", "mono"]),
        Step(kind: "canvas", title: tr("Canvas and animated covers"), text: tr("The clips that move behind the song. They use more data than a still cover."), rows: ["canvas", "covers"]),
        Step(kind: "lyrics", title: tr("The lyrics"), text: tr("How the words light up as they're sung."), rows: ["effect", "align", "ink", "size", "blur"]),
        Step(kind: "mix", title: tr("How do you go from one song to the next?"), text: tr("The DJ Mixer picks the right moment and joins the two songs on the beat."), rows: ["mix", "crossfade", "gapless"]),
        Step(kind: "sound", title: tr("How do you want to listen?"), text: tr("Quality, volume and what happens when the queue ends."), rows: ["quality", "loudness", "skip-silence", "autoplay"]),
        Step(kind: "accounts", title: tr("Your accounts"), text: tr("They're optional: you can listen without signing in.")),
        Step(kind: "rabbit", title: tr("You're all set"), text: tr("Setup complete. Start listening.")),
    ]

    @Environment(\.colors) private var colors
    @Environment(Look.self) private var look
    @Environment(Nav.self) private var nav
    @Environment(Player.self) private var player
    @Environment(Prefs.self) private var prefs
    @State private var at = 0

    var body: some View {
        let step = Self.steps[at]
        let last = at == Self.steps.count - 1
        ScrollView {
            VStack(spacing: 20) {
                art(step.kind)
                Text(step.title).font(.system(size: 30, weight: .heavy)).foregroundStyle(colors.onSurface).accessibilityAddTraits(.isHeader)
                Text(step.text).foregroundStyle(colors.onSurfaceVariant)
                if !step.rows.isEmpty {
                    VStack(spacing: 3) {
                        ForEach(step.rows.compactMap { Settings.row($0) }) { row in
                            if row.enabled(prefs) {
                                SettingRow(row: row).padding(16).frame(maxWidth: .infinity, alignment: .leading).background(colors.container, in: .rect(cornerRadius: 6)).transition(.opacity)
                            }
                        }
                    }
                    .clipShape(.rect(cornerRadius: Radius.panel))
                    .multilineTextAlignment(.leading)
                }
            }
            .multilineTextAlignment(.center)
            .padding(20)
            .padding(.top, 24)
            .id(at)
            .transition(.push(from: .trailing))
        }
        .background { LinearGradient(colors: [colors.glow, colors.surface], startPoint: .top, endPoint: .center).ignoresSafeArea() }
        .safeAreaInset(edge: .bottom) {
            VStack(spacing: 14) {
                HStack(spacing: 5) {
                    ForEach(Self.steps.indices, id: \.self) { i in
                        Capsule().fill(i <= at ? colors.primary : colors.outlineVariant).frame(width: i == at ? 22 : 6, height: 6)
                    }
                }
                .accessibilityHidden(true)
                GlassEffectContainer(spacing: 10) {
                    HStack(spacing: 10) {
                        if at > 0 { RoundButton(tr("Back"), icon: "chevron.left", size: 54) { move(-1) } }
                        WideButton(last ? tr("Start listening") : tr("Next"), icon: last ? "play.fill" : nil, main: true, fills: true) { if last { finish() } else { move(1) } }
                    }
                }
                if !last { Button(tr("Skip"), action: finish).font(.subheadline).foregroundStyle(colors.onSurfaceVariant) }
            }
            .padding(.horizontal, 20)
            .padding(.bottom, 8)
        }
        .tint(colors.primary)
        .preferredColorScheme(look.scheme)
        .sensoryFeedback(.selection, trigger: at)
    }

    private func move(_ by: Int) { withAnimation(.spring(duration: 0.5)) { at += by } }

    private func finish() {
        prefs.set("setup-done", 1)
        nav.setup = false
    }

    @ViewBuilder
    private func art(_ kind: String) -> some View {
        switch kind {
        case "rabbit": Greeting(ink: colors.primary).frame(width: 280)
        case "language": symbol("globe.europe.africa.fill")
        case "theme":
            HStack(spacing: 10) {
                ForEach([1, 0, 4], id: \.self) { i in
                    let song = DemoEngine.songs[i]
                    Button { player.jump(to: player.queue.firstIndex { $0.id == song.id } ?? 0) } label: {
                        Cover(song: song).frame(width: 96, height: 96).clipShape(player.song?.id == song.id ? AnyShape(Cookie(sides: 9, depth: 0.05)) : AnyShape(RoundedRectangle(cornerRadius: Radius.medium)))
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel(song.title)
                }
            }
        case "player", "canvas":
            if let song = player.song {
                VStack(spacing: 12) {
                    if prefs.pick("cover") == 1 { Vinyl(song: song).frame(width: 190) } else { Cover(song: song).frame(width: 190, height: 190).clipShape(.rect(cornerRadius: Radius.sheet)) }
                    Timeline()
                }
                .padding(20)
                .background { Backdrop(song: song) }
                .clipShape(.rect(cornerRadius: Radius.sheet))
            }
        case "lyrics": LyricsView().frame(height: 260)
        case "mix": symbol("headphones")
        case "accounts":
            VStack(spacing: 10) {
                symbol("person.crop.circle.fill")
                WideButton("YouTube Music", icon: "play.circle.fill", fills: true) { nav.say(tr("Signing in arrives with the engine")) }
                WideButton("Spotify", icon: "music.note.list", fills: true) { nav.say(tr("Signing in arrives with the engine")) }
            }
        default: symbol("slider.horizontal.3")
        }
    }

    private func symbol(_ name: String) -> some View {
        Image(systemName: name).font(.system(size: 60)).foregroundStyle(colors.onPrimaryContainer).frame(width: 150, height: 150).background(colors.primaryContainer, in: Cookie(sides: 12, depth: 0.035)).padding(.bottom, 8)
    }
}

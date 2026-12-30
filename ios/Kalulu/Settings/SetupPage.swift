import SwiftUI

/// La configurazione iniziale: i passi li scrive il motore, con le righe delle impostazioni, così ciò che si sceglie vale
/// subito e si ritrova là. Il passo è `K.nav.setupStep`: lo cambia anche il motore, dopo aver ripreso una copia.
struct SetupPage: View {
    @Environment(\.colors) private var colors
    @Environment(Look.self) private var look
    @Environment(Player.self) private var player

    private var last: Int { K.start.steps.count - 1 }
    private var at: Int { min(max(0, K.nav.setupStep), max(0, last)) }

    var body: some View {
        ZStack {
            if K.start.steps.indices.contains(at) { page(K.start.steps[at]) } else { LoadingShape() }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background { LinearGradient(colors: [colors.glow, colors.surface], startPoint: .top, endPoint: .center).ignoresSafeArea() }
        .animation(K.look.minimal ? nil : .spring(duration: 0.5), value: at)
        .tint(colors.primary)
        .preferredColorScheme(look.scheme)
        .sensoryFeedback(.selection, trigger: at)
    }

    private func page(_ step: K.SetupStep) -> some View {
        ScrollView {
            VStack(spacing: 20) {
                art(step.kind)
                Text(step.title).font(.system(size: 30, weight: .heavy)).foregroundStyle(colors.onSurface).accessibilityAddTraits(.isHeader)
                if !step.text.isEmpty { Text(step.text).foregroundStyle(colors.onSurfaceVariant) }
                choices(step)
            }
            .multilineTextAlignment(.center)
            .padding(20)
            .padding(.top, 24)
        }
        .id(step.kind)
        .transition(.push(from: .trailing))
        .safeAreaInset(edge: .bottom) { bar(step.kind) }
        // Arrivati alla pagina delle copie, Kalulu le cerca da solo.
        .onAppear { if step.kind == "backup" { K.restoring.search() } }
    }

    // MARK: In basso

    private func bar(_ kind: String) -> some View {
        VStack(spacing: 14) {
            HStack(spacing: 5) {
                ForEach(0...max(0, last), id: \.self) { i in
                    Capsule().fill(i <= at ? colors.primary : colors.outlineVariant).frame(width: i == at ? 22 : 6, height: 6)
                }
            }
            .accessibilityHidden(true)
            GlassEffectContainer(spacing: 10) {
                HStack(spacing: 10) {
                    if at > 0 { RoundButton(tr("Back"), icon: "chevron.left", size: 54) { K.nav.setupStep = at - 1 } }
                    WideButton(next(kind), icon: at == last ? "play.fill" : nil, main: true, fills: true) {
                        if at >= last { finish() } else { K.nav.setupStep = at + 1 }
                    }
                }
            }
            // Si salta solo dove si sceglie: tutto resta com'è.
            if at >= K.start.choicesFrom, at < last {
                Button(tr("Skip")) { K.nav.setupStep = last }.font(.subheadline).foregroundStyle(colors.onSurfaceVariant)
            }
        }
        .padding(.horizontal, 20)
        .padding(.bottom, 8)
    }

    private func next(_ kind: String) -> String {
        if at == 0 { return tr("Let's start") }
        if at == last { return tr("Listen") }
        if kind == "backup" { return tr("Start from scratch") }
        if kind == "accounts", K.accounts.google.isEmpty, K.accounts.spotify.isEmpty { return tr("Continue without") }
        return tr("Continue")
    }

    private func finish() {
        K.nav.setup = false
        K.nav.setupDone()
    }

    // MARK: Le figure

    @ViewBuilder
    private func art(_ kind: String) -> some View {
        switch kind {
        case "hello", "ready": Greeting(ink: colors.primary).frame(width: 280)
        case "backup": nodes([(tr("Playlists"), "square.stack.fill"), (tr("Liked songs"), "heart.fill"), (tr("History"), "clock.arrow.circlepath")])
        case "sources":
            VStack(spacing: 20) {
                disc(1)
                nodes([("YouTube Music", "play.circle.fill"), ("Spotify", "music.note.list"), (tr("Your files"), "music.note"), (tr("Podcasts"), "mic.fill")])
            }
        case "name":
            VStack(spacing: 20) {
                Bunny(ink: colors.onPrimaryContainer).frame(width: 150).background(colors.primaryContainer, in: .circle)
                nodes([(tr("One app for every source"), "headphones"), (tr("A name said as a joke"), "k.circle.fill")])
            }
        case "follow":
            HStack(spacing: 14) {
                nodes([(tr("Phone"), "iphone")])
                disc(5)
                nodes([(tr("Computer"), "desktopcomputer")])
            }
        case "language": Text(tr("Hi!")).font(.system(size: 88, weight: .black)).foregroundStyle(colors.onSurface).accessibilityHidden(true)
        case "look": sample
        case "sound": symbol("headphones")
        case "accounts": symbol("person.crop.circle.fill")
        default: symbol("slider.horizontal.3")
        }
    }

    /// Uno dei dischi pronti; finché non ci sono, il brano che suona.
    private func ready(_ i: Int) -> Song? {
        K.start.covers.indices.contains(i) ? Song(K.start.covers[i]) : player.song
    }

    @ViewBuilder
    private func disc(_ i: Int) -> some View {
        if let song = ready(i) { Vinyl(song: song).frame(width: 150, height: 150).accessibilityHidden(true) }
    }

    /// Un piccolo player con le scelte fatte fin qui.
    @ViewBuilder
    private var sample: some View {
        if let song = player.song ?? ready(1) {
            VStack(spacing: 12) {
                if K.look.cover == .vinyl { Vinyl(song: song).frame(width: 170, height: 170) } else {
                    Cover(song: song, side: 170).frame(width: 170, height: 170).clipShape(.rect(cornerRadius: K.look.rounder ? Radius.sheet : Radius.small))
                }
                Text(song.title).font(.headline).foregroundStyle(colors.onSurface).lineLimit(1)
                Timeline()
            }
            .padding(20)
            .background { Backdrop(song: song) }
            .clipShape(.rect(cornerRadius: Radius.sheet))
            .allowsHitTesting(false)
            .accessibilityHidden(true)
        }
    }

    private func nodes(_ all: [(name: String, icon: String)]) -> some View {
        HStack(alignment: .top, spacing: 12) {
            ForEach(all.indices, id: \.self) { i in
                VStack(spacing: 7) {
                    Image(systemName: all[i].icon).font(.system(size: 26)).foregroundStyle(colors.primary)
                        .frame(width: 62, height: 62).background(colors.containerHighest, in: .rect(cornerRadius: 21))
                    Text(all[i].name).font(.system(size: 12, weight: .semibold)).foregroundStyle(colors.onSurfaceVariant)
                }
                .frame(maxWidth: 110)
                .accessibilityElement(children: .combine)
            }
        }
    }

    private func symbol(_ name: String) -> some View {
        Image(systemName: name).font(.system(size: 60)).foregroundStyle(colors.onPrimaryContainer).frame(width: 150, height: 150)
            .background(colors.primaryContainer, in: Cookie(sides: 12, depth: 0.035)).padding(.bottom, 8).accessibilityHidden(true)
    }

    // MARK: Le scelte

    @ViewBuilder
    private func choices(_ step: K.SetupStep) -> some View {
        switch step.kind {
        case "backup": RestoringView(starting: true)
        case "sources":
            VStack(spacing: 8) {
                feature(tr("Synced lyrics"), "quote.bubble.fill")
                feature("DJ Mixer", "headphones")
                feature(tr("Listen together"), "person.2.fill")
            }
        case "look":
            rows(step.rows)
            if !K.look.minimal { CoverOptions(song: player.song ?? ready(1) ?? Song(K.Song())) }
            Text(K.look.minimal ? tr("Nothing moves: light, for older devices and long batteries.") : tr("Animations, visualizer and DJ Mixer: everything Kalulu can do."))
                .font(.footnote).foregroundStyle(colors.onSurfaceVariant)
            SettingSeeds(chosen: K.start.seed) { K.start.paint($0) }
        case "sound":
            TransitionOptions()
            rows(step.rows)
        case "accounts": AccountsButtons()
        default: rows(step.rows)
        }
    }

    @ViewBuilder
    private func rows(_ rows: [K.Setting]) -> some View {
        if !rows.isEmpty {
            VStack(spacing: 3) {
                ForEach(rows, id: \.id) { row in
                    SettingRow(row: row).padding(16).frame(maxWidth: .infinity, alignment: .leading).background(colors.container, in: .rect(cornerRadius: 6))
                }
            }
            .clipShape(.rect(cornerRadius: Radius.panel))
            .multilineTextAlignment(.leading)
        }
    }

    private func feature(_ text: String, _ icon: String) -> some View {
        Label(text, systemImage: icon).font(.system(size: 14, weight: .semibold)).foregroundStyle(colors.onSurface)
            .padding(.horizontal, 16).frame(height: 38).background(colors.container, in: .capsule)
    }
}

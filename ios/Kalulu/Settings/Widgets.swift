import SwiftUI

/// Le righe fatte apposta: quelle che nel motore si chiamano `w:…`.
struct SettingWidget: View {
    let row: K.Setting

    var body: some View {
        Group {
            switch row.id {
            case "w:cover": CoverOptions()
            case "w:mix": MixOptions()
            case "w:tuning": MixTuning()
            case "w:lyrics": LyricsSample()
            case "w:translator": TranslatorOptions()
            case "w:clients": Clients()
            case "w:discord": DiscordAccount()
            case "w:discord-preview": DiscordPreview()
            case "w:accounts": AccountRows()
            case "w:update": UpdateCard()
            case "w:brand": Brand(note: row.note)
            default: SettingWords(title: row.title, note: row.note)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(.vertical, 6)
    }
}

// MARK: Aspetto

/// Un riquadro da scegliere tra più di uno.
private struct Option<Content: View>: View {
    let title: String
    let on: Bool
    let action: () -> Void
    @ViewBuilder var content: Content
    @Environment(\.colors) private var colors

    var body: some View {
        Button(action: action) {
            VStack(spacing: 10) {
                content
                Text(title).font(.system(size: 14, weight: .semibold)).lineLimit(1).minimumScaleFactor(0.8)
            }
            .foregroundStyle(on ? colors.onSecondaryContainer : colors.onSurface)
            .padding(12)
            .frame(maxWidth: .infinity)
            .background(on ? colors.secondaryContainer : colors.containerHigh, in: .rect(cornerRadius: Radius.medium))
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityLabel(title)
        .accessibilityAddTraits(on ? .isSelected : [])
    }
}

/// Copertina o vinile.
struct CoverOptions: View {
    var song = Song(K.player.song)

    var body: some View {
        HStack(spacing: 10) {
            Option(title: tr("Cover"), on: K.look.cover == .rounded, action: { choose(.rounded) }) {
                Cover(song: song, side: 96).frame(width: 96, height: 96).clipShape(.rect(cornerRadius: Radius.medium))
            }
            Option(title: tr("Vinyl"), on: K.look.cover == .vinyl, action: { choose(.vinyl) }) {
                Vinyl(song: song).frame(width: 96, height: 96)
            }
        }
    }

    private func choose(_ style: K.CoverStyle) {
        K.look.cover = style
        K.nav.settingsChanged()
    }
}

/// Tre righe d'esempio con la grandezza, lo spazio, il colore e l'allineamento scelti.
private struct LyricsSample: View {
    var body: some View {
        let lyrics = K.lyrics
        let align: (Alignment, TextAlignment) = lyrics.align == 0 ? (.leading, .leading) : lyrics.align == 1 ? (.center, .center) : (.trailing, .trailing)
        let lines = [tr("I count my steps along the road"), tr("and the night answers me"), tr("Stay for just one more spin")]
        VStack(spacing: 14) {
            ForEach(lines.indices, id: \.self) { i in
                Text(lines[i])
                    .font(.system(size: lyrics.size, weight: .bold))
                    .lineSpacing(max(0, lyrics.size * (lyrics.spacing - 1.21)))
                    .foregroundStyle(Color(hex: lyrics.ink).opacity(i == 1 ? 1 : lyrics.dim))
                    .multilineTextAlignment(align.1)
                    .frame(maxWidth: .infinity, alignment: align.0)
            }
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(tr("Lyrics preview"))
    }
}

private struct Brand: View {
    let note: String
    @Environment(\.colors) private var colors

    var body: some View {
        VStack(spacing: 14) {
            Bunny(ink: colors.onPrimaryContainer).frame(width: 112, height: 112).background(colors.primaryContainer, in: .circle)
            Image("logo").renderingMode(.template).resizable().scaledToFit().frame(height: 28).foregroundStyle(colors.onSurface).accessibilityLabel("Kalulu")
            Text(note).font(.footnote).foregroundStyle(colors.onSurfaceVariant).multilineTextAlignment(.center)
        }
        .frame(maxWidth: .infinity)
        .padding(.vertical, 12)
    }
}

// MARK: Passaggi tra i brani

/// Come si va da un brano all'altro.
struct TransitionOptions: View {
    @Environment(\.colors) private var colors

    var body: some View {
        let mode = K.mix.mode
        VStack(spacing: 10) {
            HStack(spacing: 8) {
                card(.none, tr("None"), "list.bullet")
                card(.crossfade, tr("Crossfade"), "shuffle")
                // Per preparare i passaggi il DJ scarica e analizza i brani.
                if !K.look.minimal { card(.dj, "DJ Mixer", "headphones") }
            }
            Text(mode == .none ? tr("One song after another, no gaps") : mode == .crossfade ? tr("One song fades into the next") : tr("Beat-matched mixes, with bass, filters and echo"))
                .font(.footnote).foregroundStyle(colors.onSurfaceVariant).multilineTextAlignment(.center).frame(maxWidth: .infinity)
        }
    }

    private func card(_ mode: K.Transition, _ title: String, _ icon: String) -> some View {
        Option(title: title, on: K.mix.mode == mode, action: { K.mix.mode = mode; K.nav.settingsChanged() }) {
            Image(systemName: icon).font(.system(size: 20)).frame(height: 24)
        }
    }
}

/// Un interruttore di `K.mix`: `then` lo fa valere.
private struct MixSwitch: View {
    let title: String
    let note: String
    let path: ReferenceWritableKeyPath<K.Mix, Bool>
    var then: @MainActor () -> Void = { K.nav.settingsChanged() }

    var body: some View {
        Toggle(isOn: Binding { K.mix[keyPath: path] } set: { K.mix[keyPath: path] = $0; then() }) { SettingWords(title: title, note: note) }
    }
}

/// Un cursore di `K.mix`, da 0 a 1.
private struct MixSlider: View {
    let title: String
    var note = ""
    let shown: String
    let path: ReferenceWritableKeyPath<K.Mix, Double>
    var then: @MainActor () -> Void = { K.nav.settingsChanged() }
    @Environment(\.colors) private var colors

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack {
                SettingWords(title: title, note: note)
                Spacer(minLength: 8)
                Text(shown).fontWeight(.semibold).monospacedDigit().foregroundStyle(colors.primary)
            }
            SettingKnob(title: title, shown: shown, value: K.mix[keyPath: path]) { K.mix[keyPath: path] = $0; then() }
        }
    }
}

@MainActor private func seconds(_ part: Double) -> Int { Int((1 + part * 14).rounded()) }
@MainActor private func percent(_ part: Double, _ of: Double = 100) -> Int { Int((part * of).rounded()) }

private struct MixOptions: View {
    @Environment(\.colors) private var colors

    var body: some View {
        let mix = K.mix
        VStack(alignment: .leading, spacing: 20) {
            TransitionOptions()
            if mix.mode == .crossfade {
                MixSlider(title: tr("Length:"), shown: "\(seconds(mix.crossfade)) s", path: \.crossfade)
            }
            if mix.mode == .dj {
                Chips(options: styles, chosen: Binding { mix.preset } set: { mix.preset = $0; K.nav.settingsChanged() })
                autopilot
                MixSwitch(title: tr("Mix mid-song too"), note: tr("Only when the two songs fit: same tempo, close key, chorus already heard and the other's drop in the right place"), path: \.mid)
                picks
                MixSwitch(title: tr("Use outros"), note: tr("Starts the mix when the song thins out, not just in the last few seconds"), path: \.outros)
            }
            if mix.mode != .none { basics }
        }
    }

    private var styles: [Choice<Int>] {
        ["Smooth", "Beat Match", "Long Mix", "Quick Mix", "Club", tr("Manual")].enumerated().map { Choice($0.offset, $0.element) }
    }

    @ViewBuilder
    private var autopilot: some View {
        MixSwitch(title: tr("Autopilot"), note: tr("The DJ plays the console by itself, during the songs and inside the mixes: filters, echoes, reverb, silences and a few rolls, only where the song calls for them"), path: \.autopilot)
        if K.mix.autopilot {
            MixSlider(title: tr("Energy"), note: tr("Low: a light touch now and then. High: more moments, and bolder ones"), shown: "\(percent(K.mix.energy))%", path: \.energy)
            if !K.mix.autopilotNote.isEmpty {
                Label(K.mix.autopilotNote, systemImage: "headphones").font(.subheadline.weight(.semibold)).foregroundStyle(colors.primary)
            }
        }
    }

    private var picks: some View {
        let notes = [
            tr("The queue order is always followed"),
            tr("In recommendations and shuffle, the best match goes first. Albums and playlists played in order stay as they are"),
            tr("The best match goes first in playlists too"),
        ]
        return VStack(alignment: .leading, spacing: 10) {
            SettingWords(title: tr("The DJ picks what's next"), note: notes[min(2, max(0, K.mix.pick))])
            Picker(tr("The DJ picks what's next"), selection: Binding { K.mix.pick } set: { K.mix.pick = $0; K.nav.settingsChanged() }) {
                Text(tr("Never")).tag(0)
                Text(tr("When shuffling")).tag(1)
                Text(tr("Always")).tag(2)
            }
            .pickerStyle(.segmented)
        }
    }

    @ViewBuilder
    private var basics: some View {
        let mix = K.mix
        MixSwitch(title: tr("Fade when skipping too"), note: tr("From any point in the song, instead of cutting off"), path: \.skipFade)
        if mix.skipFade {
            MixSlider(title: tr("Length when skipping"), note: tr("How long the two songs overlap"), shown: "\(seconds(mix.skipLength)) s", path: \.skipLength)
            // `skipWait` lo conta il motore: qui serve subito, mentre si trascina.
            let wait = percent(mix.skipAfter, 24) * 5
            MixSlider(title: tr("Only after listening for a while"), note: wait == 0 ? tr("Always fades, even if the song has just started") : tr("If you've heard less of the song than this, skipping is instant"), shown: "\(wait) s", path: \.skipAfter)
        }
        if !K.look.minimal { MixSwitch(title: tr("Skip silence"), note: tr("Removes the gap at the start and end of songs"), path: \.skipSilence) }
        MixSwitch(title: tr("Match the volume"), note: tr("The incoming song plays as loud as the outgoing one"), path: \.loudness)
        MixSwitch(title: tr("Albums without mixing"), note: tr("Songs from the same album run together like on the record"), path: \.gapless)
    }
}

/// Le regolazioni a mano del DJ: toccarne una fa diventare lo stile Manuale.
private struct MixTuning: View {
    private var techniques: [Choice<Int>] {
        [tr("Automatic"), tr("Beat-matched"), "Drop", "Mashup", tr("Filter"), tr("Echo"), tr("Crossfade"), tr("Drop swap")].enumerated().map { Choice($0.offset, $0.element) }
    }

    var body: some View {
        let mix = K.mix
        let tune: @MainActor () -> Void = { K.mix.tune() }
        VStack(alignment: .leading, spacing: 20) {
            SettingWords(title: tr("Technique"), note: tr("If two songs can't handle that choice, the DJ decides"))
            Chips(options: techniques, chosen: Binding { mix.technique } set: { mix.technique = $0; mix.tune() })
            MixSlider(title: tr("Mix length"), note: tr("Rounded to whole bars"), shown: "\(4 + percent(mix.length, 60)) s", path: \.length, then: tune)
            MixSwitch(title: tr("Match the tempo"), note: tr("Brings the incoming song to the speed of the outgoing one"), path: \.beatMatch, then: tune)
            MixSlider(title: tr("Maximum speed change"), note: tr("Beyond this limit songs aren't beat-matched"), shown: "±\(percent(mix.tempo, 16)) %", path: \.tempo, then: tune)
            MixSwitch(title: tr("Respect the key"), note: tr("Shortens the mix when the two songs clash"), path: \.harmonic, then: tune)
            MixSwitch(title: tr("Filters and echo"), note: tr("Used when the songs can't be beat-matched"), path: \.effects, then: tune)
            MixSlider(title: tr("Intensity"), note: tr("How strong the bass swap, filters and echo are"), shown: "\(percent(mix.intensity)) %", path: \.intensity, then: tune)
        }
    }
}

// MARK: Servizi

/// Chi traduce con un modello: il servizio, il modello e la chiave.
private struct TranslatorOptions: View {
    @Environment(\.colors) private var colors

    var body: some View {
        let translator = K.translator
        VStack(alignment: .leading, spacing: 12) {
            if translator.engine == 3 {
                SettingLine(hint: tr("Model"), given: translator.model) { use(model: $0) }
                Button(tr("List"), systemImage: "magnifyingglass") { translator.findModels() }.buttonStyle(.borderless)
                if !translator.models.isEmpty {
                    Chips(options: translator.models.map { Choice($0, $0) }, chosen: Binding { translator.model } set: { use(model: $0) })
                }
            }
            if !translator.note.isEmpty { Text(translator.note).font(.footnote).foregroundStyle(colors.onSurfaceVariant) }
            if translator.engine >= 2 {
                SettingLine(hint: tr("API key"), given: translator.key, button: tr("Use"), secret: true) {
                    translator.key = $0
                    translator.changedOptions()
                }
                Text(tr("The key stays on this") + " " + K.look.here + tr(", out of your backups.")).font(.footnote).foregroundStyle(colors.onSurfaceVariant)
            }
        }
    }

    private func use(model: String) {
        K.translator.model = model
        K.translator.changedOptions()
    }
}

/// I programmi che possono comandare Kalulu, ognuno con la sua chiave.
private struct Clients: View {
    @Environment(\.colors) private var colors

    var body: some View {
        let outside = K.outside
        VStack(alignment: .leading, spacing: 14) {
            if !outside.note.isEmpty { Text(outside.note).font(.footnote).foregroundStyle(colors.onSurfaceVariant) }
            ForEach(outside.clients, id: \.id) { client in
                HStack {
                    SettingWords(title: client.name, note: client.note)
                    Spacer(minLength: 8)
                    Button(tr("Revoke"), role: .destructive) { outside.revoke(client.id) }.buttonStyle(.borderless)
                }
            }
            SettingLine(hint: tr("Client name"), button: tr("Add client"), empties: true) { outside.add($0) }
            if !outside.key.isEmpty {
                Text(tr("Copy it now. It won't be shown again.")).fontWeight(.semibold).foregroundStyle(colors.tertiary)
                HStack {
                    Text(outside.key).font(.footnote.monospaced()).foregroundStyle(colors.onSurfaceVariant)
                    Spacer(minLength: 8)
                    Button(tr("Copy")) { outside.copyKey(); outside.key = "" }.buttonStyle(.borderless)
                }
            }
        }
    }
}

private struct AccountRows: View {
    var body: some View {
        let accounts = K.accounts
        VStack(spacing: 16) {
            AccountRow(title: "YouTube Music", name: accounts.google, note: accounts.googleNote, kind: .google)
            AccountRow(title: "Spotify", name: accounts.spotify, note: accounts.spotifyNote, kind: .spotify)
            AccountRow(title: "Last.fm", name: accounts.lastfm, note: accounts.lastfm.isEmpty ? "" : tr("Your plays go to the profile"), kind: .lastfm)
            AccountRow(title: "ListenBrainz", name: accounts.listenbrainz, note: accounts.listenbrainz.isEmpty ? "" : tr("Your plays go to the profile"), kind: .listenbrainz)
        }
    }
}

private struct AccountRow: View {
    let title, name, note: String
    let kind: K.Dialog
    @Environment(\.colors) private var colors

    var body: some View {
        let on = !name.isEmpty
        let said = [name, note].filter { !$0.isEmpty }.joined(separator: " · ")
        HStack(spacing: 14) {
            Image(systemName: on ? "checkmark" : "link").foregroundStyle(on ? colors.primary : colors.onSurfaceVariant).frame(width: 24).accessibilityHidden(true)
            SettingWords(title: title, note: said.isEmpty ? tr("Not connected") : said)
            Spacer(minLength: 8)
            Button(on ? tr("Sign out") : tr("Connect account"), role: on ? .destructive : nil) {
                if on { K.accounts.logout(kind) } else { K.accounts.error = ""; K.nav.dialog = kind }
            }
            .buttonStyle(.borderless)
        }
    }
}

private struct DiscordAccount: View {
    @Environment(\.colors) private var colors
    @State private var asks = false

    var body: some View {
        let discord = K.presence
        VStack(alignment: .leading, spacing: 14) {
            HStack(spacing: 14) {
                ZStack {
                    if discord.busy { LoadingShape(size: 32) } else if discord.photo.shown { PictureView(picture: discord.photo) } else {
                        Image(systemName: "bubble.left.and.bubble.right.fill").foregroundStyle(colors.onPrimaryContainer)
                    }
                }
                .frame(width: 52, height: 52)
                .background(colors.primaryContainer)
                .clipShape(.circle)
                SettingWords(title: discord.signed ? discord.name : tr("Connect account"), note: discord.note)
                Spacer(minLength: 8)
                Button(discord.signed ? tr("Disconnect") : tr("Sign in")) { if discord.signed { asks = true } else { discord.login() } }
                    .buttonStyle(.borderless)
                    .disabled(discord.busy)
            }
            if !discord.error.isEmpty { Text(discord.error).fontWeight(.semibold).foregroundStyle(colors.primary) }
        }
        .confirmationDialog("Discord", isPresented: $asks, titleVisibility: .visible) {
            Button(tr("Disconnect"), role: .destructive) { K.presence.logout() }
            Button(tr("Cancel"), role: .cancel) {}
        } message: { Text(tr("You'll be disconnected from Discord and your friends will no longer see what you're playing.")) }
    }
}

/// Come si vede sul profilo di Discord. In modifica si tocca la riga da cambiare.
private struct DiscordPreview: View {
    @Environment(\.colors) private var colors
    @Environment(Player.self) private var player
    @State private var template = ""

    var body: some View {
        let discord = K.presence
        VStack(alignment: .leading, spacing: 14) {
            HStack {
                VStack(alignment: .leading, spacing: 2) {
                    Text(discord.verb).font(.caption).foregroundStyle(colors.onSurfaceVariant)
                    line("name", discord.title, .system(size: 17, weight: .bold), colors.onSurface)
                }
                Spacer(minLength: 8)
                Button(discord.editing ? tr("Done") : tr("Edit")) { discord.edit(!discord.editing) }.buttonStyle(.borderless)
            }
            HStack(spacing: 16) {
                art
                VStack(alignment: .leading, spacing: 4) {
                    line("details", discord.details, .system(size: 16, weight: .semibold), colors.onSurface)
                    line("state", discord.state, .system(size: 14), colors.onSurfaceVariant)
                    if !discord.album.isEmpty || discord.editing { line("album", discord.album, .system(size: 14), colors.onSurfaceVariant) }
                    Text(discord.song ? clock(player.position()) + " / " + clock(player.length) : "1:02 / 3:20")
                        .font(.caption).monospacedDigit().foregroundStyle(colors.onSurfaceVariant)
                }
            }
            ForEach(discord.buttons.indices, id: \.self) { i in
                line("button\(i + 1)", discord.buttons[i], .system(size: 15, weight: .semibold), colors.onSurface, center: true)
                    .padding(.vertical, 8)
                    .background(colors.containerHighest, in: .rect(cornerRadius: 12))
            }
            if discord.editing { editor }
        }
        .task(id: discord.target) {
            let target = K.presence.target
            guard !target.isEmpty else { return }
            let text = await K.presence.template(target)
            if !Task.isCancelled { template = text }
        }
    }

    private var art: some View {
        ZStack {
            if K.presence.song, let song = player.song { Cover(song: song, side: 96) } else {
                colors.containerHighest
                Image(systemName: "music.note").font(.system(size: 34)).foregroundStyle(colors.onSurfaceVariant)
            }
        }
        .frame(width: 96, height: 96)
        .clipShape(.rect(cornerRadius: 12))
        .accessibilityHidden(true)
    }

    @ViewBuilder
    private var editor: some View {
        let target = K.presence.target
        if target.isEmpty {
            Text(tr("Tap a line in the preview to edit it")).font(.footnote).foregroundStyle(colors.onSurfaceVariant)
        } else {
            SettingLine(hint: target == "name" ? "Kalulu" : "", given: template) {
                K.presence.save(target, $0)
                K.presence.target = ""
            }
            .id(target)
            // In Slint le graffe si scrivono doppie.
            Text(tr("You can use {{song.name}}, {{artist.name}}, {{album.name}} and their .url. Leave empty to go back to the original.")
                .replacingOccurrences(of: "{{", with: "{").replacingOccurrences(of: "}}", with: "}"))
                .font(.footnote).foregroundStyle(colors.onSurfaceVariant)
        }
    }

    private func line(_ id: String, _ text: String, _ font: Font, _ ink: Color, center: Bool = false) -> some View {
        let (editing, chosen) = (K.presence.editing, K.presence.editing && K.presence.target == id)
        return Button { K.presence.target = id } label: {
            Text(text.isEmpty ? " " : text).font(font).foregroundStyle(ink).lineLimit(1)
                .padding(.horizontal, editing || center ? 8 : 0)
                .padding(.vertical, editing ? 5 : 0)
                .frame(maxWidth: editing || center ? .infinity : nil, alignment: center ? .center : .leading)
                .background(colors.primary.opacity(editing ? 0.1 : 0), in: .rect(cornerRadius: 8))
                .overlay { if chosen { RoundedRectangle(cornerRadius: 8).stroke(colors.primary, lineWidth: 2) } }
                .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .allowsHitTesting(editing)
        .accessibilityAddTraits(chosen ? .isSelected : [])
    }
}

// MARK: Aggiornamenti

private struct UpdateCard: View {
    @Environment(\.colors) private var colors

    var body: some View {
        let update = K.update
        let ready = !update.action.isEmpty
        VStack(alignment: .leading, spacing: 16) {
            HStack(spacing: 14) {
                Image(systemName: ready ? "arrow.down.circle.fill" : update.failed ? "exclamationmark.circle.fill" : "checkmark")
                    .font(.system(size: 20, weight: .semibold))
                    .foregroundStyle(update.failed ? colors.tertiary : colors.onPrimaryContainer)
                    .frame(width: 48, height: 48)
                    .background(update.failed ? colors.tertiary.opacity(0.2) : colors.primaryContainer, in: .rect(cornerRadius: 16))
                    .accessibilityHidden(true)
                VStack(alignment: .leading, spacing: 2) {
                    Text(update.state).font(.headline).foregroundStyle(colors.onSurface)
                    if !update.note.isEmpty { Text(update.note).font(.footnote).foregroundStyle(colors.onSurfaceVariant) }
                }
            }
            if update.busy {
                if update.progress >= 0 {
                    ProgressView(value: min(1, update.progress))
                    Button(tr("Cancel")) { update.cancel() }.buttonStyle(.borderless)
                } else { ProgressView().frame(maxWidth: .infinity) }
            } else if ready {
                HStack(spacing: 10) {
                    WideButton(tr("What's new"), icon: "info.circle", fills: true) { update.read() }
                    WideButton(update.action, icon: "arrow.down", main: true, fills: true) { update.act() }
                }
            } else {
                WideButton(tr("Check for updates"), icon: "arrow.clockwise", fills: true) { update.check() }
            }
        }
    }
}

// MARK: Copie di riserva

/// Le copie da cui ripartire, e che cosa fare dei dati di adesso. Nella configurazione iniziale (`starting`) Kalulu le
/// cerca da sé e non c'è ancora niente da unire.
struct RestoringView: View {
    var starting = false
    @Environment(\.colors) private var colors

    var body: some View {
        VStack(spacing: 10) {
            if starting { found } else if K.restoring.picking {
                copies
                WideButton(tr("Choose another file"), icon: "folder", fills: true) { K.restoring.other() }.disabled(K.restoring.busy)
            } else { ways }
        }
    }

    private var copies: some View {
        ForEach(Array(K.restoring.copies.enumerated()), id: \.offset) { i, copy in
            way(copy.title, copy.note, copy.safety ? "arrow.counterclockwise" : "clock.arrow.circlepath", main: starting && i == 0) { K.restoring.open(i) }
        }
        .disabled(K.restoring.busy)
        .opacity(K.restoring.busy ? 0.5 : 1)
    }

    @ViewBuilder
    private var found: some View {
        let restoring = K.restoring
        if restoring.searching {
            LoadingShape()
            Text(tr("Looking for your backups…")).fontWeight(.semibold).foregroundStyle(colors.primary)
        } else if restoring.copies.isEmpty {
            Text(restoring.looked ? tr("There are no backups in this folder.") : tr("I didn't find any backups on my own. If you have one, show me where it is."))
                .foregroundStyle(colors.onSurface).frame(maxWidth: .infinity, alignment: .leading)
        } else { copies }
        // Uno accanto all'altro se le scritte ci stanno intere.
        ViewThatFits(in: .horizontal) {
            HStack(spacing: 10) { places }
            VStack(spacing: 10) { places }
        }
        .disabled(restoring.busy)
    }

    @ViewBuilder
    private var places: some View {
        WideButton(tr("Look in a folder"), icon: "magnifyingglass", fills: true) { K.restoring.folder() }
        WideButton(tr("Choose a file"), icon: "folder", fills: true) { K.restoring.other() }
    }

    @ViewBuilder
    private var ways: some View {
        way(tr("Merge with what I have"), tr("Adds the songs, playlists and history you're missing. Your settings stay as they are."), "plus") { choose(true) }
        way(tr("Replace everything"), tr("Your current library and settings will be replaced with those in the backup."), "arrow.counterclockwise") { choose(false) }
        Text(tr("Either way, Kalulu first saves a copy of your current data.")).font(.footnote).foregroundStyle(colors.onSurfaceVariant)
    }

    private func choose(_ merge: Bool) {
        K.nav.dialog = .none
        K.restoring.choose(merge)
    }

    private func way(_ title: String, _ note: String, _ icon: String, main: Bool = false, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            HStack(spacing: 16) {
                Image(systemName: icon).font(.system(size: 20)).foregroundStyle(main ? colors.onPrimary : colors.primary).frame(width: 26)
                VStack(alignment: .leading, spacing: 2) {
                    Text(title).fontWeight(.semibold).foregroundStyle(main ? colors.onPrimary : colors.onSurface)
                    if !note.isEmpty { Text(note).font(.footnote).foregroundStyle(main ? colors.onPrimary.opacity(0.8) : colors.onSurfaceVariant) }
                }
                .multilineTextAlignment(.leading)
                Spacer(minLength: 0)
            }
            .padding(16)
            .background(main ? colors.primary : starting ? colors.containerHighest : colors.onSurface.opacity(0.06), in: .rect(cornerRadius: Radius.medium))
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
    }
}

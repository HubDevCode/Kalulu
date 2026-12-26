import SwiftUI
import UniformTypeIdentifiers

/// Una finestra dal basso col titolo e la crocetta di iOS.
struct SheetPage<Content: View>: View {
    let title: String
    var detents: Set<PresentationDetent> = [.medium, .large]
    @ViewBuilder var content: Content
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            content
                .navigationTitle(title)
                .toolbarTitleDisplayMode(.inline)
                .toolbar { ToolbarItem(placement: .cancellationAction) { Button(role: .close) { dismiss() } } }
        }
        .sheetStyle(detents)
    }
}

/// Le righe delle finestre lasciano passare un po' del vetro che hanno dietro.
extension View {
    func glassRow(_ colors: Palette) -> some View { listRowBackground(colors.containerHigh.opacity(0.6)) }
}

struct QueueSheet: View {
    @Environment(\.colors) private var colors
    @Environment(Player.self) private var player

    var body: some View {
        SheetPage(title: tr("Queue"), detents: [.large]) {
            ScrollViewReader { scroll in
                List {
                    ForEach(Array(player.queue.enumerated()), id: \.element.id) { i, song in
                        let now = i == player.index
                        Button { player.jump(to: i) } label: {
                            HStack(spacing: 12) {
                                Artwork(song: song, size: 44)
                                VStack(alignment: .leading, spacing: 2) {
                                    Text(song.title).font(.system(size: 15, weight: .semibold)).foregroundStyle(now ? colors.onPrimaryContainer : colors.onSurface)
                                    Text(song.artist).font(.system(size: 13)).foregroundStyle(now ? colors.onPrimaryContainer.opacity(0.8) : colors.onSurfaceVariant)
                                }
                                .lineLimit(1)
                                Spacer(minLength: 0)
                                if now { Image(systemName: "waveform").foregroundStyle(colors.onPrimaryContainer).symbolEffect(.variableColor.iterative, isActive: player.playing) }
                            }
                            .contentShape(.rect)
                        }
                        .buttonStyle(.plain)
                        .listRowBackground(now ? colors.primaryContainer.opacity(0.9) : colors.containerHigh.opacity(0.6))
                        .deleteDisabled(now)
                        .id(song.id)
                    }
                    .onMove { player.move(from: $0, to: $1) }
                    .onDelete { player.remove(at: $0) }
                }
                .onAppear { scroll.scrollTo(player.song?.id, anchor: .center) }
            }
            .toolbar {
                ToolbarItemGroup(placement: .topBarTrailing) {
                    Button(tr("Shuffle"), systemImage: "shuffle") { withAnimation(.snappy) { player.shuffle() } }
                    Button(tr("Clear queue"), systemImage: "trash") { withAnimation(.snappy) { player.clearQueue() } }
                    EditButton()
                }
            }
        }
    }
}

struct DevicesSheet: View {
    @Environment(\.colors) private var colors
    @Environment(Player.self) private var player
    @State private var devices: [Device] = []
    @State private var code = ""

    var body: some View {
        @Bindable var player = player
        SheetPage(title: tr("Devices")) {
            List {
                Section {
                    row(Device(id: "", name: tr("This phone"), note: tr("Speaker or headphones"), icon: "iphone"), on: player.device == nil) { player.device = nil }
                    HStack(spacing: 12) {
                        Image(systemName: "speaker.fill")
                        Slider(value: $player.volume).accessibilityLabel(tr("Volume"))
                        Image(systemName: "speaker.wave.3.fill")
                    }
                    .foregroundStyle(colors.onSurfaceVariant)
                }
                .glassRow(colors)
                Section(tr("Nearby")) {
                    ForEach(devices) { device in row(device, on: player.device == device) { player.device = device } }
                    if devices.isEmpty { HStack { LoadingShape(size: 28); Text(tr("Searching…")) } }
                }
                .glassRow(colors)
                Section {
                    HStack {
                        TextField(tr("Pairing code"), text: $code).keyboardType(.numberPad)
                        Button(tr("Connect")) { code = "" }.disabled(code.count < 4)
                    }
                } footer: {
                    Text(tr("You'll find the code in the devices window of the other Kalulu"))
                }
                .glassRow(colors)
            }
            .task { devices = await player.engine.devices() }
        }
    }

    private func row(_ device: Device, on: Bool, pick: @escaping () -> Void) -> some View {
        Button { withAnimation(.snappy) { pick() } } label: {
            HStack(spacing: 14) {
                Image(systemName: device.icon).font(.system(size: 20)).foregroundStyle(on ? colors.primary : colors.onSurfaceVariant).frame(width: 30)
                VStack(alignment: .leading, spacing: 1) {
                    Text(device.name).foregroundStyle(on ? colors.primary : colors.onSurface).fontWeight(on ? .semibold : .regular)
                    Text(device.note).font(.footnote).foregroundStyle(colors.onSurfaceVariant)
                }
                Spacer()
                if on { Image(systemName: "checkmark").foregroundStyle(colors.primary) }
            }
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
    }
}

struct SleepSheet: View {
    @Environment(\.colors) private var colors
    @Environment(\.dismiss) private var dismiss
    @Environment(Player.self) private var player
    @Environment(Prefs.self) private var prefs
    @State private var hours = 0
    @State private var minutes = 30

    private var active: Bool { player.sleepAt != nil || player.sleepsAfterSong }

    var body: some View {
        SheetPage(title: tr("Sleep timer"), detents: [.large]) {
            ScrollView {
                VStack(spacing: 18) {
                    if active {
                        VStack(spacing: 6) {
                            Image(systemName: "moon.stars.fill").font(.system(size: 44)).foregroundStyle(colors.primary)
                            if let at = player.sleepAt {
                                Text(at, style: .timer).font(.system(size: 52, weight: .bold).monospacedDigit()).foregroundStyle(colors.onSurface)
                            } else {
                                Text(tr("Music stops at the end of the song")).font(.system(size: 18, weight: .semibold)).foregroundStyle(colors.onSurface)
                            }
                        }
                        .padding(.vertical, 30)
                    } else {
                        HStack(spacing: 0) {
                            wheel(tr("Hours"), $hours, 0..<13)
                            wheel(tr("Minutes"), $minutes, 0..<60)
                        }
                        .frame(height: 180)
                        GlassEffectContainer(spacing: 8) {
                            HStack(spacing: 8) {
                                ForEach([15, 30, 45, 60], id: \.self) { value in
                                    WideButton("\(value)", fills: true) { withAnimation(.snappy) { (hours, minutes) = (value / 60, value % 60) } }
                                }
                            }
                        }
                        WideButton(tr("End of song"), icon: "music.note", fills: true) { player.sleepAfterSong(); dismiss() }
                    }
                    Panel {
                        VStack(spacing: 14) {
                            option(tr("Finish the song"), tr("When time runs out, lets the current song finish"), "finish-song")
                            option(tr("Crossfade"), tr("Slowly lowers the volume during the last minute"), "fade-out")
                        }
                    }
                    if active {
                        WideButton(tr("Turn off"), icon: "xmark", main: true, fills: true) { withAnimation(.snappy) { player.wake() } }
                    } else {
                        WideButton(tr("Start"), icon: "moon.fill", main: true, fills: true) { player.sleep(in: Double(hours * 3600 + minutes * 60)); dismiss() }
                            .disabled(hours + minutes == 0)
                    }
                }
                .padding(16)
            }
        }
    }

    private func wheel(_ title: String, _ value: Binding<Int>, _ range: Range<Int>) -> some View {
        VStack(spacing: 0) {
            Text(title).font(.system(size: 13)).foregroundStyle(colors.onSurfaceVariant)
            Picker(title, selection: value) { ForEach(range, id: \.self) { Text("\($0)").font(.system(size: 26, weight: .semibold)).tag($0) } }.pickerStyle(.wheel)
        }
    }

    private func option(_ title: String, _ note: String, _ id: String) -> some View {
        Toggle(isOn: prefs.isOn(id)) {
            VStack(alignment: .leading, spacing: 2) {
                Text(title).foregroundStyle(colors.onSurface)
                Text(note).font(.footnote).foregroundStyle(colors.onSurfaceVariant)
            }
        }
    }
}

struct TempoSheet: View {
    @Environment(\.colors) private var colors
    @Environment(Player.self) private var player
    @Environment(Prefs.self) private var prefs

    var body: some View {
        SheetPage(title: tr("Speed and pitch")) {
            ScrollView {
                VStack(spacing: 16) {
                    Panel {
                        VStack(spacing: 14) {
                            slider(tr("Speed"), String(format: "%.2f×", prefs.number("speed")), Binding { prefs.number("speed") } set: { set($0, prefs.number("pitch")) }, 0.5...2, 0.05)
                            slider(tr("Pitch"), String(format: "%+.1f", prefs.number("pitch")), Binding { prefs.number("pitch") } set: { set(prefs.number("speed"), $0) }, -12...12, 0.5)
                                .disabled(prefs.flag("varispeed"))
                            Toggle(isOn: Binding { prefs.flag("varispeed") } set: { prefs.set("varispeed", $0 ? 1 : 0); set(prefs.number("speed"), $0 ? 0 : prefs.number("pitch")) }) {
                                VStack(alignment: .leading, spacing: 2) {
                                    Text(tr("Like a record")).foregroundStyle(colors.onSurface)
                                    Text(tr("Pitch follows speed")).font(.footnote).foregroundStyle(colors.onSurfaceVariant)
                                }
                            }
                        }
                    }
                    GlassEffectContainer(spacing: 8) {
                        HStack(spacing: 8) {
                            preset(tr("Normal"), 1, linked: false)
                            preset("Slowed", 0.85, linked: true)
                            preset("Nightcore", 1.25, linked: true)
                        }
                    }
                }
                .padding(16)
            }
        }
    }

    /// Come un disco, il tono viene da sé: dodici semitoni ogni volta che la velocità raddoppia.
    private func set(_ speed: Double, _ pitch: Double) {
        player.bend(speed: speed, pitch: prefs.flag("varispeed") ? (12 * log2(speed) * 10).rounded() / 10 : pitch)
    }

    private func preset(_ title: String, _ speed: Double, linked: Bool) -> some View {
        WideButton(title, main: prefs.number("speed") == speed, fills: true) {
            withAnimation(.snappy) {
                prefs.set("varispeed", linked ? 1 : 0)
                set(speed, 0)
            }
        }
    }

    private func slider(_ title: String, _ shown: String, _ value: Binding<Double>, _ range: ClosedRange<Double>, _ step: Double) -> some View {
        VStack(spacing: 4) {
            HStack {
                Text(title).font(.system(size: 16, weight: .semibold)).foregroundStyle(colors.onSurface)
                Spacer()
                Text(shown).font(.system(size: 16, weight: .bold).monospacedDigit()).foregroundStyle(colors.primary)
            }
            Slider(value: value, in: range, step: step).accessibilityLabel(title)
        }
    }
}

struct AccountSheet: View {
    @Environment(\.colors) private var colors
    @Environment(Nav.self) private var nav

    var body: some View {
        SheetPage(title: tr("Account"), detents: [.large]) {
            List {
                Section {
                    VStack(spacing: 10) {
                        Bunny(ink: colors.onPrimaryContainer).frame(width: 110).background(colors.primaryContainer, in: Cookie(sides: 12, depth: 0.035))
                        Text(tr("They're optional: you can listen without signing in.")).font(.subheadline).foregroundStyle(colors.onSurfaceVariant).multilineTextAlignment(.center)
                    }
                    .frame(maxWidth: .infinity)
                    .listRowBackground(Color.clear)
                }
                Section {
                    signIn("YouTube Music", "play.circle.fill", 0xFF0033)
                    signIn("Spotify", "music.note.list", 0x1ED760)
                }
                .glassRow(colors)
                Section {
                    link(.history); link(.stats); link(.services); link(.settings)
                }
                .glassRow(colors)
            }
        }
    }

    private func signIn(_ name: String, _ icon: String, _ ink: UInt32) -> some View {
        Button { nav.say(tr("Signing in arrives with the engine")) } label: {
            HStack(spacing: 14) {
                Image(systemName: icon).font(.system(size: 26)).foregroundStyle(Color(hex: ink)).frame(width: 34)
                VStack(alignment: .leading, spacing: 1) {
                    Text(name).foregroundStyle(colors.onSurface)
                    Text(tr("Not signed in")).font(.footnote).foregroundStyle(colors.onSurfaceVariant)
                }
                Spacer()
                Text(tr("Sign in")).font(.subheadline.weight(.semibold)).foregroundStyle(colors.primary)
            }
        }
    }

    private func link(_ spot: Spot) -> some View {
        Button { nav.go(spot) } label: { Label(spot.title, systemImage: spot.icon).foregroundStyle(colors.onSurface) }
    }
}

struct NewPlaylistSheet: View {
    var song: Song?
    @Environment(\.colors) private var colors
    @Environment(\.dismiss) private var dismiss
    @Environment(Library.self) private var library
    @State private var name = ""
    @FocusState private var writing: Bool

    var body: some View {
        SheetPage(title: tr("New playlist"), detents: [.medium]) {
            VStack(spacing: 18) {
                TextField(tr("Playlist name"), text: $name)
                    .font(.system(size: 20, weight: .semibold))
                    .multilineTextAlignment(.center)
                    .focused($writing)
                    .onSubmit(create)
                    .padding(18)
                    .glass(in: .rect(cornerRadius: Radius.medium))
                WideButton(tr("Create"), icon: "checkmark", main: true, fills: true, action: create).disabled(name.isEmpty)
                Spacer()
            }
            .padding(16)
            .onAppear { writing = true }
        }
    }

    private func create() {
        guard !name.isEmpty else { return }
        library.create(name, with: song)
        dismiss()
    }
}

struct AddToSheet: View {
    let song: Song
    @Environment(\.colors) private var colors
    @Environment(\.dismiss) private var dismiss
    @Environment(Library.self) private var library
    @Environment(Nav.self) private var nav
    @State private var making = false

    var body: some View {
        SheetPage(title: tr("Add to playlist")) {
            List {
                Button { making = true } label: { Label(tr("New playlist"), systemImage: "plus").foregroundStyle(colors.primary) }.glassRow(colors)
                ForEach(library.playlists) { list in
                    Button {
                        nav.say(trf("Added to %@", list.title))
                        dismiss()
                    } label: {
                        HStack(spacing: 12) {
                            Artwork(song: list, size: 44)
                            VStack(alignment: .leading) {
                                Text(list.title).foregroundStyle(colors.onSurface)
                                Text(list.artist).font(.footnote).foregroundStyle(colors.onSurfaceVariant)
                            }
                        }
                    }
                    .glassRow(colors)
                }
            }
            .sheet(isPresented: $making) { NewPlaylistSheet(song: song) }
        }
    }
}

/// La cartolina da condividere, nei colori del brano.
struct ShareSheet: View {
    let song: Song
    @Environment(\.colors) private var colors
    @Environment(\.displayScale) private var scale
    @Environment(Prefs.self) private var prefs
    @State private var format = 0
    @State private var back = 0
    @State private var cover: UIImage?
    @State private var card: Image?

    private var size: CGSize { [CGSize(width: 320, height: 320), CGSize(width: 270, height: 480), CGSize(width: 320, height: 400)][format] }
    private var link: URL {
        URL(string: prefs.pick("song-link") == 1 ? "https://song.link/y/\(song.id)" : "https://music.youtube.com/watch?v=\(song.id)") ?? URL(string: "https://music.youtube.com")!
    }

    var body: some View {
        SheetPage(title: tr("Share"), detents: [.large]) {
            ScrollView {
                VStack(spacing: 16) {
                    poster.clipShape(.rect(cornerRadius: Radius.panel)).shadow(color: .black.opacity(0.3), radius: 16, y: 8)
                    Picker(tr("Format"), selection: $format.animation(.snappy)) {
                        Text(tr("Square")).tag(0)
                        Text(tr("Story")).tag(1)
                        Text(tr("Vertical")).tag(2)
                    }
                    .pickerStyle(.segmented)
                    Chips(options: [Choice(0, tr("Blurred cover")), Choice(1, tr("Solid color")), Choice(2, tr("Gradient"))], chosen: $back).padding(.horizontal, -16)
                    GlassEffectContainer(spacing: 10) {
                        HStack(spacing: 10) {
                            if let card {
                                ShareLink(item: card, preview: SharePreview(song.title, image: card)) { label(tr("Image"), "photo", colors.onPrimary) }.buttonStyle(.plain).glass(colors.primary)
                            }
                            ShareLink(item: link) { label(tr("Link"), "link", colors.onSurface) }.buttonStyle(.plain).glass()
                        }
                    }
                }
                .padding(16)
            }
        }
        .task(id: [format, back]) {
            if cover == nil { cover = await Covers.shared.picture(of: song) }
            let renderer = ImageRenderer(content: poster.environment(\.colors, colors))
            renderer.scale = max(3, scale)
            card = renderer.uiImage.map { Image(uiImage: $0) }
        }
    }

    private func label(_ text: String, _ icon: String, _ ink: Color) -> some View {
        Label(text, systemImage: icon).font(.system(size: 15, weight: .semibold)).foregroundStyle(ink).frame(maxWidth: .infinity, minHeight: 48)
    }

    /// Tutto pronto in partenza: chi la disegna su un'immagine non aspetta le copertine.
    private var poster: some View {
        ZStack {
            Color(hex: song.shade)
            if back == 0, let cover { Image(uiImage: cover).resizable().scaledToFill().frame(width: size.width, height: size.height).blur(radius: 30, opaque: true).overlay(.black.opacity(0.3)) }
            if back == 1 { Color(hex: song.tint).mix(with: .black, by: 0.35) }
            if back == 2 { LinearGradient(colors: [Color(hex: song.tint), Color(hex: song.shade)], startPoint: .topLeading, endPoint: .bottomTrailing) }
            VStack(spacing: 12) {
                if let cover { Image(uiImage: cover).resizable().scaledToFit().frame(width: size.width * 0.58).clipShape(.rect(cornerRadius: 18)) }
                Text(song.title).font(.system(size: 20, weight: .bold))
                Text(song.artist).font(.system(size: 14)).opacity(0.8)
                Image("logo").renderingMode(.template).resizable().scaledToFit().frame(height: 12).opacity(0.7).padding(.top, 4)
            }
            .foregroundStyle(.white)
            .padding(16)
        }
        .frame(width: size.width, height: size.height)
        .clipped()
    }
}

struct DetailsSheet: View {
    let song: Song
    @Environment(\.colors) private var colors

    var body: some View {
        SheetPage(title: tr("Details")) {
            List {
                HStack(spacing: 14) {
                    Artwork(song: song, size: 72)
                    VStack(alignment: .leading) {
                        Text(song.title).font(.headline).foregroundStyle(colors.onSurface)
                        Text(song.artist).foregroundStyle(colors.onSurfaceVariant)
                    }
                }
                .listRowBackground(Color.clear)
                Section {
                    LabeledContent(tr("Album"), value: song.album.isEmpty ? "–" : song.album)
                    LabeledContent(tr("Duration"), value: clock(song.seconds))
                    LabeledContent(tr("Format"), value: "Opus · 160 kbps")
                    LabeledContent(tr("Volume"), value: "−7.2 LUFS")
                    LabeledContent("ID", value: song.id).textSelection(.enabled)
                }
                .glassRow(colors)
            }
        }
    }
}

struct ImportSheet: View {
    @Environment(\.colors) private var colors
    @Environment(\.dismiss) private var dismiss
    @Environment(Nav.self) private var nav
    @State private var link = ""
    @State private var choosing = false

    var body: some View {
        SheetPage(title: tr("Import playlists")) {
            List {
                Section(tr("From a link")) {
                    TextField("https://", text: $link).keyboardType(.URL).textInputAutocapitalization(.never).autocorrectionDisabled()
                    Button(tr("Import"), systemImage: "square.and.arrow.down", action: done).disabled(URL(string: link)?.host() == nil)
                }
                .glassRow(colors)
                Section {
                    Button(tr("Choose a file"), systemImage: "doc") { choosing = true }
                } footer: {
                    Text(tr("From Spotify, YouTube and other services, or from a file"))
                }
                .glassRow(colors)
            }
            .fileImporter(isPresented: $choosing, allowedContentTypes: [.commaSeparatedText, .json, .plainText, .m3uPlaylist]) { if case .success = $0 { done() } }
        }
    }

    private func done() {
        nav.say(tr("Importing arrives with the engine"))
        dismiss()
    }
}

struct NicknameSheet: View {
    @Environment(\.dismiss) private var dismiss
    @Environment(Prefs.self) private var prefs
    @State private var name = ""
    @FocusState private var writing: Bool

    var body: some View {
        SheetPage(title: tr("Username"), detents: [.medium]) {
            VStack(spacing: 18) {
                TextField(tr("Username"), text: $name).font(.system(size: 20, weight: .semibold)).multilineTextAlignment(.center).focused($writing).onSubmit(save).padding(18).glass(in: .rect(cornerRadius: Radius.medium))
                WideButton(tr("Save"), icon: "checkmark", main: true, fills: true, action: save).disabled(name.isEmpty)
                Spacer()
            }
            .padding(16)
            .onAppear { (name, writing) = (prefs.text("nickname", "Alba"), true) }
        }
    }

    private func save() {
        guard !name.isEmpty else { return }
        prefs.set("nickname", text: name)
        dismiss()
    }
}

import SwiftUI

/// Portare qui la musica dagli altri servizi: da dove, che cosa, a che punto è, e com'è andata.
struct ImportsPage: View {
    @Environment(\.colors) private var colors
    @Environment(\.dismiss) private var dismiss
    @Environment(Nav.self) private var nav
    /// Si è mandato chi ascolta a collegare Spotify: al ritorno si va avanti da soli.
    @State private var waiting = false
    @FocusState private var writing: Bool
    private var imports: K.Imports { K.imports }
    private var step: K.ImportStep { imports.step }
    /// Indietro torna alla scelta di prima invece di uscire.
    private var inside: Bool { step == .link || step == .pick }

    var body: some View {
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 3) {
                if !imports.error.isEmpty, step != .done {
                    Text(imports.error).font(.system(size: 15)).foregroundStyle(colors.tertiary).padding(.horizontal, 4).padding(.bottom, 12)
                }
                switch step {
                case .from: sources
                case .link: link
                case .pick: pick
                case .run: rows
                case .done: outcome
                }
            }
            .padding(16)
        }
        .page(colors)
        .scrollDismissesKeyboard(.interactively)
        .safeAreaInset(edge: .bottom) { if step != .from { bottom.padding(.horizontal, 16).padding(.vertical, 10) } }
        .navigationTitle(title)
        .toolbarTitleDisplayMode(.inline)
        .navigationBarBackButtonHidden(inside)
        .toolbar {
            if inside {
                ToolbarItem(placement: .topBarLeading) { Button(tr("Back"), systemImage: "chevron.left") { imports.back() } }
            }
            if step == .pick, imports.rows.count > 1 {
                ToolbarItem(placement: .topBarTrailing) { Button(imports.allPicked ? tr("None") : tr("All")) { imports.toggleAll() } }
            }
        }
        .onAppear { nav.arrived(.imports) }
        .onChange(of: K.accounts.spotify) { _, who in
            guard waiting, !who.isEmpty else { return }
            waiting = false
            imports.spotify()
        }
    }

    private var title: String {
        switch step {
        case .pick where !imports.linked: "Spotify"
        case .run: imports.stopping ? tr("Stopping…") : tr("Importing…")
        case .done: tr("Done")
        default: tr("Import")
        }
    }

    // MARK: I passi

    @ViewBuilder
    private var sources: some View {
        let signed = !K.accounts.spotify.isEmpty
        let without = K.accounts.spotifyOff
        if !without {
            ImportLine(title: "Spotify", note: signed ? tr("Connected") : tr("Sign in to see your playlists"), logo: "logo-spotify", ink: Color(hex: 0x1ED760), first: true, leads: true) {
                if signed { return imports.spotify() }
                waiting = true
                K.accounts.error = ""
                K.nav.dialog = .spotify
            }
        }
        ImportLine(title: tr("Link"), note: tr("Even many at once"), icon: "link", first: without, leads: true) { imports.step = .link }
        ImportLine(title: tr("File"), note: tr("CSV, M3U or text"), icon: "doc.text", leads: true) { imports.openFile() }
        ImportLine(title: tr("Another app"), note: tr("From its backup"), icon: "square.stack", last: true, leads: true) { imports.openApp() }
        if !imports.last.isEmpty {
            part(tr("Last import"))
            ImportLine(title: imports.last, note: imports.lastNote, icon: "clock.arrow.circlepath", first: true, last: true, leads: true) { imports.review() }
        }
        if imports.busy { LoadingShape().frame(maxWidth: .infinity).padding(20) }
    }

    @ViewBuilder
    private var link: some View {
        TextEditor(text: Binding { imports.links } set: { imports.links = $0 })
            .focused($writing)
            .font(.system(size: 15))
            .foregroundStyle(colors.onSurface)
            .scrollContentBackground(.hidden)
            .textInputAutocapitalization(.never)
            .autocorrectionDisabled()
            .accessibilityLabel(tr("Links or list"))
            .overlay(alignment: .topLeading) {
                if imports.links.isEmpty {
                    Text(tr("Paste one link per line, or a list with one song per line.")).font(.system(size: 15)).foregroundStyle(colors.onSurfaceVariant)
                        .padding(.horizontal, 5).padding(.vertical, 8).allowsHitTesting(false).accessibilityHidden(true)
                }
            }
            .padding(12)
            .frame(height: 200)
            .background(colors.containerHigh, in: .rect(cornerRadius: Radius.large))
            .overlay { RoundedRectangle(cornerRadius: Radius.large).strokeBorder(colors.primary, lineWidth: writing ? 2 : 0) }
        Text(tr("Spotify, Apple Music, Deezer, Tidal, Amazon Music and YouTube Music.")).font(.system(size: 14)).foregroundStyle(colors.onSurfaceVariant).padding(.top, 9)
    }

    @ViewBuilder
    private var pick: some View {
        if !imports.linked {
            Picker(tr("Import"), selection: Binding { imports.tab } set: { imports.showTab($0) }) {
                Text(tr("Playlists")).tag(0)
                Text(tr("Albums")).tag(1)
                Text(tr("Liked")).tag(2)
            }
            .pickerStyle(.segmented)
            .padding(.bottom, 12)
        }
        if imports.rows.isEmpty {
            if imports.busy { LoadingShape().frame(maxWidth: .infinity).padding(40) } else if imports.error.isEmpty { Nothing(title: tr("Nothing here yet")) }
        }
        if imports.linked, imports.rows.count == 1 {
            TextField(tr("Playlist name"), text: Binding { imports.name } set: { imports.name = $0 })
                .foregroundStyle(colors.onSurface)
                .padding(.horizontal, 16)
                .frame(height: 48)
                .background(colors.containerHigh, in: .capsule)
                .padding(.bottom, 12)
        }
        rows
        if imports.linked { Toggle(tr("Add to liked songs"), isOn: Binding { imports.intoLikes } set: { imports.intoLikes = $0 }).foregroundStyle(colors.onSurface).padding(.horizontal, 8).padding(.top, 12) }
    }

    private var rows: some View {
        ForEach(imports.rows.indices, id: \.self) { i in
            let one = imports.rows[i]
            ImportLine(
                title: one.song.title, note: one.song.artist, song: Song(one.song), first: i == 0, last: i == imports.rows.count - 1,
                picked: one.picked, state: one.state, progress: one.progress, action: step == .run ? nil : { imports.toggle(i) }
            )
        }
    }

    @ViewBuilder
    private var outcome: some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(imports.found).font(.system(size: 64, weight: .heavy)).foregroundStyle(colors.primary).minimumScaleFactor(0.5).lineLimit(1)
            Text(imports.total).font(.system(size: 15)).foregroundStyle(colors.onSurfaceVariant)
        }
        .padding(.leading, 8)
        .accessibilityElement(children: .combine)
        songs(tr("Not imported"), imports.failed)
        songs(tr("To check"), imports.doubtful) { imports.check($0) }
        songs(tr("Not found"), imports.missing, pictured: false) { imports.find($0) }
        if !imports.more.isEmpty { Text(imports.more).font(.system(size: 14)).foregroundStyle(colors.onSurfaceVariant).frame(maxWidth: .infinity).padding(12) }
    }

    @ViewBuilder
    private func songs(_ title: String, _ all: [K.Song], pictured: Bool = true, action: ((Int) -> Void)? = nil) -> some View {
        if !all.isEmpty { part(title) }
        ForEach(all.indices, id: \.self) { i in
            ImportLine(
                title: all[i].title, note: all[i].artist, icon: "magnifyingglass", song: pictured ? Song(all[i]) : nil,
                first: i == 0, last: i == all.count - 1, leads: action != nil, action: action.map { act in { act(i) } }
            )
        }
    }

    private func part(_ title: String) -> some View {
        Text(title).font(.system(size: 14, weight: .semibold)).foregroundStyle(colors.primary).padding(.leading, 4).padding(.top, 18).padding(.bottom, 4).accessibilityAddTraits(.isHeader)
    }

    @ViewBuilder
    private var bottom: some View {
        switch step {
        case .from: EmptyView()
        case .link:
            let still = imports.busy || imports.links.isEmpty
            WideButton(imports.busy ? tr("Reading…") : tr("Continue"), icon: "arrow.right", main: true, fills: true) {
                writing = false
                imports.read(imports.links)
            }
            .disabled(still)
            .opacity(still ? 0.5 : 1)
        case .pick:
            VStack(spacing: 10) {
                if !K.accounts.google.isEmpty, !imports.intoLikes {
                    Toggle(tr("On YouTube Music too"), isOn: Binding { imports.youtube } set: { imports.youtube = $0 })
                        .foregroundStyle(colors.onSurface)
                        .padding(.horizontal, 18)
                        .frame(minHeight: 46)
                        .glass(touch: false)
                }
                WideButton(imports.picked > 0 ? trf("Import %@", imports.picked) : tr("Import"), icon: "square.and.arrow.down", main: true, fills: true) { imports.start() }
                    .disabled(imports.picked == 0)
                    .opacity(imports.picked == 0 ? 0.5 : 1)
            }
        case .run:
            WideButton(tr("Stop"), icon: "xmark", fills: true) { imports.cancel() }.disabled(imports.stopping).opacity(imports.stopping ? 0.5 : 1)
        case .done:
            WideButton(tr("Go to the library"), icon: "square.stack.fill", main: true, fills: true) { imports.finish() }
        }
    }
}

/// Una riga: icona o copertina, due scritte, e in fondo che cosa succede. Senza `action` non si tocca.
private struct ImportLine: View {
    let title: String
    let note: String
    var icon = ""
    /// Il marchio di un servizio, al posto dell'icona.
    var logo = ""
    var ink: Color?
    var song: Song?
    var first = false
    var last = false
    var leads = false
    var picked = false
    /// 0 niente, 1 in attesa, 2 in corso, 3 fatto, 4 non riuscito.
    var state = 0
    var progress = 0.0
    var action: (() -> Void)?
    @Environment(\.colors) private var colors

    var body: some View {
        let shape = UnevenRoundedRectangle(topLeadingRadius: first ? 20 : 4, bottomLeadingRadius: last ? 20 : 4, bottomTrailingRadius: last ? 20 : 4, topTrailingRadius: first ? 20 : 4)
        Button { action?() } label: {
            HStack(spacing: 14) {
                face
                VStack(alignment: .leading, spacing: 3) {
                    Text(title).font(.system(size: 15, weight: .medium)).foregroundStyle(picked ? colors.onSecondaryContainer : colors.onSurface)
                    if !note.isEmpty { Text(note).font(.system(size: 13)).foregroundStyle(picked ? colors.onSecondaryContainer.opacity(0.8) : colors.onSurfaceVariant) }
                }
                .lineLimit(1)
                Spacer(minLength: 0)
                end
            }
            .padding(.leading, 8)
            .padding(.trailing, 16)
            .frame(minHeight: 64)
            .background(picked ? colors.secondaryContainer : colors.container, in: shape)
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .allowsHitTesting(action != nil)
        .animation(.easeOut(duration: 0.15), value: picked)
        .accessibilityAddTraits(picked ? .isSelected : [])
        .accessibilityRemoveTraits(action == nil ? .isButton : [])
    }

    private var face: some View {
        ZStack {
            if let song {
                Artwork(song: song, size: 52)
            } else {
                RoundedRectangle(cornerRadius: 12).fill(colors.containerHighest)
                Group {
                    if logo.isEmpty { Image(systemName: icon).font(.system(size: 20)) } else { Image(logo).resizable().scaledToFit().frame(width: 30, height: 30) }
                }
                .foregroundStyle(ink ?? colors.onSurface)
            }
            if picked {
                RoundedRectangle(cornerRadius: 12).fill(colors.primary)
                Image(systemName: "checkmark").font(.system(size: 20, weight: .bold)).foregroundStyle(colors.onPrimary)
            }
        }
        .frame(width: 52, height: 52)
        .accessibilityHidden(true)
    }

    @ViewBuilder
    private var end: some View {
        if leads { Image(systemName: "chevron.right").font(.system(size: 14, weight: .semibold)).foregroundStyle(colors.onSurfaceVariant).accessibilityHidden(true) }
        switch state {
        case 2 where progress <= 0: LoadingShape(size: 28)
        case 2:
            ZStack {
                Circle().stroke(colors.outlineVariant, lineWidth: 3)
                Circle().trim(from: 0, to: min(1, progress)).stroke(colors.primary, style: StrokeStyle(lineWidth: 3, lineCap: .round)).rotationEffect(.degrees(-90))
            }
            .frame(width: 24, height: 24)
            .animation(.easeOut(duration: 0.3), value: progress)
            .accessibilityLabel("\(Int(min(1, progress) * 100))%")
        case 3: Image(systemName: "checkmark").font(.system(size: 17, weight: .bold)).foregroundStyle(colors.primary).accessibilityLabel(tr("Done"))
        case 4: Image(systemName: "xmark").font(.system(size: 17, weight: .bold)).foregroundStyle(colors.onSurfaceVariant).accessibilityLabel(tr("Not imported"))
        default: EmptyView()
        }
    }
}

/// Qual è quello giusto: i brani che potrebbero essere, o quelli cercati con altre parole.
struct ChoiceDialog: View {
    @Environment(\.colors) private var colors
    @State private var looking = false
    @FocusState private var writing: Bool
    private var imports: K.Imports { K.imports }

    var body: some View {
        ScrollView {
            LazyVStack(spacing: 3) {
                Text(imports.wanted).font(.system(size: 14)).foregroundStyle(colors.onSurfaceVariant).frame(maxWidth: .infinity, alignment: .leading).padding(.bottom, 11)
                if looking {
                    TextField(tr("Search for a song"), text: Binding { imports.words } set: { imports.words = $0 })
                        .focused($writing)
                        .onAppear { writing = true }
                        .submitLabel(.search)
                        .onSubmit { imports.look(imports.words) }
                        .foregroundStyle(colors.onSurface)
                        .padding(.horizontal, 16)
                        .frame(height: 48)
                        .background(colors.containerHighest, in: .capsule)
                        .padding(.bottom, 11)
                }
                if imports.weighing {
                    LoadingShape().padding(24)
                } else if imports.choices.isEmpty {
                    Text(tr("No results")).foregroundStyle(colors.onSurfaceVariant).padding(24)
                } else {
                    ForEach(imports.choices.indices, id: \.self) { i in
                        let one = imports.choices[i]
                        ImportLine(title: one.song.title, note: one.song.artist, song: Song(one.song), first: i == 0, last: i == imports.choices.count - 1, picked: one.picked) { imports.choose(i) }
                    }
                }
            }
            .padding(16)
        }
        .safeAreaInset(edge: .bottom) {
            WideButton(looking ? tr("Search") : tr("Search for another one"), icon: "magnifyingglass", fills: true) {
                if looking {
                    writing = false
                    imports.look(imports.words)
                } else {
                    withAnimation(.snappy) { looking = true }
                }
            }
            .padding(16)
        }
    }
}

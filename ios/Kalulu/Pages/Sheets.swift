import SwiftUI

/// Una finestra dal basso col titolo e la crocetta di iOS.
struct SheetPage<Content: View>: View {
    let title: String
    var detents: Set<SheetHeight> = [.medium, .large]
    @ViewBuilder var content: Content
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            content
                .navigationTitle(title)
                .toolbarTitleDisplayMode(.inline)
                .toolbar { ToolbarItem(placement: .cancellationAction) { Button(role: .close) { dismiss() } } }
                // Il fondo è il vetro della finestra.
                .containerBackground(.clear, for: .navigation)
        }
        .padding(.top, 12)
        .sheetHeights(detents)
    }
}

/// Le righe delle finestre lasciano passare un po' del vetro che hanno dietro.
extension View {
    func glassRow(_ colors: Palette) -> some View { listRowBackground(colors.containerHigh.opacity(0.6)) }
}

/// La finestra che chiede il motore.
struct DialogView: View {
    let dialog: K.Dialog

    var body: some View {
        switch dialog {
        // Le scorciatoie sono della tastiera; Discord apre da sé il suo sito.
        case .none, .help, .discord: EmptyView()
        case .sleep: SleepDialog()
        case .tempo: TempoDialog()
        case .devices: DevicesDialog()
        case .nickname: NicknameDialog()
        case .guest: GuestDialog()
        case .choice: SheetPage(title: K.imports.choosing) { ChoiceDialog() }
        case .playlist: AddToSheet()
        case .rename: RenameSheet()
        case .details: DetailsSheet()
        case .artists: ArtistsSheet()
        case .version: VersionSheet()
        case .account: AccountSheet()
        case .spotify, .google, .netease, .qqmusic, .lastfm, .listenbrainz, .sonosphere, .teal: LoginSheet(to: dialog)
        case .token: TokenSheet()
        case .channels: ChannelsSheet()
        case .share: ShareSheet(words: false)
        case .verses: ShareSheet(words: true)
        case .gift: GiftSheet()
        case .report: ReportSheet()
        case .update: UpdateSheet()
        case .news: NewsSheet()
        case .backup: BackupSheet()
        }
    }
}

// MARK: Il menu

/// Tutto ciò che si può fare con un brano o una raccolta. Le voci le decide il motore.
struct MenuSheet: View {
    /// Nell'ordine di `menu.rs`.
    private static let icons = [
        "dot.radiowaves.left.and.right", "text.badge.plus", "square.and.arrow.up", "shuffle", "text.line.first.and.arrowtriangle.forward",
        "text.append", "minus.circle", "pin", "square.stack", "hand.thumbsdown", "nosign", "arrow.down.circle", "checkmark.circle",
        "music.mic", "opticaldisc", "info.circle", "eye.slash", "arrow.up.doc", "pencil", "trash", "person.2", "slider.vertical.3",
        "speedometer", "moon", "waveform", "photo", "clock.arrow.circlepath", "mic", "arrow.clockwise", "play.rectangle",
    ]

    @Environment(\.colors) private var colors
    @Environment(Nav.self) private var nav

    var body: some View {
        ScrollView {
            VStack(spacing: 12) {
                head
                if K.nav.menuPlayer { volume }
                HStack(spacing: 3) {
                    let tiles = K.nav.menuTiles
                    ForEach(tiles.indices, id: \.self) { i in
                        tile(tiles[i], shape: Self.side(first: i == 0, last: i == tiles.count - 1))
                    }
                }
                .fixedSize(horizontal: false, vertical: true)
                let groups = K.nav.menuGroups
                ForEach(groups.indices, id: \.self) { group(groups[$0]) }
            }
            .padding(16)
            .padding(.top, 12)
        }
        .scrollIndicators(.hidden)
        .sheetHeights([.medium, .large])
    }

    private var head: some View {
        let subject = Song(K.nav.subject)
        return HStack(spacing: 12) {
            Artwork(song: subject, size: 64)
            VStack(alignment: .leading, spacing: 2) {
                Text(subject.title).font(.system(size: 17, weight: .bold)).foregroundStyle(colors.onSurface).lineLimit(2)
                artist(subject)
            }
            Spacer(minLength: 0)
            if !K.nav.menuPlayer { keys(song: subject.kind == .song) }
        }
    }

    @ViewBuilder private func artist(_ subject: Song) -> some View {
        let name = Text(subject.artist).font(.system(size: 14)).foregroundStyle(colors.onSurfaceVariant).lineLimit(1)
        if !subject.artist.isEmpty, subject.kind == .song || subject.kind == .album {
            Button {
                nav.sheet = nil
                K.nav.showArtists(subject.item)
            } label: { name.padding(.vertical, 6).contentShape(.rect) }
                .buttonStyle(.plain)
        } else {
            name
        }
    }

    @ViewBuilder private func keys(song: Bool) -> some View {
        let about = K.nav.about
        if song || about.canSave {
            let on = song ? about.liked : about.saved
            RoundButton(song ? tr("Like") : tr("Save to library"), icon: on ? "heart.fill" : "heart", size: 48, on: on) { nav.act(song ? .like : .save) }
        }
        Button { nav.act(.play) } label: {
            Image(systemName: "play.fill").font(.system(size: 20)).foregroundStyle(colors.onPrimary).frame(width: 48, height: 48)
        }
        .buttonStyle(.plain)
        .glass(colors.primary, in: Circle())
        .accessibilityLabel(tr("Play"))
    }

    private var volume: some View {
        HStack(spacing: 14) {
            Image(systemName: "speaker.wave.2.fill").foregroundStyle(colors.onSurface)
            Slider(value: Binding { K.player.volume } set: { K.player.volume = $0; K.player.setVolume($0) }, in: 0...1).accessibilityLabel(tr("Volume"))
            Text("\(Int((K.player.volume * 100).rounded()))%").font(.system(size: 14, weight: .semibold).monospacedDigit()).foregroundStyle(colors.onSurface).frame(width: 48, alignment: .trailing)
        }
        .padding(.horizontal, 18)
        .frame(height: 56)
        .background(colors.containerHigh.opacity(0.6), in: .rect(cornerRadius: Radius.large))
    }

    /// Gli angoli tondi stanno solo alle estremità della fila.
    private static func side(first: Bool, last: Bool) -> UnevenRoundedRectangle {
        let (a, b): (CGFloat, CGFloat) = (first ? Radius.large : 6, last ? Radius.large : 6)
        return UnevenRoundedRectangle(topLeadingRadius: a, bottomLeadingRadius: a, bottomTrailingRadius: b, topTrailingRadius: b)
    }

    private func icon(_ entry: K.MenuEntry) -> Image {
        Image(systemName: Self.icons.indices.contains(entry.icon) ? Self.icons[entry.icon] : "circle")
    }

    private func tile(_ entry: K.MenuEntry, shape: UnevenRoundedRectangle) -> some View {
        Button { nav.act(entry.act) } label: {
            VStack(spacing: 7) {
                icon(entry).font(.system(size: 22, weight: .medium)).frame(height: 26)
                Text(entry.text).font(.system(size: 13, weight: .semibold)).multilineTextAlignment(.center)
            }
            .foregroundStyle(colors.onSecondaryContainer)
            .padding(8)
            .frame(maxWidth: .infinity, minHeight: 88, maxHeight: .infinity)
            .background(colors.secondaryContainer.opacity(0.85), in: shape)
            .contentShape(shape)
        }
        .buttonStyle(.plain)
    }

    @ViewBuilder private func group(_ group: K.MenuGroup) -> some View {
        let rows = group.rows
        if group.pair {
            HStack(spacing: 3) {
                ForEach(rows.indices, id: \.self) { i in
                    line(rows[i]).background(colors.containerHigh.opacity(0.6), in: Self.side(first: i == 0, last: i == rows.count - 1))
                }
            }
            .fixedSize(horizontal: false, vertical: true)
        } else {
            VStack(spacing: 3) {
                ForEach(rows.indices, id: \.self) { line(rows[$0]).background(colors.containerHigh.opacity(0.6), in: .rect(cornerRadius: 6)) }
            }
            .clipShape(.rect(cornerRadius: Radius.large))
        }
    }

    private func line(_ entry: K.MenuEntry) -> some View {
        Button { nav.act(entry.act) } label: {
            HStack(spacing: 14) {
                icon(entry).font(.system(size: 18)).frame(width: 26)
                VStack(alignment: .leading, spacing: 2) {
                    Text(entry.text).font(.system(size: 16, weight: .medium))
                    if !entry.note.isEmpty { Text(entry.note).font(.system(size: 13)).foregroundStyle(colors.onSurfaceVariant) }
                }
                Spacer(minLength: 0)
            }
            .multilineTextAlignment(.leading)
            .foregroundStyle(entry.act == .delete ? Color.red : colors.onSurface)
            .padding(.horizontal, 16)
            .padding(.vertical, 10)
            .frame(maxWidth: .infinity, minHeight: 54, maxHeight: .infinity)
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
    }
}

// MARK: La coda

struct QueueSheet: View {
    @Environment(\.colors) private var colors
    /// Una copia: spostata una riga resta lì mentre il motore la sposta davvero.
    @State private var rows: [Placed] = []
    @State private var editing = EditMode.inactive

    var body: some View {
        SheetPage(title: tr("Queue"), detents: [.large]) {
            ScrollViewReader { scroll in
                List {
                    ForEach(rows) { one in
                        row(one).deleteDisabled(one.at == K.player.current)
                    }
                    .onMove(perform: move)
                    .onDelete { gone in
                        let places = gone.map { rows[$0].at }.sorted(by: >)
                        rows.remove(atOffsets: gone)
                        places.forEach { K.player.remove($0) }
                    }
                }
                .overlay { if K.player.songs.isEmpty { Nothing(title: tr("The queue is empty: pick a song and it fills up by itself")) } }
                .toolbar {
                    ToolbarItemGroup(placement: .topBarTrailing) {
                        if editing.isEditing {
                            Button(tr("Done"), systemImage: "checkmark") { withAnimation { editing = .inactive } }
                        } else {
                            Button(tr("Shuffle"), systemImage: "shuffle") { K.player.toggleShuffle() }
                                .tint(K.player.shuffle ? colors.primary : colors.onSurfaceVariant)
                                .accessibilityAddTraits(K.player.shuffle ? .isSelected : [])
                            Menu(tr("More"), systemImage: "ellipsis") {
                                Button(tr("Now playing"), systemImage: "scope") { withAnimation { show(scroll) } }.disabled(rows.isEmpty)
                                Button(tr("Edit"), systemImage: "pencil") { withAnimation { editing = .active } }.disabled(rows.isEmpty)
                                Button(tr("Clear queue"), systemImage: "trash", role: .destructive) { K.player.clear() }.disabled(K.player.upcoming == 0)
                            }
                        }
                    }
                }
                .environment(\.editMode, $editing)
                .onChange(of: K.player.songs, initial: true) { withAnimation(rows.isEmpty ? nil : .snappy) { rows = placed(K.player.songs.boxes) } }
                .task { show(scroll) }
            }
        }
    }

    private func show(_ scroll: ScrollViewProxy) {
        if let now = rows.first(where: { $0.at == K.player.current }) { scroll.scrollTo(now.id, anchor: .center) }
    }

    /// iOS dice prima di quale riga metterla, contando anche lei; il motore vuole il posto in cui finisce.
    private func move(_ from: IndexSet, _ to: Int) {
        guard let from = from.first else { return }
        let end = to > from ? to - 1 : to
        guard end != from else { return }
        rows.move(fromOffsets: [from], toOffset: to)
        K.player.move(from, end)
    }

    private func row(_ one: Placed) -> some View {
        let (song, now) = (one.song, one.at == K.player.current)
        return HStack(spacing: 12) {
            Button { K.player.play(one.at) } label: {
                HStack(spacing: 12) {
                    Artwork(song: song, size: 44)
                    VStack(alignment: .leading, spacing: 2) {
                        Text(song.title).font(.system(size: 15, weight: .semibold)).foregroundStyle(now ? colors.onPrimaryContainer : colors.onSurface)
                        Text(song.artist).font(.system(size: 13)).foregroundStyle(now ? colors.onPrimaryContainer.opacity(0.8) : colors.onSurfaceVariant)
                    }
                    .lineLimit(1)
                    Spacer(minLength: 0)
                    if now { Image(systemName: "waveform").foregroundStyle(colors.onPrimaryContainer).symbolEffect(.variableColor.iterative, isActive: K.player.playing) }
                }
                .contentShape(.rect)
            }
            .accessibilityAddTraits(now ? .isSelected : [])
            Button { K.nav.openMenuAt(song.item, 0, 0) } label: {
                Image(systemName: "ellipsis").foregroundStyle(now ? colors.onPrimaryContainer.opacity(0.8) : colors.onSurfaceVariant).frame(width: 32, height: 44).contentShape(.rect)
            }
            .accessibilityLabel(tr("More"))
        }
        .buttonStyle(.plain)
        .listRowBackground(now ? colors.primaryContainer.opacity(0.9) : colors.containerHigh.opacity(0.6))
    }
}

// MARK: Le playlist

/// Un nome da scrivere e il tasto che lo usa.
private struct NameField<More: View>: View {
    let hint, action: String
    var name = ""
    var optional = false
    let done: (String) -> Void
    @ViewBuilder var more: More
    @Environment(\.dismiss) private var dismiss
    @State private var text = ""
    @FocusState private var writing: Bool

    var body: some View {
        VStack(spacing: 18) {
            TextField(hint, text: $text)
                .font(.system(size: 20, weight: .semibold))
                .multilineTextAlignment(.center)
                .submitLabel(.done)
                .focused($writing)
                .onSubmit(finish)
                .padding(18)
                .glass(in: .rect(cornerRadius: Radius.medium))
            more
            WideButton(action, icon: "checkmark", main: true, fills: true, action: finish).disabled(!ready)
            Spacer(minLength: 0)
        }
        .padding(16)
        .onAppear { (text, writing) = (name, true) }
    }

    private var ready: Bool { optional || !text.trimmingCharacters(in: .whitespaces).isEmpty }

    private func finish() {
        guard ready else { return }
        done(text)
        dismiss()
    }
}

/// Con un account la si può creare anche là.
private struct OnlineToggle: View {
    @Environment(\.colors) private var colors

    var body: some View {
        if !K.accounts.google.isEmpty {
            Toggle(tr("Create it on YouTube Music too"), isOn: Binding { K.lists.online } set: { K.lists.online = $0 }).foregroundStyle(colors.onSurface)
        }
    }
}

struct NewPlaylistSheet: View {
    var body: some View {
        SheetPage(title: tr("New playlist"), detents: [.medium]) {
            NameField(hint: tr("Playlist name"), action: tr("Create")) { K.library.create($0) } more: { OnlineToggle() }
        }
    }
}

private struct RenameSheet: View {
    var body: some View {
        let subject = K.nav.subject
        let artist = subject.kind == .artist
        SheetPage(title: artist ? tr("Rename artist") : tr("Rename playlist"), detents: [.medium]) {
            // Un artista senza nome riprende il suo.
            NameField(hint: subject.song.title, action: tr("Save"), name: subject.song.title, optional: artist) { K.lists.rename($0) } more: { EmptyView() }
        }
    }
}

private struct AddToSheet: View {
    @Environment(\.colors) private var colors
    @Environment(\.dismiss) private var dismiss
    @State private var name = ""

    var body: some View {
        SheetPage(title: tr("Add to a playlist")) {
            List {
                Section {
                    HStack {
                        TextField(tr("Name of the new playlist"), text: $name).submitLabel(.done).onSubmit(create)
                        Button(tr("Create"), action: create).fontWeight(.semibold).disabled(name.isEmpty)
                    }
                    OnlineToggle()
                }
                .glassRow(colors)
                Section {
                    ForEach(K.lists.playlists, id: \.id) { list in
                        Button { K.lists.addTo(list.id); dismiss() } label: { row(list) }
                            .accessibilityAddTraits(list.has ? .isSelected : [])
                    }
                }
                .glassRow(colors)
            }
        }
    }

    private func row(_ list: K.Choice) -> some View {
        HStack(spacing: 14) {
            Image(systemName: list.has ? "checkmark.circle.fill" : "music.note.list").font(.system(size: 20)).foregroundStyle(list.has ? colors.primary : colors.onSurfaceVariant).frame(width: 28)
            VStack(alignment: .leading, spacing: 2) {
                Text(list.name).foregroundStyle(colors.onSurface)
                if !list.note.isEmpty { Text(list.note).font(.footnote).foregroundStyle(colors.onSurfaceVariant) }
            }
        }
    }

    private func create() {
        guard !name.isEmpty else { return }
        K.lists.create(name)
        dismiss()
    }
}

// MARK: Di un brano

private struct DetailsSheet: View {
    @Environment(\.colors) private var colors

    var body: some View {
        let song = Song(K.nav.subject)
        SheetPage(title: tr("Song details")) {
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
                    let facts = K.lists.facts
                    ForEach(facts.indices, id: \.self) { i in
                        LabeledContent(facts[i].name) { Text(facts[i].value).foregroundStyle(colors.onSurface).textSelection(.enabled) }
                    }
                }
                .glassRow(colors)
            }
        }
    }
}

/// Quando sono più d'uno si sceglie quale aprire.
private struct ArtistsSheet: View {
    @Environment(\.colors) private var colors

    var body: some View {
        SheetPage(title: tr("Artists")) {
            ScrollView {
                VStack(spacing: 20) {
                    let benches = K.singers.benches
                    let side: CGFloat = K.singers.widest > 2 ? 100 : 132
                    ForEach(benches.indices, id: \.self) { i in
                        HStack(alignment: .top, spacing: 16) {
                            ForEach(benches[i].people, id: \.id) { portrait($0, side) }
                        }
                    }
                }
                .padding(16)
                .frame(maxWidth: .infinity)
            }
        }
    }

    private func portrait(_ who: K.Song, _ side: CGFloat) -> some View {
        Button { K.singers.open(who.id) } label: {
            VStack(spacing: 8) {
                Artwork(song: Song(who, .artist), size: side)
                    .padding(5)
                    .overlay { ArtistShape(id: who.id).stroke(colors.primary, lineWidth: 3) }
                Text(who.title).font(.system(size: 14, weight: .semibold)).foregroundStyle(colors.onSurface).lineLimit(2).multilineTextAlignment(.center)
            }
            .frame(width: side + 10)
        }
        .buttonStyle(.plain)
    }
}

/// Quale brano di YouTube suona al posto di uno di Spotify.
private struct VersionSheet: View {
    @Environment(\.colors) private var colors
    @State private var link = ""

    var body: some View {
        SheetPage(title: tr("YouTube version"), detents: [.large]) {
            List {
                Section {
                    if K.versions.busy {
                        LoadingShape().frame(maxWidth: .infinity).padding(20)
                    } else if K.versions.rows.isEmpty, K.versions.problem.isEmpty {
                        Text(tr("No results")).foregroundStyle(colors.onSurfaceVariant)
                    } else {
                        let rows = K.versions.rows
                        ForEach(rows.indices, id: \.self) { row(rows[$0], $0) }
                    }
                } header: {
                    VStack(alignment: .leading, spacing: 6) {
                        Text(K.versions.wanted)
                        if !K.versions.problem.isEmpty { Text(K.versions.problem).foregroundStyle(colors.tertiary) }
                    }
                    .textCase(nil)
                }
                .glassRow(colors)
                Section {
                    HStack {
                        TextField(tr("Paste a YouTube link"), text: $link).keyboardType(.URL).textInputAutocapitalization(.never).autocorrectionDisabled().onSubmit(use)
                        Button(tr("Use"), action: use).fontWeight(.semibold).disabled(link.isEmpty || K.versions.busy)
                    }
                    if K.versions.manual {
                        Button(tr("Automatic choice"), systemImage: "arrow.clockwise") { K.versions.automatic() }.disabled(K.versions.busy)
                    }
                }
                .glassRow(colors)
            }
            .onChange(of: K.versions.link, initial: true) { link = K.versions.link }
        }
    }

    private func use() {
        if !link.isEmpty, !K.versions.busy { K.versions.paste(link) }
    }

    private func row(_ version: K.ImportRow, _ i: Int) -> some View {
        HStack(spacing: 12) {
            Button { K.versions.choose(i) } label: {
                HStack(spacing: 12) {
                    Artwork(song: Song(version.song), size: 48)
                        .overlay {
                            if version.picked { Image(systemName: "checkmark").fontWeight(.bold).foregroundStyle(colors.onPrimary).frame(width: 48, height: 48).background(colors.primary, in: .rect(cornerRadius: 14)) }
                        }
                    VStack(alignment: .leading, spacing: 2) {
                        Text(version.song.title).foregroundStyle(colors.onSurface).lineLimit(2)
                        Text(version.song.artist).font(.footnote).foregroundStyle(colors.onSurfaceVariant).lineLimit(1)
                    }
                    Spacer(minLength: 0)
                }
                .contentShape(.rect)
            }
            .accessibilityAddTraits(version.picked ? .isSelected : [])
            Button { K.versions.listen(i) } label: {
                Image(systemName: "play.fill").foregroundStyle(colors.primary).frame(width: 40, height: 44).contentShape(.rect)
            }
            .accessibilityLabel(tr("Listen"))
        }
        .buttonStyle(.plain)
    }
}

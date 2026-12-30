import SwiftUI

struct LibraryPage: View {
    @Environment(\.colors) private var colors
    @Environment(Nav.self) private var nav
    /// Quanto è larga la pagina.
    @State private var width: CGFloat = 393
    /// La casella che si sta spostando e di quanto.
    @State private var held: (at: Int, by: CGSize)?
    @State private var scroll = ScrollPosition(edge: .top)

    var body: some View {
        // Con scaricati, mi piace e brani si vedono i brani.
        let ofSongs = (4...6).contains(K.library.filter)
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 14) {
                filters
                sorting(ofSongs).padding(.horizontal, 16)
                if !K.imports.doing.isEmpty { importing }
                if ofSongs {
                    let songs = K.library.songs.boxes
                    if songs.isEmpty { nothing }
                    SongList(songs: songs) { K.library.play($0) }
                } else {
                    let items = K.library.items.boxes
                    if items.isEmpty { nothing }
                    if K.library.grid { grid(items) } else { list(items) }
                }
            }
            .padding(.vertical, 8)
            .padding(.bottom, 72)
        }
        .scrollPosition($scroll)
        .onChange(of: nav.tops) { if nav.tab == .library { withAnimation(.snappy) { scroll.scrollTo(edge: .top) } } }
        .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { width = $0 }
        .refreshable { await reloadPage() }
        .page(colors)
        .searchable(text: query, placement: .navigationBarDrawer(displayMode: .automatic), prompt: tr("Search your library"))
        .navigationTitle(tr("Your library"))
        // Il titolo grande sta nella riga dei tasti.
        .toolbarTitleDisplayMode(.inlineLarge)
        .toolbar {
            ToolbarItemGroup(placement: .topBarTrailing) {
                Button(tr("Import playlists"), systemImage: "square.and.arrow.down") { K.imports.open() }
                if !ofSongs {
                    Button(K.library.grid ? tr("List") : tr("Grid"), systemImage: K.library.grid ? "list.bullet" : "square.grid.2x2") {
                        withAnimation(.snappy) { K.library.grid.toggle() }
                        K.library.changed()
                    }
                }
            }
        }
        .overlay(alignment: .bottomTrailing) {
            if [-1, 0, 7].contains(K.library.filter) {
                WideButton(tr("New playlist"), icon: "plus", main: true) { nav.sheet = .newPlaylist }.padding(16)
            }
        }
        .onAppear { nav.arrived(.library) }
    }

    private var query: Binding<String> {
        Binding { K.library.query } set: {
            guard $0 != K.library.query else { return }
            K.library.query = $0
            K.library.changed()
        }
    }

    @ViewBuilder private var nothing: some View {
        if K.library.loading {
            LoadingShape().frame(maxWidth: .infinity).padding(.top, 80)
        } else if K.library.query.isEmpty {
            Nothing(title: tr("Nothing here yet"), note: tr("Whatever you save, download or like shows up here."))
        } else {
            Nothing(title: tr("No results"), note: tr("Try other words."))
        }
    }

    // MARK: Filtri e ordine

    private var filters: some View {
        var all = [
            Choice(-1, tr("All")), Choice(0, tr("Playlists")), Choice(1, tr("Artists")), Choice(2, tr("Albums")), Choice(3, tr("Podcasts")),
            Choice(4, tr("Downloaded")), Choice(5, tr("Liked")), Choice(6, tr("Songs")),
        ]
        if K.library.spotify { all.append(Choice(7, "Spotify")) }
        return VStack(spacing: 10) {
            Chips(options: all, chosen: Binding { K.library.filter } set: {
                // Toccato di nuovo si toglie.
                K.library.filter = K.library.filter == $0 ? -1 : $0
                K.library.changed()
            })
            if K.library.filter == 2 {
                Picker(tr("Albums"), selection: Binding { K.library.fromSongs } set: {
                    K.library.fromSongs = $0
                    K.library.changed()
                }) {
                    Text(tr("Saved")).tag(false)
                    Text(tr("From your songs")).tag(true)
                }
                .pickerStyle(.segmented)
                .padding(.horizontal, 16)
            }
        }
    }

    private func sorting(_ ofSongs: Bool) -> some View {
        let (sorts, sort) = (K.library.sorts, K.library.sort)
        return GlassEffectContainer(spacing: 4) {
            HStack(spacing: 4) {
                Menu {
                    Picker(tr("Sort"), selection: Binding { sort } set: { K.library.sortBy($0) }) {
                        ForEach(sorts.indices, id: \.self) { Text(sorts[$0]).tag($0) }
                    }
                } label: {
                    Label(sorts.indices.contains(sort) ? sorts[sort] : tr("Sort"), systemImage: "arrow.up.arrow.down")
                        .font(.system(size: 14, weight: .semibold))
                        .foregroundStyle(colors.onSurface)
                        .padding(.horizontal, 16)
                        .frame(height: 40)
                }
                .glass()
                if !K.library.manual {
                    RoundButton(K.library.ascending ? tr("Sort descending") : tr("Sort ascending"), icon: K.library.ascending ? "arrow.up" : "arrow.down", size: 40) { K.library.flip() }
                }
            }
        }
    }

    private var importing: some View {
        HStack(spacing: 12) {
            ProgressView(value: min(1, max(0, K.imports.progress))) {
                Text(K.imports.doing).font(.system(size: 13)).foregroundStyle(colors.onSurfaceVariant)
            }
            .tint(colors.primary)
            RoundButton(tr("Stop"), icon: "xmark", size: 36) { K.imports.cancel() }
        }
        .padding(.horizontal, 16)
    }

    // MARK: Caselle

    private func grid(_ items: [Song]) -> some View {
        let room = max(200, width - 32)
        let count = K.look.columns > 0 ? K.look.columns : max(3, Int(room / 120))
        let side = (room - 12 * CGFloat(count - 1)) / CGFloat(count)
        return LazyVGrid(columns: Array(repeating: GridItem(.fixed(side), spacing: 12, alignment: .top), count: count), spacing: 16) {
            ForEach(placed(items)) { one in
                Tile(song: one.song, size: side)
                    .overlay(alignment: .topTrailing) {
                        // Sotto alla copertina ci sono due righe di testo, alte una quarantina di punti.
                        if moves(one.at) { grip(one.at, step: CGSize(width: side + 12, height: side + 56), columns: count, last: items.count - 1).background(colors.surface.opacity(0.75), in: Circle()).padding(4) }
                    }
                    .modifier(Held(by: held?.at == one.at ? held?.by : nil))
            }
        }
        .padding(.horizontal, 16)
    }

    private func list(_ items: [Song]) -> some View {
        LazyVStack(spacing: 3) {
            ForEach(placed(items)) { one in
                HStack(spacing: 0) {
                    SongRow(song: one.song, first: one.at == 0, last: one.at == items.count - 1) { nav.tap(one.song) }
                    if moves(one.at) { grip(one.at, step: CGSize(width: width, height: 67), columns: 1, last: items.count - 1) }
                }
                .modifier(Held(by: held?.at == one.at ? CGSize(width: 0, height: held?.by.height ?? 0) : nil))
            }
        }
        .padding(.horizontal, 16)
    }

    /// Le raccolte che si fanno da sole stanno davanti e non si spostano.
    private func moves(_ at: Int) -> Bool { K.library.manual && K.library.query.isEmpty && at >= K.library.fixed }

    private func grip(_ at: Int, step: CGSize, columns: Int, last: Int) -> some View {
        Image(systemName: "line.3.horizontal")
            .font(.system(size: 16, weight: .semibold))
            .foregroundStyle(colors.onSurfaceVariant)
            .frame(width: 44, height: 44)
            .contentShape(.rect)
            // Si misura sullo schermo: la casella segue il dito, e con lei la maniglia.
            .highPriorityGesture(
                DragGesture(minimumDistance: 0, coordinateSpace: .global)
                    .onChanged { held = (at, $0.translation) }
                    .onEnded { move in
                        let across = columns > 1 ? Int((move.translation.width / step.width).rounded()) : 0
                        let down = Int((move.translation.height / step.height).rounded())
                        put(at, at + across + columns * down, last)
                    }
            )
            .sensoryFeedback(.selection, trigger: held?.at == at)
            .accessibilityLabel(tr("Manual order"))
            .accessibilityAction(named: tr("Move up")) { put(at, at - 1, last) }
            .accessibilityAction(named: tr("Move down")) { put(at, at + 1, last) }
    }

    private func put(_ from: Int, _ to: Int, _ last: Int) {
        let to = max(K.library.fixed, min(last, to))
        if to != from { K.library.move(from, to) }
        withAnimation(.snappy) { held = nil }
    }
}

/// La casella presa in mano sta sopra alle altre e segue il dito.
private struct Held: ViewModifier {
    let by: CGSize?

    func body(content: Content) -> some View {
        content
            .scaleEffect(by == nil ? 1 : 1.03)
            .shadow(color: .black.opacity(by == nil ? 0 : 0.35), radius: 12)
            .offset(by ?? .zero)
            .zIndex(by == nil ? 0 : 1)
    }
}

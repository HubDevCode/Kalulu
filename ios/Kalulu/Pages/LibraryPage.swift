import SwiftUI

struct LibraryPage: View {
    private enum Filter: Hashable { case all, playlists, artists, albums, podcasts, downloaded, liked, songs }

    @Environment(\.colors) private var colors
    @Environment(Library.self) private var library
    @Environment(Nav.self) private var nav
    @Environment(Prefs.self) private var prefs
    @State private var filter = Filter.all
    @State private var text = ""

    var body: some View {
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 14) {
                Chips(options: [
                    Choice(.all, tr("All")), Choice(.playlists, tr("Playlists")), Choice(.artists, tr("Artists")), Choice(.albums, tr("Albums")),
                    Choice(.podcasts, tr("Podcasts")), Choice(.downloaded, tr("Downloaded")), Choice(.liked, tr("Liked")), Choice(.songs, tr("Songs")),
                ], chosen: $filter)
                sorting.padding(.horizontal, 16)
                if filter == .songs || filter == .liked || filter == .downloaded {
                    let songs = shownSongs
                    if songs.isEmpty { Nothing(title: tr("There's nothing here")) }
                    SongList(songs: songs)
                } else {
                    let items = shownItems
                    if items.isEmpty { Nothing(title: tr("There's nothing here")) }
                    if prefs.flag("library-grid") { grid(items) } else { list(items) }
                }
            }
            .padding(.vertical, 8)
            .padding(.bottom, 72)
        }
        .page(colors)
        .searchable(text: $text, placement: .navigationBarDrawer(displayMode: .automatic), prompt: tr("Search your library"))
        .navigationTitle(tr("Your library"))
        .toolbar {
            ToolbarItemGroup(placement: .topBarTrailing) {
                Button(tr("Import playlists"), systemImage: "square.and.arrow.down") { nav.sheet = .importing }
                Button(prefs.flag("library-grid") ? tr("List") : tr("Grid"), systemImage: prefs.flag("library-grid") ? "list.bullet" : "square.grid.2x2") {
                    withAnimation(.snappy) { prefs.set("library-grid", prefs.flag("library-grid") ? 0 : 1) }
                }
            }
        }
        .overlay(alignment: .bottomTrailing) {
            WideButton(tr("New playlist"), icon: "plus", main: true) { nav.sheet = .newPlaylist }.padding(16)
        }
    }

    private var shownSongs: [Song] {
        DemoEngine.songs.filter {
            (filter != .liked || library.isLiked($0)) && (filter != .downloaded || library.isDownloaded($0)) && matches($0)
        }
    }

    private var shownItems: [Song] {
        let hidden = ["own:liked": "show-liked", "own:downloaded": "show-downloaded", "own:top100": "show-top", "own:cached": "show-cached", "own:uploaded": "show-uploaded"]
        let all = library.items.filter { item in
            let kind: Kind? = switch filter {
            case .playlists: .playlist
            case .artists: .artist
            case .albums: .album
            case .podcasts: .podcast
            default: nil
            }
            return (kind == nil || item.kind == kind) && matches(item) && hidden[item.id].map { prefs.flag($0) } ?? true
        }
        // Le raccolte di Kalulu stanno sempre davanti.
        let fixed = all.filter { $0.asset != nil }
        var rest = all.filter { $0.asset == nil }
        if prefs.pick("library-sort") == 1 { rest.sort { $0.title.localizedStandardCompare($1.title) == .orderedAscending } }
        return fixed + (prefs.flag("library-reverse") ? rest.reversed() : rest)
    }

    private func matches(_ song: Song) -> Bool {
        text.isEmpty || (song.title + " " + song.artist).localizedStandardContains(text)
    }

    private var sorting: some View {
        let names = [tr("Recently added"), tr("Name"), tr("Last updated"), tr("Number of songs"), tr("Time played"), tr("Manual order")]
        return GlassEffectContainer(spacing: 4) {
            HStack(spacing: 4) {
                Menu {
                    Picker(tr("Sort"), selection: prefs.choice("library-sort")) {
                        ForEach(names.indices, id: \.self) { Text(names[$0]).tag($0) }
                    }
                } label: {
                    Label(names[min(prefs.pick("library-sort"), names.count - 1)], systemImage: "arrow.up.arrow.down")
                        .font(.system(size: 14, weight: .semibold))
                        .foregroundStyle(colors.onSurface)
                        .padding(.horizontal, 16)
                        .frame(height: 40)
                }
                .glass()
                RoundButton(tr("Reverse order"), icon: prefs.flag("library-reverse") ? "arrow.up" : "arrow.down", size: 40) {
                    withAnimation(.snappy) { prefs.set("library-reverse", prefs.flag("library-reverse") ? 0 : 1) }
                }
            }
        }
    }

    private func grid(_ items: [Song]) -> some View {
        let count = prefs.pick("columns")
        let columns = count == 0 ? [GridItem(.adaptive(minimum: 150), spacing: 12)] : Array(repeating: GridItem(spacing: 12), count: count + 1)
        return LazyVGrid(columns: columns, spacing: 16) {
            ForEach(items) { item in
                GeometryReader { area in Tile(song: item, size: area.size.width) }.aspectRatio(0.8, contentMode: .fit)
            }
        }
        .padding(.horizontal, 16)
    }

    private func list(_ items: [Song]) -> some View {
        LazyVStack(spacing: 3) {
            ForEach(Array(items.enumerated()), id: \.element.id) { i, item in
                SongRow(song: item, first: i == 0, last: i == items.count - 1) { nav.open(item.kind == .podcast ? .show(item) : .collection(item)) }
            }
        }
        .padding(.horizontal, 16)
    }
}

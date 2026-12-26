import SwiftUI
import UniformTypeIdentifiers

struct RadioPage: View {
    @Environment(\.colors) private var colors
    @Environment(Player.self) private var player
    @Environment(Library.self) private var library

    var body: some View {
        ScrollView {
            VStack(spacing: 24) {
                Panel(padding: 20) {
                    HStack(spacing: 16) {
                        VStack(alignment: .leading, spacing: 6) {
                            Text(tr("Your radio")).font(.system(size: 26, weight: .heavy))
                            Text(tr("Starts from what you listen to and never ends")).font(.subheadline).opacity(0.8)
                            WideButton(tr("Start"), icon: "play.fill", main: true) { if let song = player.song ?? DemoEngine.songs.first { player.radio(from: song) } }.padding(.top, 8)
                        }
                        Spacer(minLength: 0)
                        Image("library_cover_radio").resizable().frame(width: 96, height: 96).clipShape(Cookie(sides: 8, depth: 0.085))
                    }
                    .foregroundStyle(colors.onSurface)
                }
                .padding(.horizontal, 16)
                Heading(tr("From a song"))
                Carousel(items: DemoEngine.songs)
                Heading(tr("From an artist"))
                Carousel(items: library.items.filter { $0.kind == .artist })
                Heading(tr("Genres and moods"))
                Carousel(items: library.genres)
            }
            .padding(.vertical, 12)
        }
        .page(colors)
        .navigationTitle(tr("Radio"))
    }
}

struct HistoryPage: View {
    @Environment(\.colors) private var colors
    @Environment(Player.self) private var player
    @State private var days: [Day]?
    @State private var text = ""
    @State private var sort = 0
    @State private var asking = false

    var body: some View {
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 18) {
                if let days {
                    if shown.isEmpty { Nothing(title: text.isEmpty ? tr("No plays yet") : tr("No plays match these words")) }
                    ForEach(shown) { day in
                        VStack(alignment: .leading, spacing: 6) {
                            if !day.id.isEmpty { Text(day.id).font(.system(size: 14, weight: .semibold)).foregroundStyle(colors.primary).padding(.horizontal, 20) }
                            VStack(spacing: 3) {
                                ForEach(Array(day.rows.enumerated()), id: \.element.id) { i, one in
                                    SongRow(song: one.song, first: i == 0, last: i == day.rows.count - 1, note: one.when, remove: { drop(one, days) }) { player.play(day.rows.map(\.song), at: i) }
                                }
                            }
                            .padding(.horizontal, 16)
                        }
                    }
                } else {
                    LoadingShape().frame(maxWidth: .infinity).padding(.top, 80)
                }
            }
            .padding(.vertical, 12)
        }
        .page(colors)
        .searchable(text: $text, prompt: tr("Search your history"))
        .navigationTitle(tr("History"))
        .toolbar {
            ToolbarItem(placement: .topBarTrailing) {
                Menu(tr("Sort"), systemImage: "arrow.up.arrow.down") {
                    Picker(tr("Sort"), selection: $sort.animation(.snappy)) {
                        Text(tr("Date played")).tag(0)
                        Text(tr("Title")).tag(1)
                        Text(tr("Artist")).tag(2)
                    }
                    Button(tr("Clear listening history"), systemImage: "trash", role: .destructive) { asking = true }
                }
            }
        }
        .confirmationDialog(tr("Clear listening history"), isPresented: $asking, titleVisibility: .visible) {
            Button(tr("Clear"), role: .destructive) { withAnimation(.snappy) { days = [] } }
        }
        .task { if days == nil { days = await player.engine.history() } }
    }

    private var shown: [Day] {
        let days = (self.days ?? []).compactMap { day -> Day? in
            let rows = day.rows.filter { text.isEmpty || ($0.song.title + " " + $0.song.artist).localizedStandardContains(text) }
            return rows.isEmpty ? nil : Day(id: day.id, rows: rows)
        }
        guard sort > 0, !days.isEmpty else { return days }
        let all = days.flatMap(\.rows).sorted { a, b in
            (sort == 1 ? a.song.title.localizedStandardCompare(b.song.title) : a.song.artist.localizedStandardCompare(b.song.artist)) == .orderedAscending
        }
        return [Day(id: "", rows: all)]
    }

    private func drop(_ one: Played, _ all: [Day]) {
        withAnimation(.snappy) { days = all.map { Day(id: $0.id, rows: $0.rows.filter { $0.id != one.id }) } }
    }
}

struct DownloadsPage: View {
    @Environment(\.colors) private var colors
    @Environment(Library.self) private var library
    @Environment(Player.self) private var player
    @State private var paused = false

    var body: some View {
        let songs = DemoEngine.songs.filter { library.isDownloaded($0) }
        ScrollView {
            VStack(spacing: 20) {
                Panel {
                    HStack(spacing: 14) {
                        Image("library_cover_downloaded").resizable().frame(width: 72, height: 72).clipShape(.rect(cornerRadius: Radius.small))
                        VStack(alignment: .leading, spacing: 3) {
                            Text(trf("%@ songs", songs.count)).font(.system(size: 20, weight: .bold)).foregroundStyle(colors.onSurface)
                            Text(trf("%@ on this phone", "214 MB")).font(.subheadline).foregroundStyle(colors.onSurfaceVariant)
                        }
                        Spacer()
                        RoundButton(tr("Play all"), icon: "play.fill", size: 50, on: true) { player.play(songs) }
                    }
                }
                .padding(.horizontal, 16)
                if !library.loading.isEmpty {
                    Heading(title: tr("In progress")) {
                        RoundButton(paused ? tr("Resume") : tr("Pause"), icon: paused ? "play.fill" : "pause.fill", size: 38) { withAnimation(.snappy) { paused.toggle() } }
                    }
                    VStack(spacing: 3) {
                        ForEach(library.loading) { one in
                            HStack(spacing: 12) {
                                Artwork(song: one.song, size: 48)
                                VStack(alignment: .leading, spacing: 5) {
                                    Text(one.song.title).font(.system(size: 15, weight: .semibold)).foregroundStyle(colors.onSurface)
                                    if let failed = one.failed { Text(failed).font(.system(size: 13)).foregroundStyle(.red) } else { ProgressView(value: one.progress).opacity(paused ? 0.4 : 1) }
                                }
                                RoundButton(tr("Cancel"), icon: "xmark", size: 34) { withAnimation(.snappy) { library.cancelLoading(one.song) } }
                            }
                            .padding(10)
                            .background(colors.container, in: .rect(cornerRadius: Radius.small))
                        }
                    }
                    .padding(.horizontal, 16)
                }
                if songs.isEmpty { Nothing(title: tr("Nothing downloaded yet")) } else { Heading(tr("Ready")); SongList(songs: songs) }
            }
            .padding(.vertical, 12)
        }
        .page(colors)
        .navigationTitle(tr("Downloaded"))
    }
}

/// La musica che è già sul telefono: i file aggiunti dall'app File.
struct LocalPage: View {
    @Environment(\.colors) private var colors
    @Environment(Nav.self) private var nav
    @State private var choosing = false

    var body: some View {
        ScrollView {
            VStack(spacing: 20) {
                Image("library_cover_local_phone").resizable().frame(width: 160, height: 160).clipShape(.rect(cornerRadius: Radius.sheet)).padding(.top, 32)
                Text(tr("Your files, without an account")).font(.system(size: 22, weight: .bold)).foregroundStyle(colors.onSurface)
                Text(tr("Add songs from the Files app: they stay on this phone.")).foregroundStyle(colors.onSurfaceVariant)
                WideButton(tr("Add songs"), icon: "plus", main: true) { choosing = true }
            }
            .multilineTextAlignment(.center)
            .padding(24)
            .frame(maxWidth: .infinity)
        }
        .page(colors)
        .navigationTitle(tr("On this phone"))
        .fileImporter(isPresented: $choosing, allowedContentTypes: [.audio], allowsMultipleSelection: true) { _ in nav.say(tr("Local files arrive with the engine")) }
    }
}

struct PodcastsPage: View {
    @Environment(\.colors) private var colors
    @Environment(Player.self) private var player
    @Environment(Nav.self) private var nav
    @State private var shows: Shows?

    var body: some View {
        ScrollView {
            VStack(spacing: 24) {
                if let shows {
                    Carousel(items: shows.lists)
                    if !shows.going.isEmpty {
                        Heading(tr("Keep listening"))
                        ForEach(shows.going) { EpisodeRow(episode: $0) }
                    }
                    Heading(tr("Your shows"))
                    ScrollView(.horizontal) {
                        HStack(spacing: 12) { ForEach(shows.shows) { show in ShowTile(show: show) } }.padding(.horizontal, 16)
                    }
                    .scrollIndicators(.hidden)
                    Heading(tr("New episodes"))
                    LazyVStack(spacing: 8) { ForEach(shows.episodes) { EpisodeRow(episode: $0) } }
                    Heading(tr("Channels"))
                    Carousel(items: shows.channels)
                } else {
                    LoadingShape().padding(.top, 80)
                }
            }
            .padding(.vertical, 12)
        }
        .page(colors)
        .navigationTitle(tr("Podcasts"))
        .task { if shows == nil { shows = await player.engine.podcasts() } }
    }

    private struct ShowTile: View {
        let show: Song
        @Environment(\.colors) private var colors
        @Environment(Nav.self) private var nav

        var body: some View {
            Button { nav.open(.show(show)) } label: {
                VStack(alignment: .leading, spacing: 6) {
                    Cover(song: show).frame(width: 148, height: 148).clipShape(.rect(cornerRadius: Radius.medium))
                    Text(show.title).font(.system(size: 14, weight: .semibold)).foregroundStyle(colors.onSurface)
                    Text(show.artist).font(.system(size: 12)).foregroundStyle(colors.onSurfaceVariant)
                }
                .lineLimit(1)
                .frame(width: 148, alignment: .leading)
            }
            .buttonStyle(.plain)
        }
    }
}

private struct EpisodeRow: View {
    let episode: Episode
    @Environment(\.colors) private var colors
    @Environment(Player.self) private var player

    var body: some View {
        Panel {
            VStack(alignment: .leading, spacing: 10) {
                HStack(spacing: 12) {
                    Cover(song: episode.song).frame(width: 56, height: 56).clipShape(.rect(cornerRadius: 12))
                    VStack(alignment: .leading, spacing: 3) {
                        Text(episode.song.title).font(.system(size: 15, weight: .semibold)).foregroundStyle(colors.onSurface).lineLimit(2)
                        Text(episode.stats).font(.system(size: 12)).foregroundStyle(colors.onSurfaceVariant)
                    }
                    Spacer(minLength: 0)
                    RoundButton(tr("Play"), icon: episode.played ? "checkmark" : "play.fill", size: 42, on: !episode.played) { player.play([episode.song]) }
                }
                Text(episode.about).font(.system(size: 13)).foregroundStyle(colors.onSurfaceVariant).lineLimit(2)
                if episode.part > 0, !episode.played { ProgressView(value: episode.part) }
            }
        }
        .opacity(episode.played ? 0.65 : 1)
        .contextMenu { SongMenu(song: episode.song) }
        .padding(.horizontal, 16)
    }
}

struct ShowPage: View {
    let show: Song
    @Environment(\.colors) private var colors
    @Environment(Player.self) private var player
    @Environment(Library.self) private var library
    @State private var episodes: [Episode] = []

    var body: some View {
        ScrollView {
            VStack(spacing: 16) {
                Cover(song: show).frame(width: 200, height: 200).clipShape(.rect(cornerRadius: Radius.sheet)).shadow(color: Color(hex: show.tint).opacity(0.4), radius: 30)
                Text(show.title).font(.system(size: 30, weight: .heavy)).foregroundStyle(colors.onSurface)
                Text(show.artist).foregroundStyle(colors.primary)
                GlassEffectContainer(spacing: 10) {
                    HStack(spacing: 10) {
                        WideButton(library.isLiked(show) ? tr("Following") : tr("Follow"), icon: library.isLiked(show) ? "checkmark" : "plus") { withAnimation(.snappy) { library.like(show) } }
                        WideButton(tr("Play"), icon: "play.fill", main: true) { player.play(episodes.map(\.song)) }
                    }
                }
                LazyVStack(spacing: 8) { ForEach(episodes) { EpisodeRow(episode: $0) } }.padding(.top, 8)
            }
            .padding(.vertical, 12)
        }
        .background(alignment: .top) { LinearGradient(colors: [colors.glow, colors.surface], startPoint: .top, endPoint: .bottom).frame(height: 420).ignoresSafeArea() }
        .page(colors)
        .toolbarTitleDisplayMode(.inline)
        .task { episodes = await player.engine.podcasts().episodes }
    }
}

import SwiftUI

/// I podcast salvati, quelli da riprendere, gli scaricati e quelli da scoprire.
struct PodcastsPage: View {
    @Environment(\.colors) private var colors
    @Environment(Nav.self) private var nav
    @State private var text = ""
    private var podcasts: K.Podcasts { K.podcasts }
    /// −1 tutto, 0 episodi, 1 canali, 2 scaricati.
    private var tab: Int { podcasts.tab }

    var body: some View {
        ScrollView {
            LazyVStack(spacing: 16) {
                if !text.isEmpty {
                    results
                } else {
                    Chips(options: [Choice(0, tr("Episodes")), Choice(1, tr("Channels")), Choice(2, tr("Downloaded"))], chosen: Binding { tab } set: { podcasts.tab = tab == $0 ? -1 : $0 })
                    if tab == -1 || tab == 0 { mine }
                    if tab == -1 { shelves }
                    if tab == -1 || tab == 1 { channels }
                    if tab == 2 || tab == -1 && !podcasts.kept.isEmpty { kept }
                }
            }
            .padding(.vertical, 12)
        }
        .page(colors)
        .refreshable { await reloadPage() }
        .searchable(text: $text, prompt: tr("Search podcasts and episodes"))
        .onChange(of: text) { K.catalog.searchPodcasts(text) }
        .navigationTitle(tr("Podcasts"))
        .onAppear { nav.arrived(.podcasts) }
    }

    @ViewBuilder
    private var results: some View {
        let found = K.catalog.podcasts.boxes
        if found.isEmpty, K.catalog.searchingPodcasts { LoadingShape().padding(.top, 60) }
        if found.isEmpty, podcasts.found.isEmpty, !K.catalog.searchingPodcasts { Nothing(title: tr("No results")) }
        if !found.isEmpty {
            Heading(tr("Podcasts"))
            Carousel(items: found)
        }
        if !podcasts.found.isEmpty {
            Heading(tr("Episodes"))
            EpisodeList(episodes: podcasts.found) { podcasts.playFound($0) }
        }
    }

    @ViewBuilder
    private var mine: some View {
        ShowList(items: podcasts.lists.boxes)
        if !podcasts.going.isEmpty {
            Heading(tr("Keep listening"))
            EpisodeList(episodes: podcasts.going) { podcasts.playGoing($0) }
        }
        if podcasts.shows.isEmpty {
            note(tr("Find a podcast and save it: it'll be here"))
        } else {
            Heading(tr("Podcasts"))
            ShowList(items: podcasts.shows.boxes)
        }
    }

    @ViewBuilder
    private var shelves: some View {
        if podcasts.shelves.isEmpty, podcasts.finding { LoadingShape().padding(20) }
        ForEach(podcasts.shelves.indices, id: \.self) { i in
            let shelf = podcasts.shelves[i]
            VStack(spacing: 12) {
                Heading(title: shelf.title) {
                    if shelf.opens { RoundButton(tr("Show all"), icon: "chevron.right", size: 36) { podcasts.openShelf(i) } }
                }
                if shelf.songs { EpisodeColumns(songs: shelf.items.boxes) } else { Carousel(items: shelf.items.boxes) }
            }
        }
    }

    @ViewBuilder
    private var channels: some View {
        if !podcasts.channels.isEmpty {
            Heading(tr("Channels"))
            ShowList(items: podcasts.channels.boxes)
        } else if tab == 1 {
            note(tr("Channels of the podcasts you save show up here"))
        }
    }

    @ViewBuilder
    private var kept: some View {
        Heading(title: tr("Downloaded episodes")) {
            RoundButton(tr("Shuffle"), icon: "shuffle", size: 38) { podcasts.shuffleKept() }.disabled(podcasts.kept.isEmpty)
        }
        if tab == 2 { search }
        HStack(spacing: 0) {
            Chips(options: [Choice(0, tr("Date")), Choice(1, tr("Name")), Choice(2, tr("Author"))], chosen: Binding { podcasts.keptSort } set: { sort($0) })
            RoundButton(podcasts.keptDown ? tr("Sort ascending") : tr("Sort descending"), icon: podcasts.keptDown ? "arrow.down" : "arrow.up", size: 38) { sort(podcasts.keptSort) }
                .padding(.trailing, 16)
        }
        if podcasts.kept.isEmpty {
            note(podcasts.keptQuery.isEmpty ? tr("No downloaded episodes") : tr("No results"))
        } else {
            EpisodeList(episodes: podcasts.kept) { podcasts.playKept($0) }
        }
    }

    private var search: some View {
        HStack(spacing: 8) {
            Image(systemName: "magnifyingglass").foregroundStyle(colors.onSurfaceVariant).accessibilityHidden(true)
            TextField(tr("Search episodes"), text: Binding { podcasts.keptQuery } set: { look($0) }).foregroundStyle(colors.onSurface).submitLabel(.search)
            if !podcasts.keptQuery.isEmpty {
                Button { look("") } label: { Image(systemName: "xmark.circle.fill").foregroundStyle(colors.onSurfaceVariant) }.accessibilityLabel(tr("Clear"))
            }
        }
        .padding(.horizontal, 14)
        .frame(height: 44)
        .glass()
        .padding(.horizontal, 16)
    }

    private func look(_ words: String) {
        guard words != podcasts.keptQuery else { return }
        podcasts.keptQuery = words
        podcasts.arrangeKept()
    }

    /// Scelto di nuovo lo stesso ordine, si capovolge.
    private func sort(_ by: Int) {
        if podcasts.keptSort == by { podcasts.keptDown.toggle() } else { podcasts.keptSort = by }
        podcasts.arrangeKept()
    }

    private func note(_ text: String) -> some View {
        Text(text).font(.system(size: 14)).foregroundStyle(colors.onSurfaceVariant).multilineTextAlignment(.center).padding(24).frame(maxWidth: .infinity)
    }
}

/// Raccolte, podcast e canali: copertina, nome e freccia.
private struct ShowList: View {
    let items: [Song]
    @Environment(\.colors) private var colors
    @Environment(Nav.self) private var nav

    var body: some View {
        LazyVStack(spacing: 6) {
            ForEach(placed(items)) { one in
                HStack(spacing: 14) {
                    Artwork(song: one.song, size: 60)
                    VStack(alignment: .leading, spacing: 2) {
                        Text(one.song.title).font(.system(size: 16, weight: .semibold)).foregroundStyle(colors.onSurface)
                        if !one.song.artist.isEmpty { Text(one.song.artist).font(.system(size: 13)).foregroundStyle(colors.onSurfaceVariant) }
                    }
                    .lineLimit(1)
                    Spacer(minLength: 0)
                    Image(systemName: "chevron.right").font(.system(size: 14, weight: .semibold)).foregroundStyle(colors.onSurfaceVariant)
                }
                .padding(12)
                .background(colors.container, in: .rect(cornerRadius: Radius.medium))
                .press(one.song) { nav.tap(one.song) }
            }
        }
        .padding(.horizontal, 16)
    }
}

/// Gli episodi da scoprire, quattro per colonna.
private struct EpisodeColumns: View {
    let songs: [Song]
    @Environment(Nav.self) private var nav

    var body: some View {
        ScrollView(.horizontal) {
            LazyHStack(alignment: .top, spacing: 12) {
                ForEach(Array(stride(from: 0, to: songs.count, by: 4)), id: \.self) { from in
                    let to = min(songs.count, from + 4)
                    VStack(spacing: 3) {
                        ForEach(from..<to, id: \.self) { i in
                            SongRow(song: songs[i], first: i == from, last: i == to - 1) { nav.tap(songs[i]) }
                        }
                    }
                    .containerRelativeFrame(.horizontal) { width, _ in min(346, max(240, width - 40)) }
                }
            }
            .scrollTargetLayout()
        }
        .contentMargins(.horizontal, 16, for: .scrollContent)
        .scrollTargetBehavior(.viewAligned)
        .scrollIndicators(.hidden)
    }
}

/// Una colonna di episodi. `play` riceve il posto di quello toccato.
private struct EpisodeList: View {
    let episodes: [K.Episode]
    let play: (Int) -> Void
    @State private var read: Reading?

    private struct Reading: Identifiable {
        let id: Int
        let episode: K.Episode
    }

    var body: some View {
        LazyVStack(spacing: 3) {
            ForEach(placed(episodes.map { Song($0.song) })) { one in
                EpisodeRow(episode: episodes[one.at], first: one.at == 0, last: one.at == episodes.count - 1) { play(one.at) } details: {
                    read = Reading(id: one.at, episode: episodes[one.at])
                }
            }
        }
        .padding(.horizontal, 16)
        .sheet(item: $read) { one in
            EpisodeDetails(episode: one.episode) {
                read = nil
                play(one.id)
            }
        }
    }
}

/// Un episodio: il titolo apre i dettagli, il resto lo fa partire.
private struct EpisodeRow: View {
    let episode: K.Episode
    let first: Bool
    let last: Bool
    let play: () -> Void
    let details: () -> Void
    @Environment(\.colors) private var colors
    @Environment(Player.self) private var player

    var body: some View {
        let song = Song(episode.song)
        let current = player.song?.id == song.id
        let part = current ? K.player.progress : episode.part
        let played = episode.played && !current
        let started = part > 0.01 && !played
        let shape = UnevenRoundedRectangle(topLeadingRadius: first ? 20 : 5, bottomLeadingRadius: last ? 20 : 5, bottomTrailingRadius: last ? 20 : 5, topTrailingRadius: first ? 20 : 5)
        HStack(alignment: .top, spacing: 12) {
            Cover(song: song, side: 64)
                .frame(width: 64, height: 64)
                .overlay {
                    if current {
                        Color.black.opacity(0.5)
                        Image(systemName: "waveform").font(.system(size: 18, weight: .bold)).foregroundStyle(.white)
                            .symbolEffect(.variableColor.iterative, isActive: player.playing)
                    }
                }
                .clipShape(.rect(cornerRadius: Radius.small))
            VStack(alignment: .leading, spacing: 4) {
                Text(episode.song.title).font(.system(size: 15, weight: .semibold)).foregroundStyle(current ? colors.primary : colors.onSurface).lineLimit(2)
                    .contentShape(.rect)
                    .onTapGesture(perform: details)
                if !episode.brief.isEmpty { Text(episode.brief).font(.system(size: 13)).foregroundStyle(colors.onSurfaceVariant).lineLimit(2) }
                if started { ProgressView(value: min(1, max(0, part))) }
                Text(stats(played)).font(.system(size: 12)).foregroundStyle(colors.onSurfaceVariant).lineLimit(1)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            Button { K.nav.openMenuAt(song.item, 0, 0) } label: {
                Image(systemName: "ellipsis").font(.system(size: 16, weight: .semibold)).foregroundStyle(colors.onSurfaceVariant).frame(width: 32, height: 64).contentShape(.rect)
            }
            .buttonStyle(.plain)
            .accessibilityLabel(tr("More"))
        }
        .padding(.vertical, 12)
        .padding(.leading, 12)
        .padding(.trailing, 6)
        // Iniziato o finito: lo sfondo si tinge.
        .background(colors.container.mix(with: colors.primary, by: played ? 0.24 : started ? 0.12 : 0), in: shape)
        .press(song, play)
        .accessibilityAction(named: tr("Details"), details)
    }

    private func stats(_ played: Bool) -> String {
        if !played { return episode.stats.isEmpty ? episode.song.length : episode.stats }
        return episode.stats.isEmpty ? tr("Played") : tr("Played") + " • " + episode.stats
    }
}

private struct EpisodeDetails: View {
    let episode: K.Episode
    let play: () -> Void
    @Environment(\.colors) private var colors

    var body: some View {
        SheetPage(title: tr("Details")) {
            ScrollView {
                VStack(alignment: .leading, spacing: 14) {
                    Color.clear.aspectRatio(16 / 9, contentMode: .fit)
                        .overlay { Cover(song: Song(episode.song), side: 400) }
                        .clipShape(.rect(cornerRadius: Radius.large))
                    Text(episode.song.title).font(.system(size: 20, weight: .bold)).foregroundStyle(colors.onSurface).accessibilityAddTraits(.isHeader)
                    VStack(alignment: .leading, spacing: 3) {
                        Text(episode.song.artist)
                        Text(episode.stats)
                    }
                    .font(.system(size: 14))
                    .foregroundStyle(colors.onSurfaceVariant)
                    WideButton(tr("Play"), icon: "play.fill", main: true, action: play)
                    Text(episode.about.isEmpty ? tr("No description available for this episode.") : episode.about)
                        .font(.system(size: 15))
                        .foregroundStyle(colors.onSurface)
                        .textSelection(.enabled)
                }
                .padding(20)
                .frame(maxWidth: .infinity, alignment: .leading)
            }
        }
    }
}

/// La pagina di un podcast. La mostra `CollectionPage`, che al motore l'ha già chiesta.
struct PodcastContent: View {
    let item: Song
    @Environment(\.colors) private var colors
    @State private var long = false
    @State private var near = false
    private var podcasts: K.Podcasts { K.podcasts }

    var body: some View {
        ScrollView {
            LazyVStack(spacing: 16) {
                head
                if podcasts.loading { LoadingShape().padding(40) }
                if !podcasts.error.isEmpty {
                    Nothing(title: podcasts.error)
                    WideButton(tr("Try again"), icon: "arrow.clockwise") { podcasts.retry() }
                } else if podcasts.episodes.isEmpty, !podcasts.loading, !podcasts.more {
                    Nothing(title: podcasts.query.isEmpty ? tr("Nothing here yet") : tr("No results"))
                }
                EpisodeList(episodes: podcasts.episodes) { podcasts.play($0) }
                if podcasts.more, !podcasts.loading {
                    Text(tr("Loading more episodes…")).font(.system(size: 14)).foregroundStyle(colors.onSurfaceVariant).padding(20)
                }
            }
            .padding(.vertical, 12)
        }
        .background(alignment: .top) { LinearGradient(colors: [colors.glow, colors.surface], startPoint: .top, endPoint: .bottom).frame(height: 420).ignoresSafeArea() }
        .page(colors)
        // Manca poco alla fine: si chiede la pagina dopo.
        .onScrollGeometryChange(for: Bool.self) { $0.contentOffset.y + $0.containerSize.height > $0.contentSize.height - 900 } action: { _, close in near = close }
        .onChange(of: podcasts.more && near ? podcasts.episodes.count + 1 : 0) { _, asked in if asked > 0 { podcasts.loadMore() } }
        .searchable(text: query, prompt: tr("Search episodes"))
        .toolbarTitleDisplayMode(.inline)
        .toolbar {
            ToolbarItemGroup(placement: .topBarTrailing) {
                Button(tr("Share podcast"), systemImage: "square.and.arrow.up") { K.nav.share(item.item) }
                Button(tr("More"), systemImage: "ellipsis") { K.nav.openMenuAt(item.item, 0, 0) }
            }
        }
    }

    private var query: Binding<String> {
        Binding { podcasts.query } set: {
            guard $0 != podcasts.query else { return }
            podcasts.query = $0
            podcasts.searchInside()
        }
    }

    private var head: some View {
        VStack(spacing: 14) {
            Cover(song: item, side: 200).frame(width: 200, height: 200).clipShape(.rect(cornerRadius: Radius.sheet)).shadow(color: Color(hex: item.tint).opacity(0.4), radius: 30)
            Text(item.title).font(.system(size: 30, weight: .heavy)).foregroundStyle(colors.onSurface).accessibilityAddTraits(.isHeader)
            Button { podcasts.showAuthor() } label: {
                Text(podcasts.author.isEmpty ? tr("Podcast") : podcasts.author).font(.system(size: 16, weight: .medium)).foregroundStyle(podcasts.hasAuthor ? colors.primary : colors.onSurfaceVariant)
            }
            .buttonStyle(.plain)
            .allowsHitTesting(podcasts.hasAuthor)
            GlassEffectContainer(spacing: 10) {
                HStack(spacing: 10) {
                    WideButton(tr("Latest"), icon: "play.fill", main: true) { podcasts.playLatest() }.disabled(podcasts.episodes.isEmpty)
                    WideButton(K.catalog.saved ? tr("Saved") : tr("Save"), icon: K.catalog.saved ? "checkmark" : "plus") { K.catalog.save() }
                    RoundButton(K.lists.openedKept ? tr("Remove downloads") : tr("Download"), icon: K.lists.openedKept ? "checkmark" : "arrow.down", size: 46, on: K.lists.openedKept) { K.lists.saveOpened() }
                }
            }
            if !podcasts.about.isEmpty {
                VStack(alignment: .leading, spacing: 6) {
                    Text(podcasts.about).font(.system(size: 14)).foregroundStyle(colors.onSurfaceVariant).lineLimit(long ? nil : 3)
                    Button(long ? tr("Show less") : tr("Show more")) { withAnimation(.snappy) { long.toggle() } }
                        .font(.system(size: 14, weight: .semibold))
                        .foregroundStyle(colors.primary)
                }
                .multilineTextAlignment(.leading)
                .frame(maxWidth: .infinity, alignment: .leading)
            }
        }
        .multilineTextAlignment(.center)
        .padding(.horizontal, 16)
    }
}

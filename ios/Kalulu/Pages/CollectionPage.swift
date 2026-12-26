import SwiftUI

/// Un album, un artista o una playlist: la copertina alta in cima, che scorrendo resta indietro e svanisce.
struct CollectionPage: View {
    let item: Song
    @Environment(\.colors) private var colors
    @Environment(Player.self) private var player
    @Environment(Library.self) private var library
    @Environment(Nav.self) private var nav
    @State private var content: Contents?
    @State private var text = ""
    @State private var sort = 0
    @State private var picks: Set<String>?
    @State private var all = false
    @State private var scrolled: CGFloat = 0
    @State private var party = 0

    var body: some View {
        ScrollView {
            VStack(spacing: 20) {
                hero
                actions
                if let content {
                    tools
                    let songs = shown(content.songs)
                    let few = item.kind == .artist && !all && text.isEmpty ? Array(songs.prefix(5)) : songs
                    if item.kind == .artist { Heading(tr("Most played songs")) }
                    list(few)
                    if few.count < songs.count {
                        WideButton(tr("Show more"), icon: "chevron.down") { withAnimation(.snappy) { all = true } }
                    }
                    ForEach(content.related) { ShelfView(shelf: $0) }
                } else {
                    LoadingShape().padding(40)
                }
            }
            .padding(.bottom, 24)
        }
        .ignoresSafeArea(edges: .top)
        .onScrollGeometryChange(for: CGFloat.self) { $0.contentOffset.y + $0.contentInsets.top } action: { _, y in scrolled = y }
        .page(colors)
        .overlay { Confetti(bursts: party) }
        .navigationTitle(scrolled > 330 ? item.title : "")
        .toolbarTitleDisplayMode(.inline)
        .toolbar {
            ToolbarItemGroup(placement: .topBarTrailing) {
                Button(tr("Share"), systemImage: "square.and.arrow.up") { nav.sheet = .share(item) }
                Menu(tr("More"), systemImage: "ellipsis") {
                    SongMenu(song: item)
                    Button(tr("Select songs"), systemImage: "checkmark.circle") { withAnimation(.snappy) { picks = [] } }
                }
            }
            if let picks {
                ToolbarItemGroup(placement: .bottomBar) {
                    Button(tr("Cancel"), systemImage: "xmark") { withAnimation(.snappy) { self.picks = nil } }
                    Spacer()
                    Text(trf("%@ selected", picks.count)).font(.system(size: 14, weight: .semibold)).fixedSize()
                    Spacer()
                    Button(tr("Play next"), systemImage: "text.line.first.and.arrowtriangle.forward") { finish { player.next($0) } }
                    Button(tr("Add to queue"), systemImage: "text.append") { finish { player.enqueue($0) } }
                    Button(tr("Download"), systemImage: "arrow.down.circle") { finish { for song in $0 { library.download(song) } } }
                }
            }
        }
        .toolbarVisibility(picks == nil ? .automatic : .hidden, for: .tabBar)
        .task { if content == nil { content = await player.engine.collection(item) } }
    }

    private func finish(_ use: ([Song]) -> Void) {
        use((content?.songs ?? []).filter { picks?.contains($0.id) == true })
        withAnimation(.snappy) { picks = nil }
    }

    private func shown(_ songs: [Song]) -> [Song] {
        let songs = text.isEmpty ? songs : songs.filter { ($0.title + " " + $0.artist).localizedStandardContains(text) }
        return switch sort {
        case 1: songs.sorted { $0.title.localizedStandardCompare($1.title) == .orderedAscending }
        case 2: songs.sorted { $0.artist.localizedStandardCompare($1.artist) == .orderedAscending }
        case 3: songs.sorted { $0.seconds < $1.seconds }
        default: songs
        }
    }

    private var hero: some View {
        Cover(song: item)
            .containerRelativeFrame(.horizontal)
            .frame(height: 440)
            .visualEffect { cover, area in
                let y = -area.frame(in: .scrollView).minY
                return cover
                    .scaleEffect(y < 0 ? 1 - y / 440 : 1 + min(0.04, y / 440 * 0.04), anchor: y < 0 ? .bottom : .center)
                    .offset(y: max(0, y) * 0.28)
                    .opacity(1 - min(1, max(0, y) / 440) * 0.72)
            }
            .overlay {
                LinearGradient(stops: [
                    .init(color: colors.surface.opacity(0.25), location: 0), .init(color: .clear, location: 0.3),
                    .init(color: colors.surface.opacity(0.7), location: 0.75), .init(color: colors.surface, location: 1),
                ], startPoint: .top, endPoint: .bottom)
            }
            .overlay(alignment: .bottom) {
                VStack(spacing: 6) {
                    Text(item.title).font(.system(size: 40, weight: .heavy)).foregroundStyle(colors.onSurface).minimumScaleFactor(0.6).lineLimit(2)
                        .accessibilityAddTraits(.isHeader)
                    Text(item.artist).font(.system(size: 16, weight: .medium)).foregroundStyle(colors.primary)
                    if let content { Text(content.note).font(.system(size: 13)).foregroundStyle(colors.onSurfaceVariant) }
                }
                .multilineTextAlignment(.center)
                .padding(.horizontal, 20)
            }
    }

    private var actions: some View {
        let saved = library.isLiked(item)
        let follows = item.kind == .artist
        return GlassEffectContainer(spacing: 10) {
            HStack(spacing: 10) {
                RoundButton(saved ? tr("Saved") : follows ? tr("Follow") : tr("Save"), icon: saved ? "checkmark" : follows ? "person.badge.plus" : "plus", size: 48, on: saved) {
                    if follows, !saved { party += 1 }
                    withAnimation(.snappy) { library.like(item) }
                }
                WideButton(tr("Play"), icon: "play.fill", main: true) { if let content { player.play(shown(content.songs)) } }
                WideButton(tr("Shuffle"), icon: "shuffle") { if let content { player.play(content.songs.shuffled()) } }
                RoundButton(tr("Download"), icon: library.isDownloaded(item) ? "checkmark.circle.fill" : "arrow.down", size: 48) { library.download(item) }
            }
        }
        .padding(.horizontal, 16)
        .sensoryFeedback(.success, trigger: party)
    }

    private var tools: some View {
        HStack(spacing: 8) {
            HStack(spacing: 8) {
                Image(systemName: "magnifyingglass").foregroundStyle(colors.onSurfaceVariant)
                TextField(tr("Search here"), text: $text).foregroundStyle(colors.onSurface).submitLabel(.search)
                if !text.isEmpty {
                    Button { text = "" } label: { Image(systemName: "xmark.circle.fill").foregroundStyle(colors.onSurfaceVariant) }.accessibilityLabel(tr("Clear"))
                }
            }
            .padding(.horizontal, 14)
            .frame(height: 44)
            .glass()
            Menu {
                Picker(tr("Sort"), selection: $sort.animation(.snappy)) {
                    Text(tr("Original order")).tag(0)
                    Text(tr("Title")).tag(1)
                    Text(tr("Artist")).tag(2)
                    Text(tr("Duration")).tag(3)
                }
            } label: {
                Image(systemName: "arrow.up.arrow.down").font(.system(size: 17, weight: .semibold)).foregroundStyle(colors.onSurface).frame(width: 44, height: 44)
            }
            .glass(sort > 0 ? colors.secondaryContainer : nil, in: Circle())
            .accessibilityLabel(tr("Sort"))
        }
        .padding(.horizontal, 16)
    }

    private func list(_ songs: [Song]) -> some View {
        LazyVStack(spacing: 3) {
            ForEach(Array(songs.enumerated()), id: \.element.id) { i, song in
                SongRow(song: song, first: i == 0, last: i == songs.count - 1, picked: picks.map { $0.contains(song.id) }) {
                    if picks == nil { return player.play(songs, at: i) }
                    if picks?.remove(song.id) == nil { picks?.insert(song.id) }
                }
            }
        }
        .padding(.horizontal, 16)
    }
}

/// I coriandoli quando si segue un artista.
private struct Confetti: View {
    let bursts: Int
    @Environment(\.colors) private var colors
    @State private var since: Date?

    var body: some View {
        TimelineView(.animation(minimumInterval: nil, paused: since == nil)) { clock in
            Canvas { context, size in
                guard let since else { return }
                let t = clock.date.timeIntervalSince(since)
                guard t < 2 else { return }
                let inks = [colors.primary, colors.tertiary, colors.primaryFixed, colors.secondaryContainer]
                for i in 0..<60 {
                    let chance = { (n: Double) -> Double in
                        let mixed: Double = sin(Double(i) * 12.9898 + n * 78.233) * 43758.5453
                        return abs(mixed).truncatingRemainder(dividingBy: 1)
                    }
                    let angle: Double = -Double.pi / 2 + (chance(1) - 0.5) * 2.4
                    let far: Double = (260 + chance(2) * 380) * t
                    let x: Double = Double(size.width) / 2 + cos(angle) * far
                    let y: Double = Double(size.height) / 2 + sin(angle) * far + 420 * t * t
                    var piece = context
                    piece.translateBy(x: x, y: y)
                    piece.rotate(by: .degrees(chance(3) * 360 + t * 400))
                    piece.opacity = 1 - t / 2
                    piece.fill(Path(roundedRect: CGRect(x: -4, y: -2.5, width: 8, height: 5), cornerRadius: 1.5), with: .color(inks[i % inks.count]))
                }
            }
        }
        .allowsHitTesting(false)
        .accessibilityHidden(true)
        .onChange(of: bursts) {
            let now = Date.now
            since = now
            Task {
                try? await Task.sleep(for: .seconds(2))
                if since == now { since = nil }
            }
        }
    }
}

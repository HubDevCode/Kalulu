import SwiftUI

struct HomePage: View {
    @Environment(\.colors) private var colors
    @Environment(Nav.self) private var nav
    @State private var scroll = ScrollPosition(edge: .top)

    var body: some View {
        let shelves = K.catalog.shelves
        ScrollView {
            LazyVStack(spacing: 28) {
                if !K.catalog.problem.isEmpty { Problem() }
                if K.recap.invited { RecapCard(removable: true) }
                if shelves.isEmpty, K.catalog.problem.isEmpty { LoadingShape().padding(.top, 160) }
                ForEach(shelves, id: \.key) { ShelfView(shelf: $0) }
                if !shelves.isEmpty, K.catalog.moreHome {
                    // Finché si vede chiede altre righe, e di nuovo se quelle arrivate non riempiono lo schermo.
                    LoadingShape().padding(12).task(id: shelves.count) { K.catalog.loadMoreHome() }
                }
            }
            .padding(.vertical, 12)
        }
        .scrollPosition($scroll)
        .refreshable { await reloadPage() }
        .safeAreaBar(edge: .top, spacing: 0) { Header() }
        .page(colors)
        .navigationTitle(tr("Home"))
        .toolbarVisibility(.hidden, for: .navigationBar)
        .onChange(of: nav.tops) { if nav.tab == .home { withAnimation(.snappy) { scroll.scrollTo(edge: .top) } } }
        .onAppear { nav.arrived(.home) }
    }
}

/// Il logo col saluto al centro dello schermo, il menu a sinistra e le icone scelte a destra. La barra di iOS sposterebbe
/// il logo per far posto alle icone.
private struct Header: View {
    @Environment(\.colors) private var colors
    @Environment(Nav.self) private var nav

    var body: some View {
        let spots = K.spots.icons
        // Al massimo sono tre: allora si stringono, e il vetro le unisce in una goccia sola.
        let many = spots.count > 2
        ZStack {
            VStack(spacing: 5) {
                Wordmark(height: 17)
                Text(K.nav.greeting).font(.system(size: 13, weight: .medium)).foregroundStyle(colors.onSurfaceVariant)
            }
            .accessibilityElement(children: .ignore)
            .accessibilityLabel("Kalulu, " + K.nav.greeting)
            .accessibilityAddTraits(.isHeader)
            HStack(spacing: 0) {
                RoundButton(tr("Menu"), spot: "menu", size: 42) { nav.drawer = true }
                Spacer(minLength: 0)
                GlassEffectContainer(spacing: many ? 12 : 4) {
                    HStack(spacing: many ? 0 : 8) {
                        ForEach(spots, id: \.id) { spot in
                            RoundButton(spot.text, spot: spot.id, size: many ? 38 : 42) { nav.visit(spot.id) }
                        }
                    }
                }
            }
        }
        .padding(.horizontal, 14)
        .padding(.vertical, 6)
    }
}

/// La scritta «Kalulu».
struct Wordmark: View {
    let height: CGFloat
    @Environment(\.colors) private var colors

    var body: some View {
        Image("logo").renderingMode(.template).resizable().scaledToFit().frame(height: height).foregroundStyle(colors.onSurface)
    }
}

/// Ricarica la pagina in cui è il motore e aspetta che abbia finito: per `refreshable`.
@MainActor
func reloadPage() async {
    guard !K.fresh.busy else { return }
    K.fresh.busy = true
    K.fresh.again()
    while K.fresh.busy, !Task.isCancelled { try? await Task.sleep(for: .milliseconds(100)) }
}

/// Che cosa non va, con un tasto per riprovare.
private struct Problem: View {
    @Environment(\.colors) private var colors

    var body: some View {
        Panel {
            HStack(spacing: 12) {
                Text(K.catalog.problem).font(.system(size: 15)).foregroundStyle(colors.onSurface).frame(maxWidth: .infinity, alignment: .leading)
                WideButton(tr("Try again"), icon: "arrow.clockwise") { K.catalog.retry() }
            }
        }
        .padding(.horizontal, 16)
    }
}

/// Una riga della Home, nello stile che dice il motore.
struct ShelfView: View {
    let shelf: K.HomeShelf
    @Environment(Nav.self) private var nav

    var body: some View {
        let items = shelf.items.boxes
        VStack(spacing: 12) {
            HStack(spacing: 0) {
                if shelf.pictured { Artwork(song: Song(shelf.thumb, .artist), size: 48).padding(.leading, 16).onTapGesture(perform: open) }
                Heading(label: shelf.label.isEmpty ? nil : shelf.label, title: shelf.title) {
                    switch shelf.action {
                    case 1: RoundButton(tr("Show all"), icon: "arrow.right", size: 38, action: act)
                    case 2: RoundButton(tr("Play all"), icon: "play.fill", size: 38, action: act)
                    case 3: RoundButton(tr("Shuffle"), icon: "shuffle", size: 38, action: act)
                    default: EmptyView()
                    }
                }
                .contentShape(.rect)
                .onTapGesture(perform: open)
            }
            switch shelf.style {
            case 0: Dial(items: items)
            case 1: Carousel(items: items)
            case 2: SongPages(songs: items, rows: max(1, shelf.rows))
            case 3: MoodGrid(items: items)
            default: SongList(songs: items) { nav.tap(items[$0]) }
            }
        }
    }

    private func act() { K.catalog.shelfAction(shelf.key) }
    /// Il titolo apre, ma non fa partire niente.
    private func open() { if shelf.action == 1 { act() } }
}

/// L'accesso rapido: pagine di tre per tre, e il dado che sceglie lui.
private struct Dial: View {
    let items: [Song]
    @Environment(\.colors) private var colors
    @Environment(Player.self) private var player
    @Environment(Nav.self) private var nav
    @State private var page: Int?
    @State private var rolls = 0
    @State private var rolling = false

    /// Il dado sta in fondo alla prima pagina.
    private var pages: [[Song]] {
        let first = Array(items.prefix(8))
        let rest = Array(items.dropFirst(8))
        return [first] + stride(from: 0, to: rest.count, by: 9).map { Array(rest[$0..<min(rest.count, $0 + 9)]) }
    }

    var body: some View {
        let pages = self.pages
        VStack(spacing: 10) {
            ScrollView(.horizontal) {
                LazyHStack(alignment: .top, spacing: 0) {
                    ForEach(pages.indices, id: \.self) { i in
                        LazyVGrid(columns: Array(repeating: GridItem(spacing: 6), count: 3), spacing: 6) {
                            ForEach(placed(pages[i])) { cell($0.song) }
                            if i == 0 { dice }
                        }
                        .padding(.horizontal, 16)
                        .containerRelativeFrame(.horizontal)
                    }
                }
                .scrollTargetLayout()
            }
            .scrollTargetBehavior(.paging)
            .scrollPosition(id: $page)
            .scrollIndicators(.hidden)
            if pages.count > 1 {
                HStack(spacing: 5) {
                    ForEach(pages.indices, id: \.self) { i in
                        let here = i == page ?? 0
                        Capsule().fill(here ? colors.primary : colors.outlineVariant).frame(width: here ? 16 : 6, height: 6)
                    }
                }
                .animation(.snappy, value: page)
                .accessibilityHidden(true)
            }
        }
    }

    private func cell(_ song: Song) -> some View {
        let artist = song.kind == .artist
        let shape = artist ? AnyShape(ArtistShape(id: song.id)) : AnyShape(RoundedRectangle(cornerRadius: 12))
        return Cover(song: song)
            .aspectRatio(1, contentMode: .fit)
            .overlay(alignment: .bottom) {
                if !artist {
                    title(song)
                        .lineLimit(2)
                        .multilineTextAlignment(.leading)
                        .padding(8)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .padding(.top, 24)
                        .background(LinearGradient(colors: [.clear, .black.opacity(0.7)], startPoint: .top, endPoint: .bottom))
                }
            }
            .clipShape(shape)
            // Il nome di un artista sta sopra al biscotto, che altrimenti lo taglierebbe.
            .overlay(alignment: .bottom) {
                if artist { title(song).lineLimit(1).padding(.horizontal, 10).padding(.vertical, 4).background(.black.opacity(0.65), in: Capsule()).padding(8) }
            }
            .overlay(alignment: .topLeading) {
                if song.kind == .song, player.song?.id == song.id {
                    Image(systemName: "waveform").font(.system(size: 15, weight: .bold)).foregroundStyle(.white).shadow(radius: 3).padding(8)
                        .symbolEffect(.variableColor.iterative, isActive: player.playing)
                }
            }
            .press(song) { nav.tap(song) }
    }

    private func title(_ song: Song) -> some View {
        Text(song.title).font(.system(size: 13, weight: .bold)).foregroundStyle(.white)
    }

    private var dice: some View {
        Button(action: roll) {
            RoundedRectangle(cornerRadius: 12)
                .fill(colors.secondaryContainer)
                .aspectRatio(1, contentMode: .fit)
                .overlay {
                    Image(systemName: "die.face.\(1 + (rolls * 5 + 4) % 6).fill").font(.system(size: 46)).foregroundStyle(colors.primary).rotationEffect(.degrees(Double(rolls) * 720))
                }
        }
        .buttonStyle(.plain)
        .sensoryFeedback(.impact, trigger: rolls)
        .accessibilityLabel(tr("Surprise me"))
    }

    /// Il dado rotola, poi parte un brano a sorpresa.
    private func roll() {
        guard !rolling else { return }
        rolling = true
        withAnimation(.easeInOut(duration: 0.9)) { rolls += 1 }
        Task {
            try? await Task.sleep(for: .milliseconds(850))
            K.catalog.surprise()
            rolling = false
        }
    }
}

/// Le caselle grandi che si stringono uscendo.
struct Carousel: View {
    let items: [Song]

    var body: some View {
        ScrollView(.horizontal) {
            LazyHStack(alignment: .top, spacing: 12) {
                ForEach(placed(items)) { one in
                    Tile(song: one.song)
                        .scrollTransition(axis: .horizontal) { tile, phase in
                            tile.scaleEffect(phase.isIdentity ? 1 : 0.88, anchor: phase.value < 0 ? .trailing : .leading).opacity(phase.isIdentity ? 1 : 0.7)
                        }
                }
            }
            .scrollTargetLayout()
        }
        .contentMargins(.horizontal, 16, for: .scrollContent)
        .scrollTargetBehavior(.viewAligned)
        .scrollIndicators(.hidden)
    }
}

/// Colonne di brani, che scorrono di lato.
private struct SongPages: View {
    let songs: [Song]
    let rows: Int
    @Environment(Nav.self) private var nav

    var body: some View {
        ScrollView(.horizontal) {
            LazyHStack(alignment: .top, spacing: 12) {
                ForEach(Array(stride(from: 0, to: songs.count, by: rows)), id: \.self) { from in
                    let to = min(songs.count, from + rows)
                    VStack(spacing: 3) {
                        ForEach(placed(Array(songs[from..<to]))) { one in
                            SongRow(song: one.song, first: one.at == 0, last: from + one.at == to - 1, swipes: false) { nav.tap(one.song) }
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

/// Umori e generi: fino a quattro righe di tasti col loro colore.
private struct MoodGrid: View {
    let items: [Song]
    @Environment(\.colors) private var colors
    @Environment(Nav.self) private var nav

    var body: some View {
        ScrollView(.horizontal) {
            LazyHGrid(rows: Array(repeating: GridItem(.fixed(52), spacing: 8), count: max(1, min(4, items.count))), spacing: 8) {
                ForEach(placed(items)) { mood in
                    Button { nav.tap(mood.song) } label: {
                        HStack(spacing: 12) {
                            Rectangle().fill(Color(hex: mood.song.tint)).frame(width: 6)
                            Text(mood.song.title).font(.system(size: 14, weight: .semibold)).foregroundStyle(colors.onSurface).lineLimit(1)
                            Spacer(minLength: 0)
                        }
                        .frame(width: 185, height: 52)
                        .background(colors.container)
                        .clipShape(.rect(cornerRadius: 12))
                    }
                    .buttonStyle(.plain)
                }
            }
        }
        .contentMargins(.horizontal, 16, for: .scrollContent)
        .scrollIndicators(.hidden)
    }
}

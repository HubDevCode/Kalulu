import SwiftUI

struct HomePage: View {
    @Environment(\.colors) private var colors
    @Environment(Library.self) private var library
    @Environment(Nav.self) private var nav
    @Environment(Prefs.self) private var prefs

    var body: some View {
        ScrollView {
            LazyVStack(spacing: 28) {
                if prefs.flag("recap") { RecapCard() }
                if library.shelves.isEmpty { LoadingShape().padding(.top, 160) }
                ForEach(library.shelves) { shelf in
                    ShelfView(shelf: shelf.id == "speed_dial" ? pinned(shelf) : shelf)
                }
            }
            .padding(.vertical, 12)
        }
        .refreshable { await library.load() }
        .page(colors)
        .toolbar {
            ToolbarItem(placement: .topBarLeading) {
                Button(tr("Menu"), systemImage: "line.3.horizontal") { nav.drawer = true }
            }
            ToolbarItem(placement: .principal) {
                VStack(spacing: 1) {
                    Image("logo").renderingMode(.template).resizable().scaledToFit().frame(height: 18).foregroundStyle(colors.onSurface)
                    Text(greeting).font(.system(size: 12)).foregroundStyle(colors.onSurfaceVariant)
                }
                .accessibilityElement(children: .ignore)
                .accessibilityLabel("Kalulu, " + greeting)
            }
            ToolbarItemGroup(placement: .topBarTrailing) {
                ForEach(prefs.topIcons.prefix(3)) { spot in
                    Button(spot.title, systemImage: spot.icon) { nav.go(spot) }
                }
            }
        }
        .toolbarTitleDisplayMode(.inline)
    }

    /// Ciò che si è fissato sta davanti.
    private func pinned(_ shelf: Shelf) -> Shelf {
        var shelf = shelf
        shelf.items = library.pinned + shelf.items.filter { !library.pinned.contains($0) }
        return shelf
    }

    private var greeting: String {
        switch Calendar.current.component(.hour, from: .now) {
        case 5..<12: tr("Good morning")
        case 12..<18: tr("Good afternoon")
        default: tr("Good evening")
        }
    }
}

/// L'invito al racconto dell'anno.
private struct RecapCard: View {
    @Environment(\.colors) private var colors
    @Environment(Nav.self) private var nav
    @Environment(Prefs.self) private var prefs

    var body: some View {
        ZStack(alignment: .leading) {
            Text(verbatim: "2026").font(.system(size: 110, weight: .black)).foregroundStyle(colors.onPrimaryContainer.opacity(0.1)).frame(maxWidth: .infinity, alignment: .trailing).offset(x: 20, y: 24)
            HStack(spacing: -26) {
                Cover(song: DemoEngine.songs[1]).frame(width: 84, height: 84).clipShape(Cookie(sides: 4, depth: 0.1)).offset(y: -22)
                Cover(song: DemoEngine.songs[0]).frame(width: 116, height: 116).clipShape(Cookie(sides: 12, depth: 0.035)).offset(y: 16)
            }
            .frame(maxWidth: .infinity, alignment: .trailing)
            .padding(.trailing, 10)
            VStack(alignment: .leading, spacing: 4) {
                Text("Kalulu Wrapped").font(.system(size: 13, weight: .medium)).opacity(0.8)
                Text(tr("Your 2026 in music")).font(.system(size: 21, weight: .heavy)).frame(maxWidth: 160, alignment: .leading)
                WideButton(tr("Watch"), icon: "play.fill", main: true) { nav.story = true }.padding(.top, 6)
            }
            .foregroundStyle(colors.onPrimaryContainer)
            .padding(18)
        }
        .frame(height: 156)
        .background(colors.primaryContainer)
        .clipShape(.rect(cornerRadius: Radius.large))
        .overlay(alignment: .topTrailing) {
            RoundButton(tr("Close"), icon: "xmark", size: 32) { withAnimation(.snappy) { prefs.set("recap", 0) } }.padding(10)
        }
        .padding(.horizontal, 16)
    }
}

struct ShelfView: View {
    let shelf: Shelf
    @Environment(\.colors) private var colors
    @Environment(Player.self) private var player
    @Environment(Nav.self) private var nav

    var body: some View {
        VStack(spacing: 12) {
            HStack(spacing: 0) {
                if let portrait = shelf.portrait { Artwork(song: portrait, size: 48).padding(.leading, 16) }
                Heading(label: shelf.label, title: shelf.title) {
                    if shelf.style == .songs {
                        RoundButton(tr("Play all"), icon: "play.fill", size: 38) { player.play(shelf.items) }
                    } else if let portrait = shelf.portrait {
                        RoundButton(tr("Show all"), icon: "arrow.right", size: 38) { nav.open(.collection(portrait)) }
                    }
                }
            }
            switch shelf.style {
            case .dial: Dial(items: shelf.items)
            case .carousel: Carousel(items: shelf.items)
            case .songs: SongPages(songs: shelf.items)
            case .moods: MoodGrid(items: shelf.items)
            case .list: SongList(songs: shelf.items)
            }
        }
    }
}

/// L'accesso rapido: pagine di tre per tre, e il dado che sceglie lui.
private struct Dial: View {
    let items: [Song]
    @Environment(\.colors) private var colors
    @Environment(Player.self) private var player
    @Environment(Nav.self) private var nav
    @State private var page: Int?
    @State private var rolls = 0

    /// Il dado sta in fondo alla prima pagina.
    private var pages: [[Song]] {
        let first = Array(items.prefix(8))
        let rest = Array(items.dropFirst(8).prefix(18))
        return [first] + stride(from: 0, to: rest.count, by: 9).map { Array(rest[$0..<min(rest.count, $0 + 9)]) }
    }

    var body: some View {
        let pages = self.pages
        VStack(spacing: 10) {
            ScrollView(.horizontal) {
                LazyHStack(alignment: .top, spacing: 0) {
                    ForEach(pages.indices, id: \.self) { i in
                        LazyVGrid(columns: Array(repeating: GridItem(spacing: 6), count: 3), spacing: 6) {
                            ForEach(pages[i]) { cell($0) }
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
            HStack(spacing: 5) {
                ForEach(pages.indices, id: \.self) { i in
                    Capsule().fill(i == page ?? 0 ? colors.primary : colors.outlineVariant).frame(width: i == page ?? 0 ? 16 : 6, height: 6)
                }
            }
            .animation(.snappy, value: page)
            .accessibilityHidden(true)
        }
    }

    private func cell(_ song: Song) -> some View {
        Button {
            if song.kind == .song { player.play([song]) } else { nav.open(.collection(song)) }
        } label: {
            Cover(song: song)
                .aspectRatio(1, contentMode: .fit)
                .overlay(alignment: .bottomLeading) {
                    Text(song.title)
                        .font(.system(size: 13, weight: .bold))
                        .foregroundStyle(.white)
                        .lineLimit(2)
                        .multilineTextAlignment(.leading)
                        .padding(8)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .padding(.top, 24)
                        .background(LinearGradient(colors: [.clear, .black.opacity(0.7)], startPoint: .top, endPoint: .bottom))
                }
                .clipShape(.rect(cornerRadius: 12))
        }
        .buttonStyle(.plain)
        .contextMenu { SongMenu(song: song) }
    }

    private var dice: some View {
        Button {
            withAnimation(.easeInOut(duration: 0.9)) { rolls += 1 }
            Task {
                try? await Task.sleep(for: .milliseconds(900))
                player.play(DemoEngine.songs.shuffled())
            }
        } label: {
            RoundedRectangle(cornerRadius: 12)
                .fill(colors.secondaryContainer)
                .aspectRatio(1, contentMode: .fit)
                .overlay {
                    Image(systemName: "die.face.5.fill").font(.system(size: 46)).foregroundStyle(colors.primary).rotationEffect(.degrees(Double(rolls) * 720))
                }
        }
        .buttonStyle(.plain)
        .sensoryFeedback(.impact, trigger: rolls)
        .accessibilityLabel(tr("Surprise me"))
    }
}

/// Le caselle grandi che si stringono uscendo.
struct Carousel: View {
    let items: [Song]

    var body: some View {
        ScrollView(.horizontal) {
            LazyHStack(alignment: .top, spacing: 12) {
                ForEach(items) { item in
                    Tile(song: item)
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

/// Quattro brani per colonna.
private struct SongPages: View {
    let songs: [Song]
    @Environment(Player.self) private var player

    var body: some View {
        ScrollView(.horizontal) {
            LazyHStack(alignment: .top, spacing: 12) {
                ForEach(Array(stride(from: 0, to: songs.count, by: 4)), id: \.self) { from in
                    let to = min(songs.count, from + 4)
                    VStack(spacing: 3) {
                        ForEach(from..<to, id: \.self) { i in
                            SongRow(song: songs[i], first: i == from, last: i == to - 1) { player.play(songs, at: i) }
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

private struct MoodGrid: View {
    let items: [Song]
    @Environment(\.colors) private var colors
    @Environment(Nav.self) private var nav

    var body: some View {
        ScrollView(.horizontal) {
            LazyHGrid(rows: Array(repeating: GridItem(.fixed(52), spacing: 8), count: 4), spacing: 8) {
                ForEach(items) { mood in
                    Button { nav.open(.collection(mood)) } label: {
                        HStack(spacing: 12) {
                            Rectangle().fill(Color(hex: mood.tint)).frame(width: 6)
                            Text(mood.title).font(.system(size: 14, weight: .semibold)).foregroundStyle(colors.onSurface)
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

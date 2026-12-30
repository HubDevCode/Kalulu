import SwiftUI

/// Ciò che si è ascoltato, giorno per giorno.
struct HistoryPage: View {
    @Environment(\.colors) private var colors
    @Environment(Nav.self) private var nav
    /// La testata è passata dietro alla barra.
    @State private var covered = false
    private var past: K.Past { K.past }
    private let tall: CGFloat = 290

    var body: some View {
        ScrollView {
            hero
            tools
            LazyVStack(alignment: .leading, spacing: 3) {
                if past.days.isEmpty {
                    if past.loading {
                        LoadingShape().frame(maxWidth: .infinity).padding(.top, 80)
                    } else {
                        Nothing(title: past.query.isEmpty ? tr("No plays yet") : tr("No plays match these words"))
                    }
                }
                ForEach(past.days, id: \.title) { day in
                    Section {
                        ForEach(day.rows, id: \.key) { one in
                            HeardRow(one: one, first: one.key == day.rows.first?.key, last: one.key == day.rows.last?.key)
                        }
                    } header: {
                        if !day.title.isEmpty {
                            Text(day.title).font(.system(size: 14, weight: .semibold)).foregroundStyle(colors.primary)
                                .padding(.leading, 4).padding(.top, 14).padding(.bottom, 3)
                                .accessibilityAddTraits(.isHeader)
                        }
                    }
                }
                if past.hasMore, past.query.isEmpty, !past.days.isEmpty {
                    Group {
                        if past.loading { LoadingShape() } else { WideButton(tr("Show others"), icon: "chevron.down") { past.more() } }
                    }
                    .frame(maxWidth: .infinity)
                    .padding(.top, 16)
                }
            }
            .padding(.horizontal, 16)
            .padding(.bottom, 24)
        }
        .refreshable { await reloadPage() }
        .ignoresSafeArea(edges: .top)
        .scrollDismissesKeyboard(.immediately)
        .onScrollGeometryChange(for: Bool.self) { [tall] in $0.contentOffset.y + $0.contentInsets.top > tall - 110 } action: { _, past in covered = past }
        .page(colors)
        .navigationTitle(covered ? tr("History") : "")
        .toolbarTitleDisplayMode(.inline)
        .toolbar {
            if past.picking {
                ToolbarItemGroup(placement: .bottomBar) {
                    Button(tr("Done"), systemImage: "xmark") { pick(false) }
                    Spacer()
                    Text(past.picked == 1 ? tr("1 selected") : "\(past.picked) " + tr("selected")).font(.system(size: 14, weight: .semibold)).fixedSize()
                    Spacer()
                    Button(tr("All"), systemImage: "checklist.checked") { past.pickAll() }
                    Button(tr("Remove from history"), systemImage: "trash", role: .destructive) { past.removePicked() }.disabled(past.picked == 0)
                }
            }
        }
        .onAppear {
            nav.arrived(.history)
            past.load()
        }
        .onDisappear { if past.picking { pick(false) } }
    }

    // MARK: Testata

    /// Le copertine degli ultimi ascolti, inclinate, che si perdono nella pagina.
    private var hero: some View {
        colors.glow
            .containerRelativeFrame(.horizontal)
            .frame(height: tall)
            .overlay { Collage(songs: past.covers.boxes) }
            .clipped()
            .visualEffect { [tall] cover, area in
                let y = -area.frame(in: .scrollView).minY
                return cover
                    .scaleEffect(y < 0 ? 1 - y / tall : 1, anchor: .bottom)
                    .offset(y: max(0, y) * 0.5)
            }
            .overlay {
                LinearGradient(stops: [
                    .init(color: colors.surface.opacity(0.45), location: 0), .init(color: colors.surface.opacity(0.55), location: 0.45),
                    .init(color: colors.surface.opacity(0.92), location: 0.84), .init(color: colors.surface, location: 1),
                ], startPoint: .top, endPoint: .bottom)
            }
            .overlay(alignment: .bottomLeading) {
                VStack(alignment: .leading, spacing: 4) {
                    Text(tr("History")).font(.system(size: 38, weight: .heavy)).foregroundStyle(colors.onSurface).accessibilityAddTraits(.isHeader)
                    Text(total).font(.system(size: 14)).foregroundStyle(colors.onSurface.opacity(0.8))
                }
                .padding(.horizontal, 20)
                .padding(.bottom, 20)
            }
    }

    private var tools: some View {
        HStack(spacing: 8) {
            FindField(hint: tr("Search your history"), text: query)
            sorts
            RoundButton(tr("Select several plays"), icon: "checkmark.circle", on: past.picking) { pick(!past.picking) }
        }
        .padding(.horizontal, 16)
    }

    private var query: Binding<String> {
        Binding { past.query } set: {
            guard $0 != past.query else { return }
            past.query = $0
            past.arrange()
        }
    }

    private var total: String {
        switch past.total {
        case 0: past.loading ? "" : tr("The songs you play last end up here")
        case 1: tr("1 play")
        default: "\(past.total)" + (past.hasMore ? tr("+ plays") : " " + tr("plays"))
        }
    }

    /// Scelto di nuovo lo stesso ordine, si capovolge.
    private var sorts: some View {
        Menu {
            let names = [tr("Date played"), tr("Title"), tr("Artist"), tr("Time played")]
            ForEach(names.indices, id: \.self) { i in
                Button {
                    past.reverse = past.sort == i ? !past.reverse : false
                    past.sort = i
                    past.arrange()
                } label: {
                    if past.sort == i { Label(names[i], systemImage: past.reverse ? "arrow.up" : "arrow.down") } else { Text(names[i]) }
                }
            }
        } label: {
            Image(systemName: "arrow.up.arrow.down").font(.system(size: 17, weight: .semibold)).foregroundStyle(colors.onSurface).frame(width: 44, height: 44)
        }
        .glass(past.sort > 0 ? colors.secondaryContainer : nil, in: Circle())
        .accessibilityLabel(tr("Sort"))
    }

    private func pick(_ on: Bool) {
        past.pickNone()
        withAnimation(.snappy) { past.picking = on }
    }
}

/// Tre file di copertine storte, che si ripetono finché serve.
private struct Collage: View {
    let songs: [Song]
    private let side: CGFloat = 118

    var body: some View {
        if !songs.isEmpty {
            VStack(spacing: 10) {
                ForEach(0..<3, id: \.self) { row in
                    HStack(spacing: 10) {
                        ForEach(0..<5, id: \.self) { column in
                            Cover(song: songs[(row * 5 + column) % songs.count], side: side)
                                .frame(width: side, height: side)
                                .clipShape(.rect(cornerRadius: Radius.small))
                        }
                    }
                    .offset(x: row % 2 == 0 ? -24 : 24)
                }
            }
            .fixedSize()
            .rotationEffect(.degrees(-7))
            .scaleEffect(1.16)
            .accessibilityHidden(true)
        }
    }
}

/// Un ascolto. Se è scelto lo sa il motore.
private struct HeardRow: View {
    let one: K.Played
    let first: Bool
    let last: Bool
    @State private var picked = false

    private struct Turn: Equatable { let picking: Bool; let made: Int }

    var body: some View {
        let picking = K.past.picking
        SongRow(song: Song(one.song), first: first, last: last, note: one.when, picked: picking ? picked : nil) {
            if picking { K.past.pick(one.key) } else { K.past.play(one.key) }
        }
        .accessibilityAddTraits(picking && picked ? .isSelected : [])
        .task(id: Turn(picking: picking, made: K.past.picksMade)) {
            picked = picking ? await K.past.isPicked(one.key, K.past.picksMade) : false
        }
    }
}

struct DownloadsPage: View {
    @Environment(\.colors) private var colors
    @Environment(Nav.self) private var nav
    private var lists: K.Lists { K.lists }

    var body: some View {
        ScrollView {
            LazyVStack(spacing: 20) {
                Panel {
                    HStack(spacing: 14) {
                        Image("library_cover_downloaded").resizable().frame(width: 72, height: 72).clipShape(.rect(cornerRadius: Radius.small)).accessibilityHidden(true)
                        VStack(alignment: .leading, spacing: 3) {
                            Text("\(lists.ready.count) " + (lists.ready.count == 1 ? tr("song") : tr("songs"))).font(.system(size: 20, weight: .bold)).foregroundStyle(colors.onSurface)
                            Text(lists.space).font(.subheadline).foregroundStyle(colors.onSurfaceVariant)
                        }
                        Spacer()
                        if !lists.ready.isEmpty { RoundButton(tr("Play all"), icon: "play.fill", size: 50, on: true) { lists.play(0) } }
                    }
                }
                .padding(.horizontal, 16)
                if !lists.loading.isEmpty { loading }
                if !lists.ready.isEmpty {
                    SongList(songs: lists.ready.boxes) { lists.play($0) }
                } else if lists.loading.isEmpty {
                    Nothing(title: tr("Nothing downloaded yet"), note: tr("Download a song from its menu to play it offline"))
                }
            }
            .padding(.vertical, 12)
        }
        .page(colors)
        .navigationTitle(tr("Downloaded"))
        .onAppear { nav.arrived(.downloads) }
    }

    private var loading: some View {
        VStack(spacing: 12) {
            Heading(title: tr("In progress")) {
                RoundButton(lists.paused ? tr("Resume") : tr("Pause"), icon: lists.paused ? "play.fill" : "pause.fill", size: 38) { lists.pause() }
            }
            LazyVStack(spacing: 3) { ForEach(lists.loading, id: \.song.id) { row($0) } }.padding(.horizontal, 16)
            if lists.loading.contains(where: { !$0.failed.isEmpty }) {
                WideButton(tr("Retry the failed ones"), icon: "arrow.clockwise") { lists.retry() }
            }
        }
        .animation(.snappy, value: lists.loading.count)
    }

    private func row(_ one: K.Loading) -> some View {
        HStack(spacing: 12) {
            Artwork(song: Song(one.song), size: 48)
            VStack(alignment: .leading, spacing: 5) {
                Text(one.song.title).font(.system(size: 15, weight: .semibold)).foregroundStyle(colors.onSurface).lineLimit(1)
                if one.failed.isEmpty {
                    ProgressView(value: min(1, max(0, one.progress))).opacity(lists.paused ? 0.4 : 1).animation(.easeOut(duration: 0.3), value: one.progress)
                } else {
                    Text(one.failed).font(.system(size: 13)).foregroundStyle(colors.onSurfaceVariant)
                }
            }
            RoundButton(tr("Cancel"), icon: "xmark", size: 34) { lists.cancel(one.song.id) }
        }
        .padding(10)
        .background(colors.container, in: .rect(cornerRadius: Radius.small))
    }
}

import SwiftUI

/// Un album, un artista, una playlist o un genere: la copertina alta in cima, che scorrendo resta indietro e svanisce.
struct CollectionPage: View {
    let item: Song
    @Environment(\.colors) private var colors
    @Environment(Nav.self) private var nav

    /// È quella che si guarda, in cima alla pila della scheda aperta.
    private var front: Bool { nav.paths[nav.tab]?.last == .collection(item) }

    private struct Place: Equatable { let front, here: Bool }

    var body: some View {
        // Il motore tiene aperta una raccolta sola: ciò che dice vale se è questa.
        let here = K.nav.item.song.id == item.id
        Group {
            if here, K.podcasts.inside { PodcastContent(item: Song(K.nav.item)) } else { Opened(item: here ? Song(K.nav.item) : item, here: here) }
        }
        .page(colors)
        // Aprendone un'altra, iOS può far ricomparire per un attimo quelle sotto: il motore segue solo quella in cima.
        .onChange(of: front, initial: true) { if front { nav.arrived(at: item) } }
        // Se il motore è rimasto altrove glielo si richiede, senza lasciare la pagina ad aspettare per sempre.
        .task(id: Place(front: front, here: here)) {
            guard front, !here else { return }
            try? await Task.sleep(for: .seconds(1))
            if !Task.isCancelled { nav.arrived(at: item) }
        }
    }
}

private struct Opened: View {
    let item: Song
    let here: Bool
    @Environment(\.colors) private var colors
    /// L'immagine è passata dietro alla barra.
    @State private var covered = false

    private var artist: Bool { item.kind == .artist }
    private var songs: [Song] { here ? K.catalog.songs.boxes : [] }
    private var picking: Bool { here && K.catalog.picking }
    /// Senza un'immagine non serve tutto quel posto.
    private var tall: CGFloat { item.art.isEmpty && !(here && K.catalog.portrait.shown) ? 280 : 440 }

    var body: some View {
        let songs = self.songs
        ScrollView {
            VStack(spacing: 20) {
                hero
                actions(playable: !songs.isEmpty)
                if !here || K.catalog.loading { LoadingShape().padding(40) }
                if here { inside(songs) }
            }
            .padding(.bottom, 24)
        }
        .refreshable { await reloadPage() }
        .ignoresSafeArea(edges: .top)
        .scrollDismissesKeyboard(.immediately)
        .onScrollGeometryChange(for: Bool.self) { [tall] in $0.contentOffset.y + $0.contentInsets.top > tall - 110 } action: { _, past in covered = past }
        .overlay { Confetti(on: here) }
        .navigationTitle(covered ? item.title : "")
        .toolbarTitleDisplayMode(.inline)
        .toolbar {
            ToolbarItem(placement: .topBarTrailing) {
                Button(tr("More"), systemImage: "ellipsis") { K.nav.openMenuAt(item.item, 0, 0) }
            }
            if picking { ToolbarItemGroup(placement: .bottomBar) { chosen } }
        }
    }

    // MARK: Testata

    private var hero: some View {
        let tall = self.tall
        return HeroPicture(song: item, here: here)
            .containerRelativeFrame(.horizontal)
            .frame(height: tall)
            .clipped()
            .visualEffect { cover, area in
                let y = -area.frame(in: .scrollView).minY
                return cover
                    .scaleEffect(y < 0 ? 1 - y / tall : 1 + min(0.04, y / tall * 0.04), anchor: y < 0 ? .bottom : .center)
                    .offset(y: max(0, y) * 0.28)
                    .opacity(1 - min(1, max(0, y) / tall) * 0.72)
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
                    subtitle
                }
                .multilineTextAlignment(.center)
                .padding(.horizontal, 20)
            }
    }

    /// Di un album si può andare a chi l'ha fatto.
    @ViewBuilder private var subtitle: some View {
        let words = Text(item.artist).font(.system(size: 15, weight: .medium))
        if item.kind == .album {
            Button { K.nav.showArtists(item.item) } label: { words.foregroundStyle(colors.primary) }.buttonStyle(.plain)
        } else {
            words.foregroundStyle(colors.onSurfaceVariant)
        }
    }

    private func actions(playable: Bool) -> some View {
        let saved = K.catalog.saved
        let save = artist ? (saved ? tr("Following") : tr("Follow")) : saved ? tr("Saved") : tr("Save")
        let icon = saved ? "checkmark" : artist ? "person.badge.plus" : "plus"
        return GlassEffectContainer(spacing: 8) {
            HStack(spacing: 8) {
                if here, K.catalog.canSave {
                    // Un genere non ha brani da far partire: resta solo questo, con la sua scritta.
                    if playable {
                        RoundButton(save, icon: icon, size: 48, on: saved) { K.catalog.save() }
                    } else {
                        WideButton(save, icon: icon, main: !saved) { K.catalog.save() }
                    }
                }
                if playable {
                    WideButton(tr("Play"), icon: "play.fill", main: true) { K.catalog.play(0) }
                    RoundButton(tr("Shuffle"), icon: "shuffle", size: 48) { act(.shuffle) }
                    RoundButton(tr("Radio"), icon: "dot.radiowaves.left.and.right", size: 48) { act(.radio) }
                    download
                }
            }
        }
        .padding(.horizontal, 16)
    }

    private func act(_ action: K.Action) {
        K.nav.subject = item.item
        K.nav.act(action)
    }

    private var download: some View {
        let (kept, part) = (K.lists.openedKept, K.lists.openedProgress)
        let going = kept && part > 0 && part < 1
        return RoundButton(kept ? tr("Remove downloads") : tr("Download"), icon: kept && !going ? "checkmark" : "arrow.down", size: 48, on: kept && !going) { K.lists.saveOpened() }
            .overlay {
                if going { Circle().trim(from: 0, to: part).stroke(colors.primary, style: StrokeStyle(lineWidth: 3, lineCap: .round)).rotationEffect(.degrees(-90)).padding(1.5).allowsHitTesting(false) }
            }
            .animation(.snappy, value: part)
            .accessibilityValue(going ? "\(Int(part * 100))%" : "")
    }

    // MARK: Contenuto

    @ViewBuilder private func inside(_ songs: [Song]) -> some View {
        let (loading, query) = (K.catalog.loading, K.catalog.query)
        if !K.catalog.error.isEmpty { Nothing(title: K.catalog.error) }
        if !artist, !loading, songs.count > 4 || !query.isEmpty { tools }
        if songs.isEmpty, !query.isEmpty, !loading { Nothing(title: tr("Not here")) }
        if artist, !songs.isEmpty { Heading(tr("Top songs")) }
        list(songs)
        if K.catalog.hasMore { WideButton(tr("Show others"), icon: "chevron.down") { K.catalog.more() } }
        ForEach(Array(K.catalog.related.enumerated()), id: \.offset) { _, row in
            VStack(spacing: 12) {
                if !row.title.isEmpty { Heading(row.title) }
                Carousel(items: row.items.boxes)
            }
        }
        if !K.catalog.biography.isEmpty { Biography(text: K.catalog.biography) }
    }

    private func list(_ songs: [Song]) -> some View {
        LazyVStack(spacing: 3) {
            ForEach(placed(songs)) { one in
                ChosenRow(song: one.song, at: one.at, last: one.at == songs.count - 1 && !K.catalog.hasMore)
            }
        }
        .padding(.horizontal, 16)
    }

    private var tools: some View {
        HStack(spacing: 8) {
            FindField(hint: tr("Search in here"), text: query)
            Menu {
                Picker(tr("Sort"), selection: sort) {
                    Text(tr("Original order")).tag(0)
                    Text(tr("Title")).tag(1)
                    Text(tr("Artist")).tag(2)
                    Text(tr("Duration")).tag(3)
                }
                Toggle(tr("Reverse order"), isOn: reverse)
            } label: {
                Image(systemName: "arrow.up.arrow.down").font(.system(size: 17, weight: .semibold)).foregroundStyle(colors.onSurface).frame(width: 44, height: 44)
            }
            .glass(K.catalog.sort > 0 || K.catalog.reverse ? colors.secondaryContainer : nil, in: Circle())
            .accessibilityLabel(tr("Sort"))
            RoundButton(tr("Select several songs"), icon: "checkmark.circle", on: K.catalog.picking) {
                if K.catalog.picking { K.catalog.pickNone() }
                withAnimation(.snappy) { K.catalog.picking.toggle() }
            }
        }
        .padding(.horizontal, 16)
    }

    private var query: Binding<String> {
        Binding { K.catalog.query } set: {
            guard $0 != K.catalog.query else { return }
            K.catalog.query = $0
            K.catalog.arrange()
        }
    }

    private var sort: Binding<Int> {
        Binding { K.catalog.sort } set: {
            K.catalog.sort = $0
            K.catalog.reverse = false
            K.catalog.arrange()
        }
    }

    private var reverse: Binding<Bool> {
        Binding { K.catalog.reverse } set: {
            K.catalog.reverse = $0
            K.catalog.arrange()
        }
    }

    // MARK: Brani scelti

    @ViewBuilder private var chosen: some View {
        let count = K.catalog.picked
        Button(tr("Done"), systemImage: "xmark") {
            K.catalog.pickNone()
            withAnimation(.snappy) { K.catalog.picking = false }
        }
        Spacer()
        Text(count == 1 ? tr("1 selected") : trf("%@ selected", count)).font(.system(size: 14, weight: .semibold)).fixedSize()
        Spacer()
        Button(tr("All"), systemImage: "checklist.checked") { K.catalog.pickAll() }
        Button(tr("Add to a playlist"), systemImage: "text.badge.plus") { K.catalog.pickedToPlaylist() }.disabled(count == 0)
        Menu(tr("More"), systemImage: "ellipsis") {
            Button(tr("Play next"), systemImage: "text.line.first.and.arrowtriangle.forward") { K.catalog.actPicked(.playNext) }
            Button(tr("Add to queue"), systemImage: "text.append") { K.catalog.actPicked(.enqueue) }
            Button(tr("Like"), systemImage: "heart") { K.catalog.actPicked(.like) }
            Button(tr("Download"), systemImage: "arrow.down.circle") { K.catalog.actPicked(.download) }
            if K.catalog.own {
                Button(tr("Remove from playlist"), systemImage: "minus.circle", role: .destructive) { K.catalog.actPicked(.remove) }
            }
        }
        .disabled(count == 0)
    }
}

/// L'immagine in cima: il filmato dell'artista, quella grande, o intanto la copertina. Sta da sola perché il filmato
/// cambia a ogni fotogramma.
private struct HeroPicture: View {
    let song: Song
    let here: Bool

    var body: some View {
        let (film, portrait) = (K.catalog.film, K.catalog.portrait)
        // Un disegno si vede intero, coi suoi colori attorno.
        let drawn = here && K.catalog.portraitDrawn && !film.shown
        Color.clear
            .overlay {
                if drawn {
                    LinearGradient(colors: [Color(hex: song.tint), Color(hex: song.shade)], startPoint: .topLeading, endPoint: .bottomTrailing)
                } else if here, film.shown {
                    PictureView(picture: film)
                } else if here, portrait.shown {
                    PictureView(picture: portrait)
                } else {
                    Cover(song: song, side: 400)
                }
            }
            .overlay {
                if drawn {
                    Group {
                        if portrait.shown { PictureView(picture: portrait) } else { Cover(song: song, side: 200) }
                    }
                    .frame(width: 200, height: 200)
                    .clipShape(.rect(cornerRadius: Radius.large))
                    .shadow(color: .black.opacity(0.4), radius: 24, y: 10)
                }
            }
            .accessibilityHidden(true)
    }
}

/// Un brano della raccolta. Se è scelto lo sa il motore, e lo si richiede a ogni scelta.
private struct ChosenRow: View {
    let song: Song
    let at: Int
    let last: Bool
    @State private var picked = false

    private struct Asked: Equatable { let picking: Bool; let made: Int }

    var body: some View {
        let picking = K.catalog.picking
        SongRow(song: song, first: at == 0, last: last, picked: picking ? picked : nil) {
            guard picking else { return K.catalog.play(at) }
            picked.toggle()
            K.catalog.pick(song.id)
        }
        .accessibilityAddTraits(picking && picked ? .isSelected : [])
        .task(id: Asked(picking: picking, made: K.catalog.picksMade)) {
            guard picking else { return picked = false }
            let now = await K.catalog.isPicked(song.id, K.catalog.picksMade)
            if !Task.isCancelled { picked = now }
        }
    }
}

/// Chi è l'artista: poche righe, il resto a richiesta.
private struct Biography: View {
    let text: String
    @Environment(\.colors) private var colors
    @State private var long = false

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            Heading(tr("Biography"))
            Text(text)
                .font(.system(size: 14))
                .foregroundStyle(colors.onSurfaceVariant)
                .lineLimit(long || text.count <= 280 ? nil : 5)
                .textSelection(.enabled)
                .padding(.horizontal, 16)
            // Poco più lunga del riquadro non ha niente da nascondere.
            if text.count > 280 {
                WideButton(long ? tr("Show less") : tr("Show more"), icon: long ? "chevron.up" : "chevron.down") { withAnimation(.snappy) { long.toggle() } }
                    .padding(.horizontal, 16)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

/// I coriandoli quando si segue un artista.
private struct Confetti: View {
    /// Quelli di un'altra pagina non contano.
    let on: Bool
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
        .sensoryFeedback(.success, trigger: since) { _, now in now != nil }
        .onChange(of: K.catalog.cheers) {
            guard on else { return }
            let now = Date.now
            since = now
            Task {
                try? await Task.sleep(for: .seconds(2))
                if since == now { since = nil }
            }
        }
    }
}

import SwiftUI

/// La ricerca: il campo è quello di iOS, in basso nel vetro della barra. Sotto, il coniglio che riconosce i brani e il
/// cassetto dei generi che si affaccia dal fondo.
struct SearchPage: View {
    @Environment(\.colors) private var colors
    @Environment(Nav.self) private var nav
    /// Il campo ha il cursore.
    @State private var typing = false

    var body: some View {
        // Mentre ascolta, inquadra o mostra che cosa ha trovato, tutto il posto è suo.
        let away = K.catalog.hearing > 0 || K.scan.open || K.match.state > 0
        // Coi risultati titolo e cronologia lasciano il posto ai filtri.
        let finding = !K.catalog.typed.isEmpty && !away
        let filtered = finding && K.catalog.resultsTitle.isEmpty
        Group {
            if finding { Found() } else { Listener(away: away, recalling: typing) }
        }
        .page(colors)
        .navigationTitle(finding ? "" : tr("Search"))
        .toolbarTitleDisplayMode(.inline)
        .toolbar {
            if filtered {
                // I filtri hanno già il loro margine: quello della barra si toglie. Nasconderla non si può, il campo è suo.
                ToolbarItem(placement: .principal) { Kinds().padding(.horizontal, -16) }
            } else if !finding {
                ToolbarItem(placement: .topBarTrailing) {
                    Button(tr("Recognized songs"), systemImage: "clock.arrow.circlepath") { nav.sheet = .recognized }
                }
            }
        }
        .toolbarVisibility(away ? .hidden : .automatic, for: .navigationBar)
        .searchable(text: Binding { K.catalog.typed } set: { look(for: $0) }, isPresented: $typing, prompt: tr("Songs, albums, artists"))
        .onChange(of: away) { if away { typing = false } }
        // Toccare il campo mentre si inquadra riporta alla ricerca.
        .onChange(of: typing) { if typing, K.scan.open { K.scan.leave() } }
        .onChange(of: K.catalog.seek, initial: true) { _, on in
            guard on else { return }
            K.catalog.seek = false
            typing = true
        }
        .onAppear {
            nav.arrived(.search)
            // Le ultime ricerche si leggono cercando niente.
            if K.catalog.typed.isEmpty { K.catalog.search("") }
        }
        .onDisappear {
            if K.catalog.hearing > 0 { K.catalog.recognize() }
            if K.scan.open { K.scan.leave() }
        }
    }

    private func look(for text: String) {
        guard text != K.catalog.typed else { return }
        K.catalog.typed = text
        K.catalog.search(text)
    }
}

/// Che cosa si cerca: tutto, brani, video, album…
private struct Kinds: View {
    var body: some View {
        Chips(options: K.catalog.kinds.enumerated().map { Choice($0.offset, $0.element) }, chosen: Binding { K.catalog.kind } set: {
            K.catalog.kind = $0
            K.catalog.search(K.catalog.typed)
        })
    }
}

/// Parole da riprendere con un tocco: i suggerimenti, o le ultime ricerche.
private struct Words: View {
    let words: [String]
    let icon: String
    @Environment(\.colors) private var colors

    var body: some View {
        ScrollView(.horizontal) {
            HStack(spacing: 16) {
                ForEach(words, id: \.self) { word in
                    Button(word, systemImage: icon) {
                        K.catalog.typed = word
                        K.catalog.search(word)
                    }
                    .font(.system(size: 14, weight: .medium))
                    .foregroundStyle(colors.primary)
                    .frame(minHeight: 32)
                }
            }
            .padding(.horizontal, 20)
        }
        .scrollIndicators(.hidden)
    }
}

/// Ciò che si è trovato scrivendo, o dentro a un link incollato.
private struct Found: View {
    @Environment(\.colors) private var colors
    @Environment(Nav.self) private var nav

    var body: some View {
        let results = K.catalog.results.boxes
        let pasted = !K.catalog.resultsTitle.isEmpty
        let words = K.catalog.suggestions.filter { $0 != K.catalog.typed }
        ScrollView {
            VStack(spacing: 16) {
                // I suggerimenti stanno sopra ai risultati: quelli di iOS li coprirebbero.
                if pasted { header(results) } else if !words.isEmpty { Words(words: words, icon: "magnifyingglass") }
                if !K.catalog.linkProblem.isEmpty {
                    Nothing(title: K.catalog.linkProblem)
                } else if results.isEmpty {
                    if K.catalog.searching { LoadingShape().padding(.top, 80) } else { nothing }
                }
                SongList(songs: results) { i in
                    if pasted, results.count > 1, results[i].kind == .song { K.catalog.playResults(i) } else { nav.tap(results[i]) }
                }
            }
            .padding(.top, 4)
            .padding(.bottom, 12)
        }
        .scrollDismissesKeyboard(.immediately)
    }

    @ViewBuilder private var nothing: some View {
        if K.catalog.problem.isEmpty { Nothing(title: tr("No results"), note: tr("Try other words.")) } else { Nothing(title: K.catalog.problem) }
    }

    private func header(_ results: [Song]) -> some View {
        HStack(spacing: 12) {
            VStack(alignment: .leading, spacing: 2) {
                Text(K.catalog.resultsTitle).font(.system(size: 22, weight: .bold)).foregroundStyle(colors.onSurface).accessibilityAddTraits(.isHeader)
                if !K.catalog.resultsNote.isEmpty { Text(K.catalog.resultsNote).font(.system(size: 13)).foregroundStyle(colors.onSurfaceVariant) }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            if results.count > 1, results[0].kind == .song {
                WideButton(tr("Play"), icon: "play.fill", main: true) { K.catalog.playResults(0) }
            }
        }
        .padding(.horizontal, 20)
    }
}

/// Il coniglio che riconosce la musica attorno, o canticchiata: capisce da sé quale delle due. Al suo posto vengono il
/// lettore dei codici e il brano trovato.
private struct Listener: View {
    let away: Bool
    let recalling: Bool
    @Environment(\.colors) private var colors

    var body: some View {
        let phase = K.catalog.hearing
        GeometryReader { area in
            let tall = area.size.height
            let peek = min(270, max(150, tall * 0.34))
            ZStack(alignment: .top) {
                Stave(on: phase == 1 || K.scan.open, loud: K.catalog.loudness).ignoresSafeArea()
                Group {
                    if K.match.state > 0 {
                        MatchView(tall: tall).transition(.scale(scale: 0.8).combined(with: .opacity))
                    } else if K.scan.open {
                        ScanView(tall: tall).transition(.scale(scale: 0.5).combined(with: .opacity))
                    } else {
                        ears(phase, away ? 1 : min(1, max(0.5, (tall - peek) * 0.44 / 184)))
                    }
                }
                .frame(maxWidth: .infinity)
                .frame(height: away ? tall : tall - peek)
                // Dietro al vetro del cassetto aperto traspare solo lo spartito.
                .opacity(K.catalog.genresOpen ? 0 : 1)
                .accessibilityHidden(K.catalog.genresOpen)
                if recalling, !away, !K.catalog.genresOpen, !K.catalog.suggestions.isEmpty {
                    Words(words: K.catalog.suggestions, icon: "clock").padding(.top, 8).transition(.opacity)
                }
            }
            .overlay(alignment: .top) {
                GenreDrawer(tall: tall, peek: peek, under: area.safeAreaInsets.bottom, away: away)
            }
        }
        .ignoresSafeArea(.keyboard)
        .animation(.spring(duration: 0.55), value: phase)
        .animation(.spring(duration: 0.55), value: K.match.state)
        .animation(.spring(duration: 0.55), value: K.scan.open)
        .animation(.snappy, value: recalling)
        .sensoryFeedback(.impact, trigger: phase)
        .sensoryFeedback(trigger: K.match.state) { _, now in now == 1 ? .success : now > 1 ? .warning : nil }
    }

    private func ears(_ phase: Int, _ part: Double) -> some View {
        VStack(spacing: 16) {
            rabbit(phase, part)
            Text(phase == 1 ? tr("Listening…") : phase == 2 ? tr("Looking for it…") : tr("Tap, then play or hum a song"))
                .font(.system(size: 17, weight: .semibold))
                .foregroundStyle(colors.onSurface)
                .contentTransition(.opacity)
            if !away { WideButton(tr("Spotify code"), icon: "camera.fill") { K.scan.start() } }
        }
    }

    private func rabbit(_ phase: Int, _ part: Double) -> some View {
        let loud = K.catalog.loudness
        return Button { K.catalog.recognize() } label: {
            ZStack {
                if phase == 1 { Ripples(loud: loud) }
                if phase == 0 {
                    ForEach([1.2, 1.1], id: \.self) { Circle().stroke(colors.primary.opacity(0.4), lineWidth: 1).scaleEffect($0) }
                }
                if phase == 2 {
                    LoadingShape(size: 200).environment(\.colors, melting)
                }
                Bunny(phase: phase, loud: loud, ink: colors.onPrimaryContainer)
                    .frame(width: 236)
                    .frame(width: 184, height: 184)
                    .glass(phase == 2 ? nil : colors.primaryContainer, in: Circle())
            }
            .frame(width: 184, height: 184)
            .scaleEffect(part * (1 + (phase == 1 ? loud * 0.04 : 0)))
            .animation(.easeOut(duration: 0.14), value: loud)
            .frame(width: 184 * part, height: 184 * part)
            .padding(24)
        }
        .buttonStyle(.plain)
        .accessibilityLabel(phase > 0 ? tr("Stop listening") : tr("Recognize a song"))
    }

    /// La forma che cambia sta dietro al coniglio: del colore del suo cerchio.
    private var melting: Palette {
        var other = colors
        other.primary = colors.primaryContainer
        return other
    }
}

/// Le onde attorno al coniglio che ascolta.
private struct Ripples: View {
    let loud: Double
    @Environment(\.colors) private var colors

    var body: some View {
        TimelineView(.animation) { clock in
            let pulse = clock.date.timeIntervalSinceReferenceDate / 2
            ZStack {
                ForEach(0..<3) { i in
                    let part = (pulse + Double(i) / 3).truncatingRemainder(dividingBy: 1)
                    Circle().fill(colors.primary.opacity((1 - part) * 0.3)).scaleEffect(1 + part * (0.18 + loud * 0.3))
                }
            }
        }
    }
}

/// Il cassetto dei generi: spunta dal fondo, si tira su per vederli tutti e giù per tornare al coniglio.
private struct GenreDrawer: View {
    /// Il posto libero sopra alla barra, quanto spunta da chiuso e quanto è coperto dalla barra.
    let tall, peek, under: CGFloat
    let away: Bool
    @Environment(\.colors) private var colors
    @Environment(Nav.self) private var nav
    /// Quanto lo ha spostato il dito.
    @State private var pull: CGFloat = 0
    @State private var held = false
    @State private var scroll = ScrollPosition(edge: .top)

    private var open: Bool { K.catalog.genresOpen }

    private var trip: CGFloat { max(1, tall - peek - 8) }

    private var top: CGFloat {
        if away { return tall + under + 24 }
        return 8 + min(trip, max(0, (open ? 0 : trip) + pull))
    }

    var body: some View {
        VStack(spacing: 0) {
            header
            ScrollView {
                if K.catalog.genres.isEmpty { LoadingShape().padding(24) }
                LazyVGrid(columns: [GridItem(.adaptive(minimum: 150), spacing: 12)], spacing: 12) {
                    ForEach(placed(K.catalog.genres.boxes)) { genre in
                        Button { nav.tap(genre.song) } label: { GenreTile(genre: genre.song) }.buttonStyle(.plain)
                    }
                }
                .padding(.horizontal, 16)
                .padding(.top, 4)
                .padding(.bottom, under + 16)
            }
            .scrollPosition($scroll)
            .scrollDisabled(!open)
            .scrollIndicators(.hidden)
            .ignoresSafeArea(.container, edges: .bottom)
            // In cima alla lista, tirare ancora giù lo richiude.
            .onScrollPhaseChange { old, _, now in
                if open, old == .interacting, now.geometry.contentOffset.y < -50 { put(false) }
            }
        }
        .frame(height: tall - 8 + under, alignment: .top)
        .clipShape(shape)
        .background { Color.clear.glassEffect(.regular.tint(colors.container.opacity(0.55)), in: shape) }
        .contentShape(shape)
        // Da chiuso si tira da ogni punto; da aperto solo dalla maniglia, perché sotto si scorre.
        .highPriorityGesture(drag, isEnabled: !open)
        .offset(y: top)
        .animation(.spring(duration: 0.55), value: away)
        .onChange(of: away) { if away { put(false) } }
        .sensoryFeedback(.selection, trigger: open)
        .accessibilityHidden(away)
    }

    private var shape: UnevenRoundedRectangle {
        UnevenRoundedRectangle(topLeadingRadius: Radius.sheet, topTrailingRadius: Radius.sheet, style: .continuous)
    }

    private var header: some View {
        Button { put(!open) } label: {
            VStack(alignment: .leading, spacing: 8) {
                Capsule()
                    .fill(colors.onSurfaceVariant.opacity(held ? 0.9 : 0.5))
                    .frame(width: held ? 52 : 36, height: 5)
                    .frame(maxWidth: .infinity)
                HStack {
                    Text(tr("Browse genres")).font(.system(size: 20, weight: .bold)).foregroundStyle(colors.onSurface)
                    Spacer()
                    Image(systemName: "chevron.up").font(.system(size: 15, weight: .semibold)).foregroundStyle(colors.onSurfaceVariant).rotationEffect(.degrees(open ? 180 : 0))
                }
                .padding(.horizontal, 20)
            }
            .padding(.top, 8)
            .padding(.bottom, 12)
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .highPriorityGesture(drag, isEnabled: open)
        .animation(.spring(duration: 0.2, bounce: 0.4), value: held)
    }

    private var drag: some Gesture {
        // Il cassetto segue il dito: si misura sullo schermo, non su di lui.
        DragGesture(minimumDistance: 10, coordinateSpace: .global)
            .onChanged { (pull, held) = ($0.translation.height, true) }
            .onEnded { move in
                let going = move.predictedEndTranslation.height
                put(open ? going < trip * 0.35 : going < -trip * 0.35)
            }
    }

    private func put(_ up: Bool) {
        withAnimation(.spring(duration: 0.4, bounce: 0.12)) {
            K.catalog.genresOpen = up
            (pull, held) = (0, false)
        }
        // Richiuso, si riparte dalle prime righe.
        if !up { scroll.scrollTo(edge: .top) }
    }
}

/// Un genere: il suo colore, il nome e la copertina storta che esce dall'angolo.
private struct GenreTile: View {
    let genre: Song

    var body: some View {
        Color(hex: genre.tint).mix(with: .black, by: 0.28)
            .frame(height: 92)
            .overlay(alignment: .topTrailing) {
                Cover(song: genre).frame(width: 72, height: 72).clipShape(.rect(cornerRadius: 10)).rotationEffect(.degrees(22)).offset(x: 6, y: 28)
            }
            .overlay(alignment: .topLeading) {
                Text(genre.title).font(.system(size: 15, weight: .bold)).foregroundStyle(.white).lineLimit(2).padding(.leading, 16).padding(.top, 14).padding(.trailing, 58)
            }
            .clipShape(.rect(cornerRadius: Radius.medium))
            .contentShape(.rect)
    }
}

import SwiftUI

/// La ricerca: il campo è quello di iOS, in basso nel vetro della barra. Sotto, il coniglio che riconosce i brani e i
/// cassetto dei generi che si affaccia dal fondo.
struct SearchPage: View {
    @Environment(\.colors) private var colors
    @Environment(Player.self) private var player
    @Environment(Library.self) private var library
    @Environment(Nav.self) private var nav
    @State private var text = ""
    @State private var kind: Kind?
    @State private var results: [Song] = []
    @State private var suggestions: [String] = []
    @State private var searching = false

    var body: some View {
        Group {
            if text.isEmpty { Listener() } else { found }
        }
        .page(colors)
        .navigationTitle(tr("Search"))
        .toolbarTitleDisplayMode(.inline)
        .searchable(text: $text, prompt: tr("Songs, albums, artists"))
        .task(id: Asked(text: text, kind: kind)) {
            guard !text.isEmpty else {
                (results, suggestions) = ([], [])
                return
            }
            searching = true
            // Si aspetta che chi scrive si fermi.
            try? await Task.sleep(for: .milliseconds(220))
            guard !Task.isCancelled else { return }
            async let words = player.engine.suggestions(text)
            async let songs = player.engine.search(text, kind: kind)
            let new = await (words, songs)
            guard !Task.isCancelled else { return }
            suggestions = new.0.filter { $0 != text }
            results = new.1
            searching = false
        }
    }

    private struct Asked: Equatable { let text: String; let kind: Kind? }

    private var found: some View {
        ScrollView {
            VStack(spacing: 16) {
                Chips(options: [
                    Choice(Kind?.none, tr("All")), Choice(.song, tr("Songs")), Choice(.album, tr("Albums")),
                    Choice(.artist, tr("Artists")), Choice(.playlist, tr("Playlists")), Choice(.podcast, tr("Podcasts")),
                ], chosen: $kind)
                // I suggerimenti stanno sopra ai risultati: quelli di iOS li coprirebbero.
                if !suggestions.isEmpty {
                    ScrollView(.horizontal) {
                        HStack(spacing: 16) {
                            ForEach(suggestions, id: \.self) { word in
                                Button(word, systemImage: "magnifyingglass") { text = word }.font(.system(size: 14, weight: .medium)).foregroundStyle(colors.primary)
                            }
                        }
                        .padding(.horizontal, 20)
                    }
                    .scrollIndicators(.hidden)
                }
                if results.isEmpty {
                    if searching { LoadingShape().padding(.top, 80) } else { Nothing(title: tr("No results"), note: tr("Try other words")) }
                }
                LazyVStack(spacing: 3) {
                    ForEach(Array(results.enumerated()), id: \.element.id) { i, item in
                        SongRow(song: item, first: i == 0, last: i == results.count - 1) {
                            if item.kind == .song { player.play([item]) } else { nav.open(item.kind == .podcast ? .show(item) : .collection(item)) }
                        }
                    }
                }
                .padding(.horizontal, 16)
            }
            .padding(.vertical, 12)
        }
    }
}

/// Il coniglio che riconosce la musica attorno, o canticchiata.
private struct Listener: View {
    @Environment(\.colors) private var colors
    @Environment(Player.self) private var player
    @Environment(Library.self) private var library
    @Environment(Nav.self) private var nav
    /// 0 fermo, 1 ascolta, 2 cerca.
    @State private var phase = 0
    @State private var loud = 0.0
    @State private var humming = false
    @State private var listening: Task<Void, Never>?
    @State private var found: Song?
    @State private var past = false
    @State private var browsing = false

    var body: some View {
        // Mentre ascolta, o quando ha trovato, il cassetto scende e il posto è tutto del coniglio.
        let away = phase > 0 || found != nil
        GeometryReader { area in
            let tall = area.size.height
            let peek = min(270, max(150, tall * 0.34))
            ZStack(alignment: .top) {
                Stave(on: phase == 1, loud: loud).ignoresSafeArea()
                VStack(spacing: 16) {
                    if let found, phase == 0 { answer(found) } else {
                        rabbit(away ? 1 : min(1, max(0.5, (tall - peek) * 0.44 / 184)))
                        Text(phase == 0 ? (humming ? tr("Tap and hum a song") : tr("Tap to recognize a song")) : phase == 1 ? tr("Listening…") : tr("Searching…"))
                            .font(.system(size: 17, weight: .semibold))
                            .foregroundStyle(colors.onSurface)
                            .contentTransition(.opacity)
                    }
                    if !away {
                        Picker(tr("What to listen to"), selection: $humming) {
                            Text(tr("Music around")).tag(false)
                            Text(tr("I'll hum it")).tag(true)
                        }
                        .pickerStyle(.segmented)
                        .padding(.horizontal, 48)
                    }
                }
                .frame(maxWidth: .infinity)
                .frame(height: away ? tall : tall - peek)
                // Dietro al vetro del cassetto aperto traspare solo lo spartito.
                .opacity(browsing ? 0 : 1)
                .accessibilityHidden(browsing)
            }
            .overlay(alignment: .top) {
                GenreDrawer(open: $browsing, genres: library.genres, tall: tall, peek: peek, under: area.safeAreaInsets.bottom, away: away)
            }
        }
        .ignoresSafeArea(.keyboard)
        .animation(.spring(duration: 0.55), value: phase)
        .animation(.spring(duration: 0.55), value: found)
        .toolbar {
            ToolbarItem(placement: .topBarTrailing) {
                Button(tr("Recognized songs"), systemImage: "clock.arrow.circlepath") { past = true }
            }
        }
        .toolbarVisibility(phase == 0 ? .automatic : .hidden, for: .navigationBar)
        .sheet(isPresented: $past) { RecognizedSheet() }
        .onDisappear { stop() }
        .sensoryFeedback(.impact, trigger: phase)
    }

    private func rabbit(_ part: Double) -> some View {
        Button(action: toggle) {
            ZStack {
                if phase == 1 {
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

    private func answer(_ song: Song) -> some View {
        VStack(spacing: 14) {
            Cover(song: song).frame(width: 210, height: 210).clipShape(.rect(cornerRadius: Radius.sheet)).shadow(color: Color(hex: song.tint).opacity(0.5), radius: 30)
            Text(song.title).font(.system(size: 24, weight: .bold)).foregroundStyle(colors.onSurface)
            Text(song.artist).foregroundStyle(colors.onSurfaceVariant)
            GlassEffectContainer(spacing: 10) {
                HStack(spacing: 10) {
                    WideButton(tr("Play"), icon: "play.fill", main: true) { player.play([song]) }
                    RoundButton(tr("Add to playlist"), icon: "plus") { nav.sheet = .addTo(song) }
                    RoundButton(tr("Listen again"), icon: "arrow.clockwise") { found = nil; toggle() }
                    RoundButton(tr("Close"), icon: "xmark") { found = nil }
                }
            }
        }
        .transition(.scale(scale: 0.8).combined(with: .opacity))
    }

    private func toggle() {
        if phase > 0 { return stop() }
        (found, phase) = (nil, 1)
        listening = Task {
            let song = await player.engine.recognize(humming: humming) { level in
                withAnimation(.easeOut(duration: 0.14)) { loud = level }
            } searching: {
                (phase, loud) = (2, 0)
            }
            guard !Task.isCancelled else { return }
            phase = 0
            found = song
            if let song { library.remember(song) } else { nav.say(tr("I couldn't recognize it")) }
        }
    }

    private func stop() {
        listening?.cancel()
        (phase, loud) = (0, 0)
    }
}

/// Il cassetto dei generi: spunta dal fondo, si tira su per vederli tutti e giù per tornare al coniglio.
private struct GenreDrawer: View {
    @Binding var open: Bool
    let genres: [Song]
    /// Il posto libero sopra alla barra, quanto spunta da chiuso e quanto è coperto dalla barra.
    let tall, peek, under: CGFloat
    let away: Bool
    @Environment(\.colors) private var colors
    @Environment(Nav.self) private var nav
    /// Quanto lo ha spostato il dito.
    @State private var pull: CGFloat = 0
    @State private var held = false
    @State private var scroll = ScrollPosition(edge: .top)

    private var trip: CGFloat { max(1, tall - peek - 8) }

    private var top: CGFloat {
        if away { return tall + under + 24 }
        return 8 + min(trip, max(0, (open ? 0 : trip) + pull))
    }

    var body: some View {
        VStack(spacing: 0) {
            header
            ScrollView {
                LazyVGrid(columns: [GridItem(.adaptive(minimum: 150), spacing: 12)], spacing: 12) {
                    ForEach(genres) { genre in
                        Button { nav.open(.collection(genre)) } label: { GenreTile(genre: genre) }.buttonStyle(.plain)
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
        withAnimation(.spring(duration: 0.4, bounce: 0.12)) { (open, pull, held) = (up, 0, false) }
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

private struct RecognizedSheet: View {
    @Environment(\.dismiss) private var dismiss
    @Environment(Library.self) private var library

    var body: some View {
        NavigationStack {
            ScrollView {
                if library.recognized.isEmpty { Nothing(title: tr("No recognized songs yet"), note: tr("The songs the rabbit finds end up here")) }
                SongList(songs: library.recognized)
            }
            .navigationTitle(tr("Recognized songs"))
            .toolbarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .cancellationAction) { Button(role: .close) { dismiss() } } }
        }
        .sheetStyle()
    }
}

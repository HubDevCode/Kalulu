import SwiftUI

/// La ricerca: il campo è quello di iOS, in basso nel vetro della barra. Sotto, il coniglio che riconosce i brani e i
/// generi che si affacciano dal fondo.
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

    var body: some View {
        ZStack {
            Stave(on: phase == 1, loud: loud).ignoresSafeArea()
            ScrollView {
                VStack(spacing: 20) {
                    Spacer(minLength: phase == 0 ? 8 : 90)
                    if let found, phase == 0 { answer(found) } else { rabbit }
                    Text(phase == 0 ? (humming ? tr("Tap and hum a song") : tr("Tap to recognize a song")) : phase == 1 ? tr("Listening…") : tr("Searching…"))
                        .font(.system(size: 17, weight: .semibold))
                        .foregroundStyle(colors.onSurface)
                        .contentTransition(.opacity)
                    if phase == 0 {
                        Picker(tr("What to listen to"), selection: $humming) {
                            Text(tr("Music around")).tag(false)
                            Text(tr("I'll hum it")).tag(true)
                        }
                        .pickerStyle(.segmented)
                        .padding(.horizontal, 48)
                        genres.padding(.top, 12)
                    }
                }
                .frame(maxWidth: .infinity)
                .padding(.bottom, 24)
            }
            .scrollDisabled(phase != 0)
        }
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

    private var rabbit: some View {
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
            .scaleEffect(1 + (phase == 1 ? loud * 0.04 : 0))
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

    private var genres: some View {
        VStack(spacing: 12) {
            Heading(tr("Genres and moods"))
            LazyVGrid(columns: [GridItem(spacing: 10), GridItem()], spacing: 10) {
                ForEach(library.genres) { genre in
                    Button { nav.open(.collection(genre)) } label: {
                        Color(hex: genre.tint).mix(with: .black, by: 0.28)
                            .frame(height: 92)
                            .overlay(alignment: .bottomTrailing) {
                                Cover(song: genre).frame(width: 66, height: 66).clipShape(.rect(cornerRadius: 10)).rotationEffect(.degrees(22)).offset(x: 14, y: 12)
                            }
                            .overlay(alignment: .topLeading) {
                                Text(genre.title).font(.system(size: 17, weight: .bold)).foregroundStyle(.white).padding(14)
                            }
                            .clipShape(.rect(cornerRadius: Radius.medium))
                    }
                    .buttonStyle(.plain)
                }
            }
            .padding(.horizontal, 16)
        }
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

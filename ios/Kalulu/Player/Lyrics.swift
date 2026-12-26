import SwiftUI

struct LyricsSheet: View {
    @Environment(\.colors) private var colors
    @Environment(\.dismiss) private var dismiss
    @Environment(Player.self) private var player
    @State private var tools = false

    var body: some View {
        NavigationStack {
            Group {
                if player.verses.isEmpty { Nothing(title: tr("No lyrics"), note: tr("Kalulu couldn't find the lyrics of this song")) } else { LyricsView() }
            }
            .navigationTitle(tr("Lyrics"))
            .toolbarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button(role: .close) { dismiss() } }
                ToolbarItem(placement: .primaryAction) { Button(tr("Lyrics tools"), systemImage: "textformat.size") { tools = true } }
            }
            .sheet(isPresented: $tools) { LyricsTools() }
        }
        .sheetStyle([.large])
    }
}

/// Il testo che segue la musica.
struct LyricsView: View {
    @Environment(\.colors) private var colors
    @Environment(Player.self) private var player
    @Environment(Prefs.self) private var prefs
    @State private var line: Int?
    /// Chi scorre col dito guarda dove vuole finché non chiede di tornare.
    @State private var free = false

    var body: some View {
        ScrollViewReader { scroll in
            ScrollView {
                LazyVStack(spacing: 0) {
                    ForEach(player.verses) { verse in
                        VerseView(verse: verse, away: free ? 0 : abs(verse.id - (line ?? 0)), lit: verse.id == line)
                            .id(verse.id)
                            .contentShape(.rect)
                            .onTapGesture {
                                guard prefs.flag("tap-seek") else { return }
                                player.seek(verse.start)
                                free = false
                            }
                    }
                    Text(trf("Lyrics provided by %@", "LrcLib")).font(.system(size: 13, weight: .medium)).foregroundStyle(ink.opacity(0.6)).padding(.top, 24)
                }
                .padding(.horizontal, 20)
                .padding(.vertical, 160)
            }
            .scrollIndicators(.hidden)
            .mask(LinearGradient(stops: [.init(color: .clear, location: 0), .init(color: .black, location: 0.14), .init(color: .black, location: 0.82), .init(color: .clear, location: 1)], startPoint: .top, endPoint: .bottom))
            .onScrollPhaseChange { _, phase in if phase == .interacting { free = true } }
            .onChange(of: line) { follow(scroll) }
            .onChange(of: free) { if !free { follow(scroll) } }
            .task {
                while !Task.isCancelled {
                    let now = player.position() + prefs.number("offset") / 1000
                    let new = player.verses.last { $0.start <= now }?.id
                    if new != line { line = new }
                    try? await Task.sleep(for: .milliseconds(40))
                }
            }
            .overlay(alignment: .bottom) {
                if free, prefs.flag("auto-scroll") {
                    WideButton(tr("Auto-scroll"), icon: "arrow.down.to.line") { withAnimation(.snappy) { free = false } }.padding(.bottom, 20).transition(.scale.combined(with: .opacity))
                }
            }
            .animation(.snappy, value: free)
        }
    }

    private func follow(_ scroll: ScrollViewProxy) {
        guard let line, !free, prefs.flag("auto-scroll") else { return }
        withAnimation(.spring(duration: 0.7, bounce: 0.12)) { scroll.scrollTo(line, anchor: UnitPoint(x: 0.5, y: 0.36)) }
    }

    private var ink: Color { prefs.pick("ink") == 1 ? colors.onSurface : colors.primaryFixed }
}

private struct VerseView: View {
    let verse: Verse
    /// Quante righe la separano da quella che si canta.
    let away: Int
    let lit: Bool
    @Environment(\.colors) private var colors
    @Environment(Player.self) private var player
    @Environment(Prefs.self) private var prefs

    private var ink: Color { prefs.pick("ink") == 1 ? colors.onSurface : colors.primaryFixed }
    /// Sul telefono i testi sono tre quarti della misura scelta.
    private var size: CGFloat { prefs.number("size") * 0.75 }
    private var dim: Double { prefs.flag("brighter") ? 0.4 : 0.22 }

    private var place: HorizontalAlignment {
        if prefs.flag("sides"), verse.side > 0 { return verse.side == 1 ? .leading : .trailing }
        return [.leading, .center, .trailing][min(2, prefs.pick("align"))]
    }

    var body: some View {
        if verse.gap {
            Gap(verse: verse, ink: ink).frame(height: lit ? 56 : 0).opacity(lit ? 1 : 0).clipped().animation(.spring(duration: 0.6), value: lit)
        } else {
            VStack(alignment: place, spacing: 6) {
                if lit, !verse.words.isEmpty, prefs.pick("effect") != 4 {
                    TimelineView(.animation(paused: !player.playing)) { clock in
                        Flow(alignment: place, spacing: size * 0.26, line: size * (prefs.number("spacing") - 1) * 0.6) {
                            let now = player.position(at: clock.date) + prefs.number("offset") / 1000
                            ForEach(verse.words.indices, id: \.self) { word(verse.words[$0], now) }
                        }
                    }
                } else {
                    Flow(alignment: place, spacing: size * 0.26, line: size * (prefs.number("spacing") - 1) * 0.6) {
                        ForEach(verse.text.split(separator: " ").indices, id: \.self) { i in
                            Text(verse.text.split(separator: " ")[i]).font(.system(size: size, weight: .bold)).foregroundStyle(ink.opacity(lit ? 1 : dim))
                        }
                    }
                }
                if !verse.echo.isEmpty, lit || prefs.flag("echo") {
                    Text(verse.echo).font(.system(size: size * 0.62, weight: .semibold)).foregroundStyle(ink.opacity(lit ? 0.75 : dim)).transition(.scale(scale: 0.8).combined(with: .opacity))
                }
                if !verse.translation.isEmpty, prefs.flag("translate") {
                    Text(verse.translation).font(.system(size: size * 0.55, weight: .medium)).foregroundStyle(ink.opacity(lit ? 0.75 : dim))
                }
            }
            .frame(maxWidth: .infinity, alignment: Alignment(horizontal: place, vertical: .center))
            .padding(.vertical, 14)
            .scaleEffect(scale, anchor: place == .leading ? .leading : place == .center ? .center : .trailing)
            .blur(radius: prefs.flag("blur") && !lit ? min(6, Double(away) * 1.1) : 0)
            .animation(.timingCurve(0.4, 0, 0.2, 1, duration: 0.75), value: lit)
            .animation(.timingCurve(0.4, 0, 0.2, 1, duration: 0.8), value: away)
            .accessibilityElement()
            .accessibilityLabel(verse.text)
            .accessibilityAddTraits(.isButton)
        }
    }

    private var scale: Double {
        switch away {
        case 0: 1
        case 1: 0.97
        case 2, 3: 0.93
        case 4: 0.9
        default: 0.85
        }
    }

    /// La luce scorre sulla parola mentre la si canta.
    private func word(_ word: Word, _ now: Double) -> some View {
        let part = min(1, max(0, (now - word.start) / max(0.05, word.end - word.start)))
        let effect = prefs.pick("effect")
        let text = Text(word.text).font(.system(size: size, weight: .bold))
        // 0 Apple: si alza piano. 1 Braccato: netta. 2 Espressiva: cresce mentre la si canta. 3 Semplice: si accende.
        let soft = effect == 1 ? 0.02 : 0.25
        let head = part * (1 + soft)
        return text
            .foregroundStyle(ink.opacity(effect == 3 ? dim + (1 - dim) * part : dim))
            .overlay {
                if effect != 3 {
                    text.foregroundStyle(ink).mask(LinearGradient(stops: [
                        .init(color: .black, location: max(0, head - soft)), .init(color: .clear, location: max(0.001, min(1.3, head))),
                    ], startPoint: .leading, endPoint: .trailing))
                }
            }
            .scaleEffect(effect == 2 ? 1 + 0.09 * sin(part * .pi) : 1)
            .offset(y: effect == 0 ? -2 * part : effect == 2 ? -4 * sin(part * .pi) : 0)
            .shadow(color: ink.opacity(effect == 2 ? 0.6 * sin(part * .pi) : 0), radius: 10)
    }
}

/// La pausa strumentale: un anello che si riempie.
private struct Gap: View {
    let verse: Verse
    let ink: Color
    @Environment(Player.self) private var player

    var body: some View {
        TimelineView(.animation(paused: !player.playing)) { clock in
            let done = min(1, max(0, (player.position(at: clock.date) - verse.start) / max(0.1, verse.end - verse.start)))
            ZStack {
                Circle().stroke(ink.opacity(0.3), lineWidth: 4)
                Circle().trim(from: 0, to: done).stroke(ink, style: StrokeStyle(lineWidth: 4, lineCap: .round)).rotationEffect(.degrees(-90))
            }
            .frame(width: 30, height: 30)
        }
        .accessibilityHidden(true)
    }
}

/// Mette le parole in fila e va a capo.
struct Flow: Layout {
    var alignment = HorizontalAlignment.leading
    var spacing: CGFloat = 8
    var line: CGFloat = 8

    private struct Row { var items: [(Int, CGSize)] = []; var width: CGFloat = 0; var height: CGFloat = 0 }

    private func rows(_ width: CGFloat, _ views: Subviews) -> [Row] {
        var rows = [Row()]
        for i in views.indices {
            let size = views[i].sizeThatFits(ProposedViewSize(width: width, height: nil))
            var last = rows[rows.count - 1]
            if !last.items.isEmpty, last.width + spacing + size.width > width {
                rows.append(Row())
                last = Row()
            }
            last.width += size.width + (last.items.isEmpty ? 0 : spacing)
            last.height = max(last.height, size.height)
            last.items.append((i, size))
            rows[rows.count - 1] = last
        }
        return rows
    }

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let rows = self.rows(proposal.width ?? .infinity, subviews)
        let height = rows.reduce(0) { $0 + $1.height } + line * CGFloat(rows.count - 1)
        return CGSize(width: rows.map(\.width).max() ?? 0, height: height)
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        var y = bounds.minY
        for row in rows(bounds.width + 0.5, subviews) {
            let free = bounds.width - row.width
            var x = bounds.minX + (alignment == .leading ? 0 : alignment == .center ? free / 2 : free)
            for (i, size) in row.items {
                subviews[i].place(at: CGPoint(x: x, y: y + (row.height - size.height) / 2), proposal: ProposedViewSize(size))
                x += size.width + spacing
            }
            y += row.height + line
        }
    }
}

/// Traduzione, pronuncia, grandezza, anticipo, animazione.
struct LyricsTools: View {
    @Environment(\.colors) private var colors
    @Environment(\.dismiss) private var dismiss
    @Environment(Nav.self) private var nav
    @Environment(Prefs.self) private var prefs

    var body: some View {
        NavigationStack {
            Form {
                Section {
                    Toggle(tr("Translate"), systemImage: "globe", isOn: prefs.isOn("translate"))
                    Toggle(tr("Pronunciation"), systemImage: "character.phonetic", isOn: prefs.isOn("romanize"))
                    Stepper(value: prefs.value("size"), in: 24...60, step: 2) { row(tr("Size"), "textformat.size", "\(prefs.pick("size"))") }
                    Stepper(value: prefs.value("offset"), in: -2000...2000, step: 250) { row(tr("Offset"), "timer", String(format: "%+.2f s", prefs.number("offset") / 1000)) }
                }
                .listRowBackground(colors.containerHigh.opacity(0.6))
                Section(tr("Word animation")) {
                    Picker(tr("Word animation"), selection: prefs.choice("effect")) {
                        ForEach(Array(["Apple", tr("Tight"), tr("Expressive"), tr("Simple"), tr("None")].enumerated()), id: \.offset) { Text($0.element).tag($0.offset) }
                    }
                    .pickerStyle(.inline)
                    .labelsHidden()
                }
                .listRowBackground(colors.containerHigh.opacity(0.6))
                Section {
                    Button(tr("All lyrics settings"), systemImage: "gearshape") { nav.open(.prefs("lyrics")) }
                }
                .listRowBackground(colors.containerHigh.opacity(0.6))
            }
            .navigationTitle(tr("Lyrics tools"))
            .toolbarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .cancellationAction) { Button(role: .close) { dismiss() } } }
        }
        .sheetStyle()
    }

    private func row(_ title: String, _ icon: String, _ value: String) -> some View {
        HStack {
            Label(title, systemImage: icon)
            Spacer()
            Text(value).foregroundStyle(colors.primary).monospacedDigit()
        }
    }
}

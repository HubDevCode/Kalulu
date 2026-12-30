import SwiftUI

struct LyricsSheet: View {
    @State private var tools = false

    var body: some View {
        SheetPage(title: tr("Lyrics"), detents: [.large]) {
            LyricsView()
                .toolbar {
                    if !K.look.hideControls {
                        ToolbarItem(placement: .primaryAction) { Button(tr("Lyrics settings"), systemImage: "textformat.size") { tools = true } }
                    }
                }
                .sheet(isPresented: $tools) { LyricsTools() }
        }
        // Coperto dal testo, il Canvas si ferma.
        .onAppear { K.nav.lyrics = true }
        .onDisappear { K.nav.lyrics = false }
    }
}

/// Il testo che segue la musica. Che cosa è acceso e a che punto si è lo dice il motore.
struct LyricsView: View {
    @Environment(\.colors) private var colors
    /// Chi scorre col dito guarda dove vuole finché non chiede di tornare.
    @State private var free = false

    var body: some View {
        ZStack {
            if !K.lyrics.verses.isEmpty {
                text
            } else if K.lyrics.searching {
                Waiting(ink: ink)
            } else {
                VStack(spacing: 12) {
                    Image(systemName: "quote.bubble").font(.system(size: 40)).opacity(0.5)
                    Text(K.lyrics.note).font(.system(size: 15)).multilineTextAlignment(.center)
                }
                .foregroundStyle(colors.onSurfaceVariant)
                .padding(24)
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        // Nel lettore il motore lo sa già; nelle anteprime no.
        .onAppear { watch(true) }
        .onDisappear { watch(K.nav.expanded && !K.show.full) }
    }

    private func watch(_ on: Bool) {
        guard K.lyrics.watched != on else { return }
        K.lyrics.watched = on
        K.nav.watching()
    }

    private var ink: Color { K.lyrics.neutral ? colors.onSurface : colors.primaryFixed }
    /// Se il testo va dietro alla musica da solo.
    private var follows: Bool { K.lyrics.synced && K.lyrics.autoScroll && !free }

    private var text: some View {
        let lyrics = K.lyrics
        let still = !follows
        return ScrollViewReader { scroll in
            ScrollView {
                LazyVStack(spacing: 0) {
                    ForEach(lyrics.verses.indices, id: \.self) { i in
                        let lit = lyrics.synced && i < lyrics.lit.count && lyrics.lit[i]
                        VerseView(verse: lyrics.verses[i], lit: lit, away: lit || still ? 0 : away(i), ink: ink)
                            .contentShape(.rect)
                            .onTapGesture { touch(i) }
                            .onLongPressGesture { share(i) }
                    }
                    credits
                }
                .padding(.horizontal, 20)
                .padding(.top, lyrics.synced ? 160 : 40)
                .padding(.bottom, lyrics.synced ? 200 : 60)
            }
            .scrollIndicators(.hidden)
            .mask(LinearGradient(stops: [.init(color: .clear, location: 0), .init(color: .black, location: 0.14), .init(color: .black, location: 0.82), .init(color: .clear, location: 1)], startPoint: .top, endPoint: .bottom))
            .onScrollPhaseChange { _, phase in if phase == .interacting, K.lyrics.synced { free = true } }
            .onAppear { follow(scroll, calm: true) }
            .onChange(of: lyrics.line) { follow(scroll) }
            .onChange(of: free) { follow(scroll) }
            .onChange(of: K.player.song.id) {
                free = false
                scroll.scrollTo(0, anchor: .top)
            }
            .overlay(alignment: .bottom) {
                if free, lyrics.autoScroll, lyrics.synced {
                    WideButton(tr("Auto-scroll"), icon: "arrow.down.to.line") { free = false }.padding(.bottom, 20).transition(.scale.combined(with: .opacity))
                }
            }
            .animation(.snappy, value: free)
        }
    }

    /// Quante righe la separano da quelle che si cantano.
    private func away(_ i: Int) -> Int {
        let (line, last) = (K.lyrics.line, K.lyrics.lastLit)
        return max(1, i < line ? line - i : i - max(line, last))
    }

    private func touch(_ i: Int) {
        guard K.lyrics.synced, K.lyrics.tapToSeek, !K.lyrics.verses[i].gap else { return }
        K.lyrics.seek(i)
        free = false
    }

    /// Tenere premuto apre la condivisione da questa riga.
    private func share(_ i: Int) {
        guard !K.lyrics.verses[i].gap else { return }
        K.lyrics.from = i
        K.nav.dialog = .verses
    }

    private func follow(_ scroll: ScrollViewProxy, calm: Bool = false) {
        guard follows else { return }
        // Prima della prima parola si torna in cima.
        let (line, place) = (max(0, K.lyrics.line), UnitPoint(x: 0.5, y: 0.36))
        if calm { return scroll.scrollTo(line, anchor: place) }
        withAnimation(.spring(duration: 0.7, bounce: 0.12)) { scroll.scrollTo(line, anchor: place) }
    }

    private var credits: some View {
        let place = side(K.lyrics.align)
        return VStack(alignment: place, spacing: 4) {
            if !K.lyrics.writers.isEmpty { Text(tr("Written by:") + " " + K.lyrics.writers) }
            if !K.lyrics.source.isEmpty { Text(trf("Lyrics provided by %@", K.lyrics.source)) }
        }
        .font(.system(size: 14, weight: .medium))
        .foregroundStyle(ink.opacity(0.6))
        .multilineTextAlignment(ragged(place))
        .frame(maxWidth: .infinity, alignment: Alignment(horizontal: place, vertical: .center))
        .padding(.top, 24)
    }
}

/// 0 sinistra, 1 centro, 2 destra.
private func side(_ align: Int) -> HorizontalAlignment { align == 0 ? .leading : align == 1 ? .center : .trailing }

private func ragged(_ place: HorizontalAlignment) -> TextAlignment { place == .leading ? .leading : place == .center ? .center : .trailing }

/// Le righe grigie mentre si cerca il testo.
private struct Waiting: View {
    let ink: Color
    @State private var dim = false

    var body: some View {
        let size = K.lyrics.size * 0.75
        GeometryReader { area in
            VStack(alignment: side(K.lyrics.align), spacing: size * 0.7) {
                ForEach([0.72, 0.54, 0.86, 0.62, 0.78, 0.46], id: \.self) { part in
                    Capsule().fill(ink.opacity(part == 0.72 ? 0.34 : 0.16)).frame(width: area.size.width * part, height: size * 0.8)
                }
            }
            .frame(maxWidth: .infinity, alignment: Alignment(horizontal: side(K.lyrics.align), vertical: .top))
        }
        .padding(24)
        .opacity(dim ? 0.55 : 1)
        .onAppear {
            guard !K.look.minimal else { return }
            withAnimation(.easeInOut(duration: 0.9).repeatForever()) { dim = true }
        }
        .accessibilityElement()
        .accessibilityLabel(tr("Loading"))
    }
}

// MARK: Una riga

private struct VerseView: View {
    let verse: K.Verse
    let lit: Bool
    /// Zero se è accesa o se si scorre a mano: allora è grande come le altre.
    let away: Int
    let ink: Color

    /// Sul telefono i testi sono tre quarti della misura scelta.
    private var size: Double { K.lyrics.size * 0.75 }
    private var dim: Double { K.lyrics.synced ? K.lyrics.dim : 1 }
    private var light: Double { lit || !K.lyrics.synced ? 1 : 0 }
    /// Nei duetti le voci si dividono.
    private var split: Bool { K.lyrics.singerSides && (verse.side == 1 || verse.side == 3) }
    private var place: HorizontalAlignment { side(K.lyrics.singerSides && verse.side != 0 ? verse.side - 1 : K.lyrics.align) }
    private var timed: Bool { !verse.words.isEmpty && K.lyrics.effect != 4 }
    private var spelled: Bool { K.lyrics.romanize && K.lyrics.syllables && verse.syllabled && timed }

    var body: some View {
        if verse.gap {
            Gap(verse: verse, lit: lit, ink: ink)
                .frame(height: lit ? 56 : 0).opacity(lit ? 1 : 0).clipped()
                .animation(.spring(duration: 0.6), value: lit)
        } else {
            words
                .multilineTextAlignment(ragged(place))
                .frame(maxWidth: .infinity, alignment: across)
                .padding(verse.side == 1 ? .trailing : .leading, split ? 32 : 0)
                .padding(.vertical, 14)
                .scaleEffect(scale, anchor: place == .leading ? .leading : place == .center ? .center : .trailing)
                .blur(radius: K.lyrics.blur ? min(8, Double(away) * 1.4) : 0)
                .animation(.timingCurve(0.4, 0, 0.2, 1, duration: 0.75), value: lit)
                .animation(.timingCurve(0.4, 0, 0.2, 1, duration: 0.8), value: away)
                .accessibilityElement()
                .accessibilityLabel(verse.text)
                .accessibilityAddTraits(lit && K.lyrics.synced ? [.isButton, .isSelected] : .isButton)
        }
    }

    private var across: Alignment { Alignment(horizontal: place, vertical: .center) }

    private var words: some View {
        VStack(alignment: place, spacing: 4) {
            if verse.echoFirst { echo }
            if timed {
                Sentence(words: verse.words, size: size, ink: ink, dim: dim, light: light, rtl: verse.rtl, place: place, spelled: spelled)
            } else if !verse.text.isEmpty {
                line(verse.text, size, .bold, dim + (1 - dim) * light)
            }
            if !verse.echoFirst { echo }
            if !verse.romanized.isEmpty, !spelled { line(verse.romanized, size * 0.62, .semibold, dim + (0.8 - dim) * light) }
            if !verse.translation.isEmpty { line(verse.translation, size * 0.62, .semibold, dim * 0.8 + (0.5 - dim * 0.8) * light) }
        }
    }

    private func line(_ text: String, _ size: Double, _ weight: Font.Weight, _ seen: Double) -> some View {
        Text(text).font(.system(size: size, weight: weight)).lineSpacing(size * max(0, K.lyrics.spacing - 1.2)).foregroundStyle(ink).opacity(seen)
    }

    /// Il coro: più piccolo, compare con la riga crescendo un po'.
    @ViewBuilder
    private var echo: some View {
        if !verse.echo.isEmpty, lit || K.lyrics.echoAlways || !K.lyrics.synced {
            Group {
                if timed, !verse.echoWords.isEmpty {
                    Sentence(words: verse.echoWords, size: size * 0.62, ink: ink, dim: dim, light: light, rtl: verse.rtl, place: place, echo: true)
                } else {
                    line(verse.echo, size * 0.62, .bold, dim + (1 - dim) * light)
                }
            }
            .opacity(0.8)
            .transition(.scale(scale: 0.8).combined(with: .opacity))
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
}

/// Il punto del testo, in millisecondi. Il motore lo dice trenta volte al secondo: tra una e l'altra si va avanti da soli.
@MainActor
private final class Voice {
    private var told = -1
    private var heard = Date.now

    func at(_ date: Date) -> Double {
        let now = K.lyrics.now
        if now != told { (told, heard) = (now, .now) }
        guard K.player.playing, !K.player.waiting else { return Double(now) }
        return Double(now) + min(80, max(0, date.timeIntervalSince(heard) * 1000)) * K.sound.speed
    }
}

/// Le parole di una riga, che vanno a capo intere. Fuori dalla riga accesa non segue il tempo e non costa niente.
private struct Sentence: View, Animatable {
    let words: [K.Word]
    let size: Double
    let ink: Color
    let dim: Double
    /// Quanto è accesa, da 0 a 1.
    var light: Double
    let rtl: Bool
    let place: HorizontalAlignment
    var spelled = false
    var echo = false
    @State private var voice = Voice()

    var animatableData: Double {
        get { light }
        set { light = newValue }
    }

    private var live: Bool { light > 0.001 && K.lyrics.synced }

    var body: some View {
        TimelineView(.animation(paused: !live || !K.player.playing)) { clock in
            let now = live ? voice.at(clock.date) : 0
            Flow(alignment: place, spacing: 0, line: 0, rtl: rtl) {
                ForEach(words.indices, id: \.self) { word(words[$0], now) }
            }
        }
    }

    private func word(_ word: K.Word, _ now: Double) -> some View {
        // Le scritture da destra a sinistra mettono in fila al contrario anche le sillabe.
        let parts = rtl ? Array(word.parts.reversed()) : word.parts
        return HStack(spacing: 0) {
            ForEach(parts.indices, id: \.self) { i in
                VStack(spacing: 0) {
                    sung(parts[i], word, now)
                    if spelled {
                        Text(parts[i].roman.isEmpty ? " " : parts[i].roman).font(.system(size: size * 0.42, weight: .semibold)).foregroundStyle(ink).opacity(dim + (0.8 - dim) * light)
                    }
                }
            }
        }
        .fixedSize()
        .padding(.horizontal, word.space ? size * 0.12 : 0)
    }

    private func sung(_ part: K.Syllable, _ word: K.Word, _ now: Double) -> some View {
        Text(part.text)
            .font(.system(size: size, weight: .bold))
            .kerning(-0.5)
            .foregroundStyle(ink)
            .textRenderer(Shine(part: part, word: word, size: size, ink: ink, light: live ? light : 0, dim: K.lyrics.synced ? dim : 1, now: now, effect: K.lyrics.effect, echo: echo, rtl: rtl))
            .frame(height: size * K.lyrics.spacing)
    }
}

/// Disegna una sillaba con la luce che la attraversa. Le formule sono quelle di `Sung` in `lyrics.slint`:
/// 0 Apple, 1 Braccato, 2 espressiva, 3 semplice.
private struct Shine: TextRenderer {
    let part: K.Syllable
    let word: K.Word
    let size: Double
    let ink: Color
    let light, dim, now: Double
    let effect: Int
    let echo, rtl: Bool

    /// Come si muove un pezzo: quanto sale, quanto si allarga, quanto brilla.
    private struct Move {
        var lift = 0.0
        var wide = 1.0
        var tall = 1.0
        var glow = 0.0
    }

    /// Alone e lettere che si alzano escono dal loro posto.
    var displayPadding: EdgeInsets { EdgeInsets(top: size * 0.6, leading: size * 0.6, bottom: size * 0.6, trailing: size * 0.6) }

    private var since: Double { now - Double(word.start) }
    private var length: Double { Double(max(100, word.end - word.start)) }

    func draw(layout: Text.Layout, in context: inout GraphicsContext) {
        guard light > 0.001 else {
            context.opacity = dim
            for line in layout { context.draw(line) }
            return
        }
        for line in layout {
            let box = line.typographicBounds.rect
            if word.held, effect == 0, since > 0 {
                // Le parole tenute, una lettera alla volta.
                var k = 0
                for run in line {
                    for letter in run {
                        paint(context, letter.typographicBounds.rect, box, self.letter(k)) { $0.draw(letter) }
                        k += 1
                    }
                }
            } else {
                paint(context, box, box, whole) { $0.draw(line) }
            }
        }
    }

    /// `box` è il pezzo da muovere, `line` la sillaba intera: la luce passa su quella.
    private func paint(_ context: GraphicsContext, _ box: CGRect, _ line: CGRect, _ move: Move, _ draw: (inout GraphicsContext) -> Void) {
        let dark = effect == 2 ? dim + max(0, 0.62 - dim) * light * done : dim
        let bright = dim + (1 - dim) * light
        // La parte accesa sta sopra a quella spenta: insieme devono arrivare a `bright`.
        let over = dark < 1 ? max(0, (bright - dark) / (1 - dark)) : 0

        var base = context
        base.translateBy(x: box.midX, y: box.midY + move.lift)
        base.scaleBy(x: move.wide, y: move.tall)
        base.translateBy(x: -box.midX, y: -box.midY)
        if move.glow > 0.01 {
            var halo = base
            halo.addFilter(.shadow(color: ink.opacity(min(1, move.glow)), radius: size * 0.3))
            halo.opacity = dark
            draw(&halo)
        } else {
            var shade = base
            shade.opacity = dark
            draw(&shade)
        }

        let band = size * (effect == 1 ? 0.4 : effect == 2 ? 0.45 : effect == 3 ? 0.6 : 1)
        let head = self.head(Double(line.width), band)
        let (from, to) = (head - band * 0.4, head + band * 0.4)
        guard to > 0 else { return }
        var lit = base
        if from < Double(line.width) {
            let (left, right) = (Double(line.minX), Double(line.maxX))
            let start = CGPoint(x: rtl ? right - from : left + from, y: 0)
            let end = CGPoint(x: rtl ? right - to : left + to, y: 0)
            let room = Path(line.insetBy(dx: -size, dy: -size))
            lit.clipToLayer { mask in
                mask.fill(room, with: .linearGradient(Gradient(colors: [.black, .clear]), startPoint: start, endPoint: end))
            }
        }
        lit.opacity = over
        draw(&lit)
    }

    /// Dov'è arrivata la voce. Prima e dopo la sillaba continua ad andare, almeno abbastanza svelta da entrare e uscire.
    private func head(_ width: Double, _ band: Double) -> Double {
        let (start, end) = (Double(part.start), Double(part.end))
        let span = max(100, end - start)
        let pace = max(width / span, band / 400)
        if now < start { return max(-band, (now - start) * pace) }
        if now > end { return width + min(band, (now - end) * pace) }
        return width * (now - start) / span
    }

    private var done: Double { min(1, max(0, since / length)) }

    /// La sillaba si muove tutta insieme.
    private var whole: Move {
        var move = Move()
        let arch = sin(done * Double.pi)
        switch effect {
        case 0:
            if !echo { move.lift = -size * light * 0.05 * (1 - pow(1 - min(1, max(0, since / 1000)), 3)) }
        case 1:
            // Un'onda che sale e torna quasi giù.
            let wave: Double = since <= 0 ? 0 : since < 360 ? 0.05 * smooth(since / 360) : 0.05 - 0.03 * smooth((since - 360) / 540)
            if !echo { move.lift = -size * light * wave }
            if !echo, length > 1500 {
                move.wide = 1 + 0.05 * arch * light
                move.tall = move.wide
                move.glow = 0.5 * glow(since / (length * 1.2)) * light
            }
        case 2:
            // Un colpetto quando la parola comincia.
            let kick: Double = since <= 0 || since >= 750 ? 0 : since < 125 ? since / 125 : 1 - (since - 125) / 625
            let nudge: Double = done <= 0 || done >= 1 ? 0 : 0.038 * arch * exp(-3 * done)
            move.wide = 1 + (nudge + 0.025 * kick) * light
            move.tall = 1 + (nudge + 0.015 * kick) * light
            if !echo { move.glow = 0.6 * min(1, max(0, (length - 1000) / 1500)) * arch * light }
        default: break
        }
        return move
    }

    /// Le lettere tenute si alzano, si allargano e si illuminano una dopo l'altra.
    private func letter(_ k: Int) -> Move {
        let (long, count) = (length / 1000, Double(max(1, word.count)))
        let response = min(3, long)
        let hold = 2 * long / count
        let t = since / 1000 - Double(part.first + k + 1) * min(long / count * 0.4, 0.4)
        let up = settle(t, response)
        let pulse = up * (1 - settle(t - hold, response)) * min(1, max(0, long - 1)) * light
        var move = Move()
        move.lift = -size * (0.05 * up * light + 0.035 * pulse)
        move.wide = 1 + 0.1 * pulse
        move.tall = move.wide
        move.glow = 0.9 * min(1, max(0, (long - 1) / 0.5)) * glow(t / (hold + 2 * response)) * light
        return move
    }

    /// Una molla che arriva senza superare, in secondi.
    private func settle(_ t: Double, _ response: Double) -> Double {
        let turn = 2 * Double.pi * t / response
        return t <= 0 ? 0 : 1 - (1 + turn) * exp(-turn)
    }

    /// Sale svelto e cala piano.
    private func glow(_ p: Double) -> Double {
        if p <= 0 || p >= 1 { return 0 }
        if p < 0.15 { return 0.8 * p / 0.15 }
        if p < 0.3 { return 0.8 + 0.2 * (p - 0.15) / 0.15 }
        return p < 0.6 ? 1 - 0.7 * (p - 0.3) / 0.3 : 0.3 * (1 - (p - 0.6) / 0.4)
    }

    private func smooth(_ p: Double) -> Double {
        let p = min(1, max(0, p))
        return p * p * (3 - 2 * p)
    }
}

/// La pausa strumentale: un anello che si riempie.
private struct Gap: View {
    let verse: K.Verse
    let lit: Bool
    let ink: Color
    @State private var voice = Voice()

    var body: some View {
        TimelineView(.animation(paused: !lit || !K.player.playing)) { clock in
            let (start, end) = (Double(verse.start), Double(verse.end))
            let done = lit ? min(1, max(0, (voice.at(clock.date) - start) / max(1, end - start))) : 1
            ZStack {
                Circle().stroke(ink.opacity(0.4), lineWidth: 4)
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
    /// Da destra a sinistra.
    var rtl = false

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
            for (i, size) in rtl ? row.items.reversed() : row.items {
                subviews[i].place(at: CGPoint(x: x, y: y + (row.height - size.height) / 2), proposal: ProposedViewSize(size))
                x += size.width + spacing
            }
            y += row.height + line
        }
    }
}

// MARK: Gli strumenti

/// Traduzione, pronuncia, grandezza, anticipo, animazione.
struct LyricsTools: View {
    @Environment(\.colors) private var colors
    @Environment(\.dismiss) private var dismiss
    @Environment(Nav.self) private var nav

    var body: some View {
        SheetPage(title: tr("Lyrics settings")) {
            Form {
                Section {
                    Toggle(isOn: Binding { K.lyrics.translate } set: { K.lyrics.translate = $0; K.lyrics.helpChanged() }) {
                        HStack {
                            Label(tr("Translate"), systemImage: "globe")
                            if K.lyrics.translating { ProgressView() }
                        }
                    }
                    Toggle(tr("Pronunciation"), systemImage: "character.phonetic", isOn: Binding { K.lyrics.romanize } set: { K.lyrics.romanize = $0; K.lyrics.helpChanged() })
                    Stepper(value: Binding { K.lyrics.size } set: { K.lyrics.size = $0; K.lyrics.styleChanged() }, in: 24...60, step: 2) {
                        row(tr("Size"), "textformat.size", "\(Int(K.lyrics.size.rounded()))")
                    }
                    if K.lyrics.synced {
                        Stepper { row(tr("Offset"), "timer", offset) } onIncrement: { K.lyrics.shift(250) } onDecrement: { K.lyrics.shift(-250) }
                    }
                }
                .glassRow(colors)
                if !K.look.minimal {
                    Section(tr("Word animation")) {
                        Picker(tr("Word animation"), selection: Binding { K.lyrics.effect } set: { K.lyrics.effect = $0; K.lyrics.styleChanged() }) {
                            ForEach(Array(["Apple", tr("Tight"), tr("Expressive"), tr("Simple"), tr("None")].enumerated()), id: \.offset) { Text($0.element).tag($0.offset) }
                        }
                        .pickerStyle(.inline)
                        .labelsHidden()
                    }
                    .glassRow(colors)
                }
                Section {
                    Button(tr("Search again"), systemImage: "magnifyingglass") { K.lyrics.refresh(); dismiss() }
                    Button(tr("Share"), systemImage: "square.and.arrow.up") {
                        K.lyrics.from = max(0, K.lyrics.line)
                        dismiss()
                        K.nav.dialog = .verses
                    }
                    .disabled(K.lyrics.verses.isEmpty)
                    Button(tr("All lyrics settings"), systemImage: "gearshape") { nav.open(.prefs("lyrics")) }
                }
                .glassRow(colors)
            }
        }
    }

    private var offset: String { String(format: "%+.2f s", Double(K.lyrics.offset) / 1000) }

    private func row(_ title: String, _ icon: String, _ value: String) -> some View {
        HStack {
            Label(title, systemImage: icon)
            Spacer()
            Text(value).foregroundStyle(colors.primary).monospacedDigit()
        }
    }
}

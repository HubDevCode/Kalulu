import SwiftUI

/// La cartolina o il filmato da mandare: li disegna il motore, qui si sceglie come.
struct ShareSheet: View {
    /// Si parte da una riga del testo che si sta ascoltando.
    let words: Bool

    /// Come in `Poster.group`: 0 frase, 1 stile, 2 posizione, 3 pezzo, 4 colori, 5 testo, 6 che cosa c'è, 7 firma.
    private var groups: [Choice<Int>] {
        let names = [tr("Phrase"), tr("Style"), tr("Position"), tr("Clip"), tr("Colors"), tr("Text"), tr("What's on it"), tr("Signature")]
        let hasWords = !K.poster.verses.isEmpty || K.poster.finding
        return names.indices.filter { ($0 != 0 || hasWords) && ($0 != 3 || K.poster.moving) }.map { Choice($0, names[$0]) }
    }

    var body: some View {
        SheetPage(title: words ? tr("Share lyrics") : tr("Share"), detents: [.large]) {
            GeometryReader { area in
                VStack(spacing: 12) {
                    if K.poster.hasVideo, !K.poster.fixed { MovingPicker() }
                    Stage(height: max(160, area.size.height * 0.4))
                    keys
                    if K.poster.sending || K.poster.fixed {
                        ScrollView { SendGroup().padding(16) }
                    } else {
                        Chips(options: groups, chosen: Binding { K.poster.group } set: { K.poster.group = $0 }).fixedSize(horizontal: false, vertical: true)
                        group
                    }
                }
                .frame(width: area.size.width)
            }
        }
        .onAppear { if words { K.poster.openWords() } }
        // Se intanto se n'è aperta un'altra, il motore è già passato a quella.
        .onDisappear { if K.nav.dialog != .share, K.nav.dialog != .verses { K.poster.closed() } }
    }

    private var keys: some View {
        HStack(spacing: 10) {
            WideButton(K.poster.moving ? tr("Save video") : tr("Save"), icon: "arrow.down.circle", fills: true) { K.poster.save() }.disabled(K.poster.making)
            if !K.poster.fixed {
                let sending = K.poster.sending
                WideButton(sending ? tr("Customize") : tr("Share"), icon: sending ? "slider.horizontal.3" : "square.and.arrow.up", main: !sending, fills: true) {
                    withAnimation(.snappy) { K.poster.sending = !sending }
                }
            }
        }
        .padding(.horizontal, 16)
    }

    @ViewBuilder private var group: some View {
        if K.poster.group == 0 {
            PhraseGroup()
        } else {
            ScrollView {
                VStack(alignment: .leading, spacing: 16) {
                    switch K.poster.group {
                    case 2: PlaceGroup()
                    case 3: ClipGroup()
                    case 4: ColorGroup()
                    case 5: TextGroup()
                    case 6: ShowGroup()
                    case 7: SignGroup()
                    default: StyleGroup()
                    }
                }
                .padding(16)
                .frame(maxWidth: .infinity, alignment: .leading)
            }
            .id(K.poster.group)
        }
    }
}

// MARK: L'anteprima

private struct MovingPicker: View {
    var body: some View {
        Picker(tr("Format"), selection: Binding { K.poster.moving } set: { choose($0) }) {
            Text(tr("Image")).tag(false)
            Text(tr("Video")).tag(true)
        }
        .pickerStyle(.segmented)
        .padding(.horizontal, 16)
    }

    private func choose(_ moving: Bool) {
        K.poster.moving = moving
        K.poster.sending = false
        // Il pezzo di brano c'è solo nei filmati.
        if K.poster.group == 3 { K.poster.group = 1 }
        K.poster.changed()
    }
}

/// Quanto è larga una cartolina rispetto a quanto è alta.
@MainActor private var ratio: Double {
    switch K.poster.style.format {
    case 0: 1
    case 2: 0.8
    default: 0.5625
    }
}

/// La cartolina viva: un tocco sceglie un pezzo, il dito lo sposta.
private struct Stage: View {
    let height: Double
    @Environment(\.colors) private var colors
    @GestureState private var down = false
    @State private var grabbed = false
    @State private var going = false

    private var free: Bool { !K.poster.fixed && !K.poster.sending && !K.poster.making }

    var body: some View {
        let size = CGSize(width: height * ratio, height: height)
        ZStack(alignment: .topLeading) {
            colors.containerHighest
            PictureView(picture: K.poster.preview).frame(width: size.width, height: size.height)
            if K.poster.middleX { colors.primary.frame(width: 1).frame(maxWidth: .infinity) }
            if K.poster.middleY { colors.primary.frame(height: 1).frame(maxHeight: .infinity) }
            if K.poster.held >= 0, free { outline(size) }
        }
        .frame(width: size.width, height: size.height)
        .overlay { if K.poster.busy, !K.poster.making { LoadingShape() } }
        .overlay { if K.poster.making { making } }
        .clipShape(.rect(cornerRadius: Radius.medium))
        .contentShape(.rect)
        .gesture(drag(size), isEnabled: free)
        // Anche quando iOS interrompe il gesto.
        .onChange(of: down) {
            guard !down, grabbed else { return }
            K.poster.drop()
            (grabbed, going) = (false, false)
        }
        .animation(.snappy, value: K.poster.style.format)
        // I pezzi si spostano anche dalla sezione Posizione.
        .accessibilityHidden(!K.poster.making)
    }

    private func drag(_ size: CGSize) -> some Gesture {
        DragGesture(minimumDistance: 0)
            .updating($down) { _, down, _ in down = true }
            .onChanged { move in
                if !grabbed {
                    grabbed = true
                    K.poster.grab(move.startLocation.x / size.width, move.startLocation.y / size.height)
                }
                let (x, y) = (move.translation.width, move.translation.height)
                guard going || abs(x) + abs(y) > 7 else { return }
                going = true
                K.poster.pull(x / size.width, y / size.height)
            }
    }

    /// La cornice del pezzo che si sta regolando.
    private func outline(_ size: CGSize) -> some View {
        RoundedRectangle(cornerRadius: 8)
            .stroke(colors.primary, lineWidth: 2)
            .frame(width: size.width * K.poster.heldW + 10, height: size.height * K.poster.heldH + 10)
            .offset(x: size.width * K.poster.heldX - 5, y: size.height * K.poster.heldY - 5)
    }

    private var making: some View {
        let part = min(1, max(0, K.poster.part))
        return VStack(spacing: 12) {
            Text("\(Int((part * 100).rounded()))%").font(.system(size: 28, weight: .heavy).monospacedDigit())
            ProgressView(value: part).tint(.white)
            WideButton(tr("Cancel"), icon: "xmark") { K.poster.stop() }
        }
        .foregroundStyle(.white)
        .padding(14)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(.black.opacity(0.7))
    }
}

// MARK: Pezzi comuni

/// Una scelta della cartolina: cambiarla la fa ridisegnare.
@MainActor private func choice<T>(_ path: WritableKeyPath<K.PosterStyle, T>) -> Binding<T> {
    Binding { K.poster.style[keyPath: path] } set: {
        K.poster.style[keyPath: path] = $0
        K.poster.changed()
    }
}

private struct Title: View {
    let text: String
    @Environment(\.colors) private var colors

    init(_ text: String) { self.text = text }

    var body: some View {
        Text(text).font(.system(size: 15, weight: .semibold)).foregroundStyle(colors.onSurface).accessibilityAddTraits(.isHeader)
    }
}

/// Le scelte di un elenco del motore, fino ai bordi della finestra.
private struct Options: View {
    var title = ""
    let names: [String]
    @Binding var chosen: Int

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            if !title.isEmpty { Title(title) }
            Chips(options: names.indices.map { Choice($0, names[$0]) }, chosen: $chosen).padding(.horizontal, -16)
        }
    }
}

private struct Amount: View {
    let name: String
    /// Com'è scritto il valore; se manca, in percentuale.
    var shown: ((Double) -> String)?
    let range: ClosedRange<Double>
    let value: Double
    let moved: (Double) -> Void
    @Environment(\.colors) private var colors
    /// Mentre si trascina vale il dito, non l'eco del motore.
    @State private var live: Double?

    var body: some View {
        let now = min(range.upperBound, max(range.lowerBound, live ?? value))
        let text = shown?(now) ?? "\(Int((now * 100).rounded()))%"
        VStack(spacing: 4) {
            HStack {
                Title(name)
                Spacer()
                Text(text).font(.system(size: 15, weight: .bold).monospacedDigit()).foregroundStyle(colors.primary)
            }
            Slider(value: Binding { now } set: { live = $0; moved($0) }, in: range, onEditingChanged: { if !$0 { live = nil } })
                .accessibilityLabel(name)
                .accessibilityValue(text)
        }
    }
}

private struct Switches: View {
    let rows: [(name: String, on: Binding<Bool>)]
    @Environment(\.colors) private var colors

    var body: some View {
        VStack(spacing: 14) {
            ForEach(rows.indices, id: \.self) { i in
                Toggle(rows[i].name, isOn: rows[i].on).foregroundStyle(colors.onSurface)
            }
        }
    }
}

// MARK: La frase

/// Quali righe: spostarle e averne di più o di meno.
private struct LinesBar: View {
    var body: some View {
        let (from, count) = (K.poster.from, K.poster.count)
        HStack(spacing: 8) {
            RoundButton(tr("Previous line"), icon: "chevron.up", size: 40) { set(from - 1, count) }.disabled(from <= 0)
            RoundButton(tr("Next line"), icon: "chevron.down", size: 40) { set(from + 1, count) }.disabled(from + count >= K.poster.verses.count)
            Title(count == 1 ? tr("1 line") : "\(count) " + tr("lines")).frame(maxWidth: .infinity)
            RoundButton(tr("Fewer lines"), icon: "minus", size: 40) { set(from, count - 1) }.disabled(count <= 1)
            RoundButton(tr("More lines"), icon: "plus", size: 40) { set(from, count + 1) }.disabled(count >= PhraseGroup.most)
        }
    }

    private func set(_ from: Int, _ count: Int) { PhraseGroup.set(from, count) }
}

private struct PhraseGroup: View {
    static let most = 10
    @Environment(\.colors) private var colors

    static func set(_ from: Int, _ count: Int) {
        (K.poster.from, K.poster.count) = (from, count)
        K.poster.changed()
    }

    var body: some View {
        let verses = K.poster.verses
        if verses.isEmpty {
            VStack { Text(K.poster.finding ? tr("Looking for lyrics…") : tr("No lyrics for this song")).foregroundStyle(colors.onSurfaceVariant).padding(24) }
                .frame(maxHeight: .infinity, alignment: .top)
        } else {
            LinesBar().padding(.horizontal, 16)
            ScrollViewReader { scroll in
                ScrollView {
                    VStack(spacing: 14) {
                        if K.poster.moving { film }
                        LazyVStack(spacing: 0) {
                            ForEach(verses.indices, id: \.self) { verse(verses[$0], $0) }
                        }
                        .clipShape(.rect(cornerRadius: Radius.medium))
                    }
                    .padding(.horizontal, 16)
                    .padding(.bottom, 16)
                }
                .onChange(of: K.poster.from) { withAnimation { scroll.scrollTo(K.poster.from) } }
                .task(id: verses.count) { scroll.scrollTo(K.poster.from, anchor: .center) }
            }
        }
    }

    @ViewBuilder private var film: some View {
        Options(names: K.poster.effects, chosen: choice(\.effect))
        Switches(rows: [
            (tr("Only the chosen lines"), Binding { K.poster.only } set: { K.poster.only = $0; K.poster.changed() }),
            (tr("As long as the phrase"), Binding { K.poster.fit } set: { K.poster.fit = $0; K.poster.changed() }),
        ])
    }

    private func verse(_ text: String, _ i: Int) -> some View {
        let on = i >= K.poster.from && i < K.poster.from + K.poster.count
        return Button { pick(i) } label: {
            Text(text)
                .font(.system(size: 15, weight: on ? .bold : .medium))
                .foregroundStyle(on ? colors.onPrimary : colors.onSurface)
                .lineLimit(1)
                .padding(.horizontal, 16)
                .frame(maxWidth: .infinity, minHeight: 44, alignment: .leading)
                .background(on ? colors.primary : colors.containerHighest.opacity(0.7))
                .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(on ? .isSelected : [])
    }

    /// Le righe accanto si aggiungono, quelle ai bordi si tolgono, le altre ricominciano da lì.
    private func pick(_ i: Int) {
        let (from, count) = (K.poster.from, K.poster.count)
        if i == from - 1, count < Self.most { Self.set(i, count + 1) }
        else if i == from + count, count < Self.most { Self.set(from, count + 1) }
        else if i == from, count > 1 { Self.set(from + 1, count - 1) }
        else if i == from + count - 1, count > 1 { Self.set(from, count - 1) }
        else { Self.set(i, 1) }
    }
}

// MARK: Le altre sezioni

private struct StyleGroup: View {
    @Environment(\.colors) private var colors

    var body: some View {
        let families = K.poster.moving ? K.poster.films : K.poster.pages
        ForEach(families, id: \.name) { family in
            Title(family.name)
            ScrollView(.horizontal) {
                HStack(alignment: .top, spacing: 10) {
                    ForEach(family.kinds, id: \.index) { sample($0) }
                }
                .padding(.horizontal, 16)
            }
            .scrollIndicators(.hidden)
            .padding(.horizontal, -16)
        }
        if K.poster.moving, !K.poster.note.isEmpty { Text(K.poster.note).font(.footnote).foregroundStyle(colors.onSurfaceVariant) }
        Options(title: tr("Format"), names: K.poster.formats, chosen: choice(\.format))
        if K.poster.kind.back {
            if K.poster.moving {
                Options(title: tr("Background"), names: K.poster.filmBacks, chosen: choice(\.filmBack))
            } else {
                Options(title: tr("Background"), names: K.poster.backs, chosen: choice(\.back))
            }
        }
    }

    /// Uno stile in piccolo, disegnato con le scelte di adesso.
    private func sample(_ kind: K.PosterKind) -> some View {
        let path: WritableKeyPath<K.PosterStyle, Int> = K.poster.moving ? \.film : \.layout
        let on = K.poster.style[keyPath: path] == kind.index
        let width = 128 * ratio
        return Button { choice(path).wrappedValue = kind.index } label: {
            VStack(spacing: 6) {
                PictureView(picture: kind.picture)
                    .frame(width: width, height: 128)
                    .background(colors.containerHighest)
                    .clipShape(.rect(cornerRadius: on ? 17 : 11))
                    .padding(3)
                    .background(on ? colors.primary : .clear, in: .rect(cornerRadius: on ? 20 : 14))
                Text(kind.name).font(.system(size: 12, weight: on ? .bold : .medium)).foregroundStyle(on ? colors.primary : colors.onSurfaceVariant).lineLimit(2).multilineTextAlignment(.center)
            }
            .frame(width: max(88, width + 6))
        }
        .buttonStyle(.plain)
        .disabled(!kind.ready)
        .opacity(kind.ready ? 1 : 0.38)
        .accessibilityAddTraits(on ? .isSelected : [])
    }
}

/// Dove sta ogni pezzo: lo si trascina nell'anteprima, o si tocca uno dei nove posti pronti.
private struct PlaceGroup: View {
    @Environment(\.colors) private var colors

    var body: some View {
        Text(tr("Drag the pieces right in the preview, or pick one here.")).font(.footnote).foregroundStyle(colors.onSurfaceVariant)
        Options(names: K.poster.pieces, chosen: Binding { K.poster.held } set: { K.poster.hold($0) })
        if K.poster.held >= 0 {
            HStack(spacing: 18) {
                spots
                VStack(spacing: 12) {
                    Amount(name: tr("Size"), range: K.poster.heldFrom...max(K.poster.heldFrom + 0.01, K.poster.heldTo), value: K.poster.heldSize) { K.poster.resize($0) }
                    WideButton(tr("Put it back"), icon: "arrow.counterclockwise", fills: true) { K.poster.putBack(false) }
                }
            }
        }
        if !K.poster.moving, K.poster.kind.sized {
            Amount(name: tr("Overall size"), range: 0.6...1.1, value: K.poster.style.size) { choice(\.size).wrappedValue = $0 }
        }
        WideButton(tr("Everything as in the style"), icon: "arrow.counterclockwise") {
            K.poster.hold(-1)
            K.poster.putBack(true)
        }
    }

    private var spots: some View {
        let names = [
            tr("Top left"), tr("Top center"), tr("Top right"), tr("Left"), tr("Center"), tr("Right"),
            tr("Bottom left"), tr("Bottom center"), tr("Bottom right"),
        ]
        return VStack(spacing: 0) {
            ForEach(0..<3, id: \.self) { line in
                HStack(spacing: 0) {
                    ForEach(0..<3, id: \.self) { column in
                        Button { K.poster.put(Double(column) / 2, Double(line) / 2) } label: {
                            Circle().fill(colors.onSurfaceVariant).frame(width: 14, height: 14).frame(width: 44, height: 44).contentShape(.rect)
                        }
                        .buttonStyle(.plain)
                        .accessibilityLabel(names[line * 3 + column])
                    }
                }
            }
        }
        .background(colors.containerHighest.opacity(0.7), in: .rect(cornerRadius: Radius.medium))
    }
}

/// Il tratto della canzone che si sente nel filmato.
private struct ClipGroup: View {
    private var last: Double { max(0, K.poster.length - K.poster.style.seconds) }

    var body: some View {
        Amount(name: tr("Starts at"), shown: { clock($0) }, range: 0...max(1, last), value: K.poster.start) { go($0) }
        HStack(spacing: 8) {
            RoundButton(tr("One second earlier"), icon: "minus") { go(K.poster.start - 1) }
            RoundButton(tr("One second later"), icon: "plus") { go(K.poster.start + 1) }
            if K.poster.here { WideButton(tr("From where I'm listening"), icon: "headphones", fills: true) { K.poster.fromHere() } }
        }
        Amount(name: tr("Duration"), shown: { "\(Int($0.rounded())) " + tr("seconds") }, range: 5...60, value: K.poster.style.seconds) {
            K.poster.fit = false
            K.poster.style.seconds = $0.rounded()
            go(K.poster.start)
        }
        Amount(name: tr("Motion"), range: 0...1.6, value: K.poster.style.strength) { choice(\.strength).wrappedValue = $0 }
        Switches(rows: [(tr("High definition (takes longer)"), choice(\.sharp))])
    }

    private func go(_ to: Double) {
        K.poster.start = min(last, max(0, to))
        K.poster.changed()
    }
}

private struct ColorGroup: View {
    var body: some View {
        Options(title: tr("Tone"), names: K.poster.moods, chosen: choice(\.mood))
        Swatches(title: tr("Palette"), auto: tr("Cover"), colors: K.poster.seeds, chosen: choice(\.seed))
        Swatches(title: tr("Background"), colors: K.poster.swatches, chosen: choice(\.backColor))
        Swatches(title: tr("Text"), colors: K.poster.swatches, chosen: choice(\.ink))
        Swatches(title: tr("Secondary"), colors: K.poster.swatches, chosen: choice(\.second))
    }
}

/// I colori pronti, quello automatico e uno qualunque. Vuoto vale automatico, gli altri sono «rrggbb».
private struct Swatches: View {
    let title: String
    var auto = "Auto"
    let colors: [K.Swatch]
    @Binding var chosen: String
    @Environment(\.colors) private var palette

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Title(title)
            ScrollView(.horizontal) {
                HStack(spacing: 10) {
                    let free = chosen.isEmpty
                    Button { chosen = "" } label: {
                        Text(auto).font(.system(size: 14, weight: .semibold)).foregroundStyle(free ? palette.onPrimary : palette.onSurface)
                            .padding(.horizontal, 16).frame(height: 40)
                            .background(free ? palette.primary : palette.containerHighest, in: .capsule)
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel(title + tr(": automatic"))
                    .accessibilityAddTraits(free ? .isSelected : [])
                    ColorPicker(title, selection: custom, supportsOpacity: false).labelsHidden()
                    ForEach(colors, id: \.code) { one in
                        let on = one.code == chosen
                        Button { chosen = one.code } label: {
                            Circle().fill(Color(hex: one.ink)).frame(width: 40, height: 40)
                                .overlay { Circle().stroke(on ? palette.primary : palette.outlineVariant, lineWidth: on ? 4 : 1) }
                        }
                        .buttonStyle(.plain)
                        .accessibilityLabel(title + ": " + one.code)
                        .accessibilityAddTraits(on ? .isSelected : [])
                    }
                }
                .padding(.horizontal, 16)
                .padding(.vertical, 3)
            }
            .scrollIndicators(.hidden)
            .padding(.horizontal, -16)
        }
    }

    private var custom: Binding<Color> {
        Binding { Color(hex: UInt32(chosen, radix: 16) ?? 0xFFFFFF) } set: { color in
            var (r, g, b): (CGFloat, CGFloat, CGFloat) = (0, 0, 0)
            UIColor(color).getRed(&r, green: &g, blue: &b, alpha: nil)
            // Uno schermo a colori vivi può andare oltre 1.
            let parts = [r, g, b].map { Int((min(1, max(0, $0)) * 255).rounded()) }
            chosen = String(format: "%02x%02x%02x", parts[0], parts[1], parts[2])
        }
    }
}

private struct TextGroup: View {
    var body: some View {
        Options(title: tr("Typeface"), names: K.poster.fonts, chosen: choice(\.font))
        if K.poster.kind.align { Options(title: tr("Alignment"), names: [tr("Left"), tr("Center"), tr("Right")], chosen: choice(\.align)) }
        Amount(name: tr("Text size"), range: 0.5...1.6, value: K.poster.style.text) { choice(\.text).wrappedValue = $0 }
    }
}

private struct ShowGroup: View {
    var body: some View { Switches(rows: rows) }

    private var rows: [(name: String, on: Binding<Bool>)] {
        var rows: [(name: String, on: Binding<Bool>)] = []
        if !K.poster.verses.isEmpty, K.poster.kind.words { rows.append((tr("Phrase"), choice(\.words))) }
        if K.poster.kind.cover { rows.append((tr("Cover"), choice(\.cover))) }
        rows.append((tr("Title"), choice(\.title)))
        rows.append((tr("Artist"), choice(\.artist)))
        if K.poster.length > 0 { rows.append((tr("Song bar"), choice(\.bar))) }
        if !K.poster.address.isEmpty { rows.append((tr("Scannable code to listen"), choice(\.code))) }
        return rows
    }
}

private struct SignGroup: View {
    @Environment(\.colors) private var colors

    var body: some View {
        let style = K.poster.style
        Switches(rows: [(tr("Kalulu wordmark"), choice(\.logo)), (tr("App icon"), choice(\.icon))])
        if style.icon {
            ScrollView(.horizontal) {
                HStack(spacing: 8) {
                    let icons = K.poster.icons
                    ForEach(icons.indices, id: \.self) { i in icon(icons[i], i, on: i == style.iconName) }
                }
                .padding(.horizontal, 16)
            }
            .scrollIndicators(.hidden)
            .padding(.horizontal, -16)
        }
        if style.logo || style.icon {
            Options(title: tr("Where"), names: K.poster.places, chosen: choice(\.place))
            Amount(name: tr("Size"), range: 0.6...1.8, value: style.mark) { choice(\.mark).wrappedValue = $0 }
        }
    }

    private func icon(_ picture: Picture, _ i: Int, on: Bool) -> some View {
        Button { choice(\.iconName).wrappedValue = i } label: {
            PictureView(picture: picture, mode: .fit)
                .frame(width: 52, height: 52)
                .padding(4)
                .background(on ? colors.primary : .clear, in: .rect(cornerRadius: 18))
        }
        .buttonStyle(.plain)
        .accessibilityLabel(tr("Icon") + " \(i + 1)")
        .accessibilityAddTraits(on ? .isSelected : [])
    }
}

// MARK: Mandarla

private struct SendGroup: View {
    @Environment(\.colors) private var colors

    private struct Goal {
        let name, logo: String
        let tint: UInt32
        /// Il marchio è già un cerchio pieno col segno ritagliato.
        var whole = false
    }

    /// Nell'ordine di `Poster.send`.
    private static let goals = [
        Goal(name: "Instagram", logo: "instagram", tint: 0xD62976), Goal(name: "WhatsApp", logo: "whatsapp", tint: 0x25D366),
        Goal(name: "Telegram", logo: "telegram", tint: 0x26A5E4, whole: true), Goal(name: "X", logo: "x", tint: 0x000000),
        Goal(name: "Facebook", logo: "facebook", tint: 0x0866FF, whole: true), Goal(name: "Threads", logo: "threads", tint: 0x000000),
        Goal(name: "Reddit", logo: "reddit", tint: 0xFF4500, whole: true),
    ]

    var body: some View {
        let poster = K.poster
        VStack(alignment: .leading, spacing: 16) {
            if poster.fixed {
                Options(names: [tr("Square"), tr("Story")], chosen: choice(\.format))
            } else if !poster.verses.isEmpty {
                LinesBar()
            }
            WideButton(tr("Choose the app"), icon: "square.and.arrow.up", main: true, fills: true) { poster.toPhone() }.disabled(poster.making)
            if !poster.moving, !poster.fixed { goals }
            if !poster.moving { WideButton(tr("Copy image"), icon: "photo", fills: true) { poster.copyImage() } }
            if !poster.verses.isEmpty { WideButton(tr("Copy lyrics"), icon: "quote.bubble", fills: true) { poster.copyText() } }
            if !poster.address.isEmpty { WideButton(tr("Copy link"), icon: "link", fills: true) { poster.copyLink() } }
        }
    }

    private var goals: some View {
        ScrollView(.horizontal) {
            HStack(spacing: 14) {
                goal(tr("Story"), { choice(\.format).wrappedValue = 1; K.poster.story() }) { symbol("iphone", 0x962FBF) }
                ForEach(Self.goals.indices, id: \.self) { i in
                    let one = Self.goals[i]
                    goal(one.name, { K.poster.send(i) }) { mark(one) }
                }
                goal(tr("Email"), { K.poster.send(Self.goals.count) }) { symbol("envelope.fill", 0x5F6368) }
            }
            .padding(.horizontal, 16)
        }
        .scrollIndicators(.hidden)
        .padding(.horizontal, -16)
    }

    private func goal<Disc: View>(_ name: String, _ action: @escaping () -> Void, @ViewBuilder _ disc: () -> Disc) -> some View {
        Button(action: action) {
            VStack(spacing: 6) {
                disc().frame(width: 50, height: 50).clipShape(.circle)
                Text(name).font(.system(size: 12)).foregroundStyle(colors.onSurfaceVariant)
            }
        }
        .buttonStyle(.plain)
    }

    private func symbol(_ icon: String, _ tint: UInt32) -> some View {
        Color(hex: tint).overlay { Image(systemName: icon).font(.system(size: 22)).foregroundStyle(.white) }
    }

    private func mark(_ one: Goal) -> some View {
        let tint = Color(hex: one.tint)
        let side: CGFloat = one.whole ? 50 : 26
        return (one.whole ? Color.white : tint).overlay {
            Image("logo-" + one.logo).renderingMode(.template).resizable().scaledToFit().foregroundStyle(one.whole ? tint : .white).frame(width: side, height: side)
        }
    }
}

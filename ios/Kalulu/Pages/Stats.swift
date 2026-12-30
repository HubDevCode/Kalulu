import SwiftUI

struct StatsPage: View {
    @Environment(\.colors) private var colors
    @Environment(Nav.self) private var nav
    @State private var top = 0
    private var stats: K.Stats { K.stats }

    var body: some View {
        ScrollView {
            VStack(spacing: 18) {
                RecapCard()
                Group {
                    Picker(tr("Period"), selection: Binding { stats.period } set: { stats.period = $0; stats.load() }) {
                        Text(tr("7 days")).tag(0)
                        Text(tr("Month")).tag(1)
                        Text(tr("Year")).tag(2)
                        Text(tr("All")).tag(3)
                    }
                    .pickerStyle(.segmented)
                    if stats.canLastfm {
                        Toggle(stats.loading ? tr("Reading from Last.fm…") : tr("Count Last.fm plays too"), isOn: Binding { stats.withLastfm } set: { stats.withLastfm = $0; stats.load() })
                            .font(.system(size: 14))
                            .foregroundStyle(colors.onSurfaceVariant)
                    }
                    LazyVGrid(columns: [GridItem(spacing: 10), GridItem()], spacing: 10) {
                        number(tr("of music"), stats.time, "clock.fill", colors.primaryContainer, colors.onPrimaryContainer)
                        number(stats.plays == "1" ? tr("play") : tr("plays"), stats.plays, "play.fill", colors.secondaryContainer, colors.onSecondaryContainer)
                        number(tr("longest streak"), stats.streak, "flame.fill", colors.tertiaryContainer, colors.onTertiaryContainer)
                        number(tr("favorite hour"), stats.favouriteHour, "moon.fill", colors.containerHigh, colors.onSurface)
                    }
                    chart(tr("Day by day")) {
                        Bars(values: stats.days).frame(height: 110)
                        ends([stats.firstDay, stats.lastDay])
                    }
                    chart(tr("Your habits")) {
                        Habits(days: stats.habits)
                        Text(tr("One column per week, Monday to Sunday")).font(.system(size: 12)).foregroundStyle(colors.onSurfaceVariant)
                    }
                    chart(tr("Hours of the day")) {
                        Bars(values: stats.hours).frame(height: 90)
                        ends(["0", "6", "12", "18", "23"])
                    }
                    Picker(tr("Most played"), selection: $top.animation(.snappy)) {
                        Text(tr("Songs")).tag(0)
                        Text(tr("Artists")).tag(1)
                        Text(tr("Albums")).tag(2)
                    }
                    .pickerStyle(.segmented)
                    switch top {
                    case 0: ranking(stats.songs, .song)
                    case 1: ranking(stats.artists, .artist)
                    default: ranking(stats.albums, .album)
                    }
                }
                .padding(.horizontal, 16)
            }
            .padding(.vertical, 16)
        }
        .page(colors)
        .refreshable { await reloadPage() }
        .navigationTitle(tr("Your listening"))
        .onAppear {
            nav.arrived(.stats)
            stats.load()
        }
    }

    private func number(_ title: String, _ value: String, _ icon: String, _ back: Color, _ ink: Color) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            Image(systemName: icon).font(.system(size: 18)).opacity(0.8).accessibilityHidden(true)
            Text(value).font(.system(size: 24, weight: .heavy)).minimumScaleFactor(0.6).lineLimit(1).contentTransition(.numericText()).animation(.snappy, value: value)
            Text(title).font(.system(size: 13)).opacity(0.8)
        }
        .foregroundStyle(ink)
        .padding(16)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(back, in: .rect(cornerRadius: Radius.panel))
        .accessibilityElement(children: .combine)
    }

    private func chart(_ title: String, @ViewBuilder _ content: () -> some View) -> some View {
        Panel {
            VStack(alignment: .leading, spacing: 12) {
                Text(title).font(.system(size: 16, weight: .semibold)).foregroundStyle(colors.onSurface).accessibilityAddTraits(.isHeader)
                content()
            }
        }
    }

    /// Le scritte sotto a un grafico, da un capo all'altro.
    private func ends(_ all: [String]) -> some View {
        HStack {
            ForEach(all.indices, id: \.self) { i in
                if i > 0 { Spacer() }
                Text(all[i])
            }
        }
        .font(.system(size: 11))
        .foregroundStyle(colors.onSurfaceVariant)
    }

    @ViewBuilder
    private func ranking(_ all: [K.Ranked], _ kind: Kind) -> some View {
        if all.isEmpty {
            if stats.loading { LoadingShape().padding(24) } else { Text(tr("Nothing in this period yet")).foregroundStyle(colors.onSurfaceVariant).padding(24) }
        }
        LazyVStack(spacing: 3) {
            ForEach(all.indices, id: \.self) { i in
                let song = Song(all[i].song, kind)
                if song.id.isEmpty { place(i, all[i], song) } else { place(i, all[i], song).press(song) { nav.tap(song) } }
            }
        }
    }

    private func place(_ i: Int, _ one: K.Ranked, _ song: Song) -> some View {
        HStack(spacing: 12) {
            Text("\(i + 1)").font(.system(size: 18, weight: .heavy)).foregroundStyle(i < 3 ? colors.primary : colors.onSurfaceVariant).frame(minWidth: 22)
            Artwork(song: song, size: 48)
            VStack(alignment: .leading, spacing: 5) {
                Text(song.title).font(.system(size: 15, weight: .semibold)).foregroundStyle(colors.onSurface).lineLimit(1)
                GeometryReader { area in Capsule().fill(colors.primary).frame(width: area.size.width * min(1, max(0, one.part))) }.frame(height: 5)
            }
            Text(one.note).font(.system(size: 12)).foregroundStyle(colors.onSurfaceVariant)
        }
        .padding(10)
        .background(colors.container, in: .rect(cornerRadius: Radius.small))
    }
}

/// Le colonne di un grafico, da 0 a 1. Possono essere centinaia: si disegnano in un colpo solo.
private struct Bars: View {
    let values: [Double]
    @Environment(\.colors) private var colors

    var body: some View {
        Canvas { context, size in
            let step = Double(size.width) / Double(max(1, values.count))
            let wide = max(1, step - (step > 6 ? 3 : 1))
            for (i, value) in values.enumerated() {
                let tall = max(3, Double(size.height) * value)
                let bar = CGRect(x: Double(i) * step, y: Double(size.height) - tall, width: wide, height: tall)
                let ink = value >= 0.999 ? colors.primary : colors.primary.opacity(0.35 + value * 0.4)
                context.fill(Path(roundedRect: bar, cornerRadius: min(wide / 2, 6)), with: .color(ink))
            }
        }
        .accessibilityHidden(true)
    }
}

/// La mappa delle abitudini: una colonna per settimana, da lunedì. Meno di zero è fuori dal periodo.
private struct Habits: View {
    let days: [Double]
    @Environment(\.colors) private var colors

    var body: some View {
        let weeks = max(1, (days.count + 6) / 7)
        Canvas { context, size in
            let step = Double(size.width) / Double(weeks)
            let side = step * 0.84
            for (i, value) in days.enumerated() where value >= 0 {
                let box = CGRect(x: Double(i / 7) * step, y: Double(i % 7) * step, width: side, height: side)
                let ink = value == 0 ? colors.containerHighest : colors.primary.opacity(0.25 + 0.75 * value)
                context.fill(Path(roundedRect: box, cornerRadius: side * 0.28), with: .color(ink))
            }
        }
        .aspectRatio(CGFloat(weeks) / 7, contentMode: .fit)
        .frame(maxWidth: CGFloat(weeks) * 22)
        .accessibilityHidden(true)
    }
}

/// L'invito al racconto dell'anno, nella home e tra gli ascolti. Ha già i suoi margini di lato.
struct RecapCard: View {
    /// Nella home si può togliere.
    var removable = false
    @Environment(\.colors) private var colors

    var body: some View {
        let recap = K.recap
        ZStack(alignment: .leading) {
            Text(verbatim: "\(recap.year)").font(.system(size: 110, weight: .black)).foregroundStyle(colors.onPrimaryContainer.opacity(0.1))
                .fixedSize().frame(maxWidth: .infinity, alignment: .trailing).offset(x: 20, y: 24)
            Group {
                if recap.covers.isEmpty {
                    Bunny(ink: colors.onPrimaryContainer, still: true).frame(width: 110).offset(y: 24)
                } else {
                    HStack(spacing: -26) {
                        if recap.covers.count > 1 { Cover(song: Song(recap.covers[1]), side: 84).frame(width: 84, height: 84).clipShape(Cookie(sides: 4, depth: 0.1)).offset(y: -22) }
                        Cover(song: Song(recap.covers[0]), side: 116).frame(width: 116, height: 116).clipShape(Cookie(sides: 12, depth: 0.035)).offset(y: 16)
                    }
                }
            }
            .frame(maxWidth: .infinity, alignment: .trailing)
            .padding(.trailing, 10)
            VStack(alignment: .leading, spacing: 4) {
                Text(verbatim: "Kalulu Wrapped").font(.system(size: 13, weight: .medium)).opacity(0.8)
                Text(tr("Your") + " \(recap.year) " + tr("in music")).font(.system(size: 21, weight: .heavy)).frame(maxWidth: 160, alignment: .leading)
                WideButton(recap.loading ? tr("One moment…") : tr("Watch"), icon: recap.loading ? "hourglass" : "play.fill", main: true) { recap.start() }.padding(.top, 6)
            }
            .foregroundStyle(colors.onPrimaryContainer)
            .padding(18)
        }
        .frame(height: 156)
        .background(colors.primaryContainer)
        .clipShape(.rect(cornerRadius: Radius.large))
        .contentShape(.rect)
        .onTapGesture { recap.start() }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(tr("Open your year in review"))
        .accessibilityValue(recap.teaser)
        .accessibilityAddTraits(.isButton)
        .accessibilityAction { recap.start() }
        .overlay(alignment: .topTrailing) {
            if removable { RoundButton(tr("Remove from home"), icon: "xmark", size: 32) { withAnimation(.snappy) { recap.dismiss() } }.padding(10) }
        }
        .padding(.horizontal, 16)
    }
}

/// Il racconto dell'anno. La scena la disegna il motore, le scritte sono testi veri sopra di lei.
struct StoryPage: View {
    private enum Lane { case none, side, down }

    @Environment(\.scenePhase) private var phase
    @GestureState private var touched = false
    @State private var lane = Lane.none
    @State private var since: Date?
    /// Da dove il dito ha preso la sua strada, e dov'era al passo prima.
    @State private var origin = CGSize.zero
    @State private var before = 0.0
    /// Quanto l'ha tirato giù il dito.
    @State private var pulled = 0.0
    private var recap: K.Recap { K.recap }
    /// Con una finestra sopra si aspetta.
    private var stopped: Bool { K.nav.dialog != .none }
    private var ink: Color { Color(hex: recap.ink) }

    var body: some View {
        GeometryReader { area in
            let edges = area.safeAreaInsets
            let wide = Double(area.size.width + edges.leading + edges.trailing)
            let tall = Double(area.size.height + edges.top + edges.bottom)
            let away = min(1, max(0, pulled / max(tall, 1)))
            ZStack(alignment: .topLeading) {
                Color.black.opacity(1 - away)
                ZStack(alignment: .topLeading) {
                    scene(wide, tall)
                    commands(edges)
                }
                .frame(width: wide, height: tall)
                .background(.black)
                .clipShape(.rect(cornerRadius: away > 0 ? 32 : 0))
                .scaleEffect(1 - away * 0.16)
                .offset(y: pulled)
            }
            .frame(width: wide, height: tall)
            .contentShape(.rect)
            .gesture(finger)
            .offset(x: -edges.leading, y: -edges.top)
            .onChange(of: [wide, tall, Double(edges.top) + 66, Double(edges.bottom) + 76], initial: true) { _, room in
                recap.room(room[0], room[1], room[2], room[3])
            }
        }
        .presentationBackground(.clear)
        .persistentSystemOverlays(.hidden)
        .accessibilityAction(.escape, close)
        .onAppear { recap.whole = true }
        .onChange(of: pulled <= 0) { _, whole in recap.whole = whole }
        // Tenuto premuto si ferma; mentre il dito trascina no.
        .onChange(of: touched && lane == .none || stopped) { _, held in recap.hold(held) }
        .onChange(of: phase) { if phase == .active { recap.hold(stopped) } }
        .onChange(of: touched) { if !touched { letGo() } }
    }

    private func scene(_ wide: Double, _ tall: Double) -> some View {
        ZStack(alignment: .topLeading) {
            PictureView(picture: recap.scene).frame(width: wide, height: tall).clipped()
            ForEach(recap.lines.indices, id: \.self) { StoryText(line: recap.lines[$0]) }
        }
        .frame(width: wide, height: tall, alignment: .topLeading)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(recap.spoken)
        .accessibilityAddTraits(.isButton)
        .accessibilityAction { recap.step(1) }
        .accessibilityAction(named: tr("Back")) { recap.step(-1) }
        .accessibilityActions {
            if recap.asking { ForEach(0..<4, id: \.self) { i in Button("\(i + 1)") { recap.pick(i) } } }
        }
    }

    private func commands(_ edges: EdgeInsets) -> some View {
        VStack(alignment: .trailing, spacing: 0) {
            StoryBars(count: recap.count, at: recap.at, progress: recap.progress, ink: ink).padding(.bottom, 8)
            HStack(spacing: 8) {
                knob(recap.music ? tr("Sound off") : tr("Sound on"), recap.music ? "speaker.wave.2.fill" : "speaker.slash.fill") {
                    recap.music.toggle()
                    recap.turned()
                }
                knob(tr("Close"), "xmark", action: close)
            }
            Spacer()
            Button { recap.share() } label: {
                Label(tr("Share"), systemImage: "square.and.arrow.up")
                    .font(.system(size: 15, weight: .bold))
                    .foregroundStyle(Color(hex: recap.onPaper))
                    .padding(.horizontal, 20)
                    .frame(height: 48)
                    .background(Color(hex: recap.paper), in: .capsule)
            }
            .buttonStyle(.plain)
        }
        .padding(.top, edges.top + 10)
        .padding(.bottom, edges.bottom + 16)
        .padding(.leading, edges.leading + 16)
        .padding(.trailing, edges.trailing + 16)
    }

    private func knob(_ label: String, _ icon: String, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Image(systemName: icon).font(.system(size: 17, weight: .semibold)).foregroundStyle(ink).frame(width: 44, height: 44).background(ink.opacity(0.14), in: .circle)
        }
        .buttonStyle(.plain)
        .accessibilityLabel(label)
    }

    private func close() {
        recap.open = false
        recap.turned()
    }

    // MARK: Il dito

    private var finger: some Gesture {
        DragGesture(minimumDistance: 0)
            .updating($touched) { _, on, _ in on = true }
            .onChanged { move in
                if since == nil { since = move.time }
                let (x, y) = (move.translation.width, move.translation.height)
                if lane == .none {
                    guard max(abs(x), abs(y)) > 10 else { return }
                    if abs(x) > abs(y) { lane = .side } else if y > 0 { lane = .down } else { return }
                    origin = move.translation
                }
                let by = Double(x - origin.width)
                if lane == .side {
                    recap.drag(by, Double(y - origin.height), by - before)
                    before = by
                } else {
                    pulled = max(0, Double(y - origin.height))
                }
            }
            .onEnded { move in
                let by = Double(move.translation.width - origin.width)
                let moved = max(abs(move.translation.width), abs(move.translation.height))
                let quick = move.time.timeIntervalSince(since ?? move.time) < 0.35
                let was = lane
                (lane, since, before, origin) = (.none, nil, 0, .zero)
                switch was {
                case .none: if quick, moved <= 10 { recap.tap(Double(move.location.x), Double(move.location.y)) }
                case .side:
                    recap.release()
                    // La carta col dito si gira, non si cambia.
                    if !recap.twirl, abs(by) > 70 || abs(move.velocity.width) > 300 { recap.step(by < 0 ? 1 : -1) }
                case .down:
                    if pulled > 140 || move.velocity.height > 300 { close() } else { withAnimation(.smooth(duration: 0.35)) { pulled = 0 } }
                }
            }
    }

    /// Il dito può averlo preso il sistema: allora la fine del gesto non arriva e si rimette tutto a posto qui.
    private func letGo() {
        Task {
            try? await Task.sleep(for: .milliseconds(60))
            guard !touched, since != nil else { return }
            if lane == .side { recap.release() }
            (lane, since, before, origin) = (.none, nil, 0, .zero)
            withAnimation(.smooth(duration: 0.35)) { pulled = 0 }
        }
    }
}

/// Una riga del racconto, dove e come la vuole il motore.
private struct StoryText: View {
    let line: K.StoryLine

    var body: some View {
        let side: Alignment = line.align == 0 ? .leading : line.align == 1 ? .center : .trailing
        let anchor: UnitPoint = line.align == 0 ? .leading : line.align == 1 ? .center : .trailing
        Text(line.text)
            .font(.system(size: line.size, weight: weight))
            .foregroundStyle(Color(hex: line.ink).opacity(Double(line.ink >> 24) / 255))
            .lineLimit(1)
            // Il motore ha misurato con un altro carattere.
            .minimumScaleFactor(0.5)
            .frame(width: max(0, line.w), height: line.size * 1.2, alignment: side)
            .scaleEffect(line.scale, anchor: anchor)
            .offset(x: line.x, y: line.y)
    }

    private var weight: Font.Weight {
        switch line.weight {
        case ..<450: .regular
        case ..<550: .medium
        case ..<650: .semibold
        case ..<750: .bold
        case ..<850: .heavy
        default: .black
        }
    }
}

/// Le barrette in cima: quella in corso è più lunga e si riempie.
private struct StoryBars: View {
    let count: Int
    let at: Int
    let progress: Double
    let ink: Color

    var body: some View {
        GeometryReader { area in
            let gap = count > 12 ? 3.0 : 5.0
            let one = max(0, (Double(area.size.width) - Double(max(0, count - 1)) * gap) / (Double(count) + 1.6))
            HStack(alignment: .top, spacing: gap) {
                ForEach(0..<max(0, count), id: \.self) { i in
                    let wide = i == at ? one * 2.6 : one
                    let part = i < at ? 1 : i == at ? min(1, max(0, progress)) : 0
                    Capsule().fill(ink.opacity(0.28))
                        .overlay(alignment: .leading) { Rectangle().fill(ink).frame(width: wide * part) }
                        .clipShape(.capsule)
                        .frame(width: wide, height: i == at ? 6 : 4)
                }
            }
            .animation(.smooth(duration: 0.35), value: at)
        }
        .frame(height: 6)
        .accessibilityHidden(true)
    }
}

import SwiftUI

/// Il testo che si affaccia dal fondo del lettore, attaccato al bordo: si tocca o si tira su, e la stessa lastra di vetro
/// cresce fino a tutto schermo seguendo il dito. È aperto quando lo dice `K.nav.lyrics`.
struct LyricsDrawer: View {
    /// Quanto ne spunta da chiuso, compreso il posto della barra di sistema.
    let peek: CGFloat
    @GestureState(resetTransaction: Transaction(animation: LyricsDrawer.move)) private var pull: Double?

    private static let move = Animation.spring(duration: 0.42, bounce: 0.08)

    var body: some View {
        let open = K.nav.lyrics
        GeometryReader { area in
            let tall = max(peek, area.size.height - 12)
            let trip = max(1, tall - peek)
            LyricsCard(shown: pull ?? (open ? 1 : 0), open: open, room: area.size, tall: tall, peek: peek, drag: drag(open, trip))
        }
        .ignoresSafeArea(edges: .bottom)
        .animation(Self.move, value: open)
    }

    private func drag(_ open: Bool, _ trip: CGFloat) -> some Gesture {
        let from: Double = open ? 1 : 0
        // Sullo schermo e non sulla lastra, che si muove col dito.
        return DragGesture(minimumDistance: 8, coordinateSpace: .global)
            .updating($pull) { move, pull, change in
                change.animation = nil
                pull = min(1, max(0, from - Double(move.translation.height / trip)))
            }
            .onEnded { move in
                let speed = move.velocity.height
                let at = from - Double(move.translation.height / trip)
                let up = abs(speed) > 400 ? speed < 0 : at > (open ? 0.65 : 0.25)
                if K.nav.lyrics != up { K.nav.lyrics = up }
            }
    }
}

private struct LyricsCard<Pull: Gesture>: View, Animatable {
    /// Da 0, la striscia, a 1, tutto il testo.
    var shown: Double
    let open: Bool
    let room: CGSize
    let tall, peek: CGFloat
    let drag: Pull
    @Environment(\.colors) private var colors

    var animatableData: Double {
        get { shown }
        set { shown = newValue }
    }

    var body: some View {
        let part = min(1, max(0, shown))
        ZStack(alignment: .top) {
            if part > 0.001 {
                Color.black.opacity(part * 0.5).ignoresSafeArea()
                    .onTapGesture { K.nav.lyrics = false }
                    .allowsHitTesting(open)
                    .accessibilityHidden(true)
            }
            ZStack(alignment: .top) {
                // Chi si sta trascinando non deve sparire: il gesto finirebbe con lui.
                if open || part > 0.001 { full.opacity(min(1, max(0, part * 3 - 0.4))) }
                LyricsStrip()
                    .frame(height: peek, alignment: .top)
                    .contentShape(.rect)
                    .onTapGesture { K.nav.lyrics = true }
                    .gesture(drag)
                    .opacity(max(0, 1 - part * 3))
                    .allowsHitTesting(!open)
                    .accessibilityHidden(open)
            }
            .frame(width: room.width, height: tall, alignment: .top)
            // Un tocco a vuoto sulla lastra non arriva a ciò che ha dietro.
            .background { Color.clear.contentShape(.rect).onTapGesture {}.accessibilityHidden(true) }
            .background { back(part) }
            .offset(y: room.height - peek - (tall - peek) * CGFloat(shown))
        }
        .frame(width: room.width, height: room.height, alignment: .top)
    }

    /// Sporge ai lati e sotto: così del vetro si vede solo il bordo in alto, e la lastra è tutt'uno con lo schermo.
    private func back(_ part: Double) -> some View {
        let tint = colors.secondaryContainer.mix(with: colors.container, by: part).opacity(0.8 + 0.12 * part)
        return Color.clear
            .glass(tint, touch: false, in: .rect(topLeadingRadius: Radius.sheet, topTrailingRadius: Radius.sheet))
            .padding(.horizontal, -2)
            .padding(.bottom, -80)
    }

    private var full: some View {
        VStack(spacing: 0) {
            ZStack {
                Capsule().fill(colors.onSurfaceVariant.opacity(0.5)).frame(width: 36, height: 5).frame(maxHeight: .infinity, alignment: .top).padding(.top, 6)
                HStack {
                    RoundButton(tr("Close"), icon: "xmark") { K.nav.lyrics = false }
                    Spacer()
                    if !K.look.hideControls { LyricsKey() }
                }
                .padding(.horizontal, 16)
                .padding(.top, 10)
                Text(tr("Lyrics")).font(.system(size: 17, weight: .semibold)).foregroundStyle(colors.onSurface).padding(.top, 10).accessibilityAddTraits(.isHeader)
            }
            .frame(height: 68)
            .contentShape(.rect)
            .gesture(drag)
            LyricsView(pulls: true)
        }
        .allowsHitTesting(open)
        .accessibilityElement(children: .contain)
        .accessibilityAddTraits(open ? .isModal : [])
        .accessibilityAction(.escape) { K.nav.lyrics = false }
    }
}

private struct LyricsKey: View {
    @Environment(Nav.self) private var nav

    var body: some View { RoundButton(tr("Lyrics settings"), icon: "textformat.size") { nav.sheet = .lyricsTools } }
}

/// Ciò che si legge da chiuso: la riga che si canta.
private struct LyricsStrip: View {
    @Environment(\.colors) private var colors

    var body: some View {
        let place = K.lyrics.align == 0 ? Alignment.leading : K.lyrics.align == 1 ? .center : .trailing
        let line = Sung.strip
        VStack(spacing: 0) {
            Capsule().fill(colors.onSecondaryContainer.opacity(0.4)).frame(width: 32, height: 4).padding(.top, 8)
            if K.look.lyricsLabel { Text(tr("Lyrics")).font(.system(size: 14, weight: .semibold)).opacity(0.75).frame(maxWidth: .infinity, alignment: place).padding(.top, 7) }
            Text(line).font(.system(size: 18, weight: .bold)).lineLimit(1).minimumScaleFactor(0.65).contentTransition(.opacity).frame(maxWidth: .infinity, alignment: place).padding(.top, K.look.lyricsLabel ? 4 : 11)
        }
        .animation(.easeInOut(duration: 0.25), value: line)
        .foregroundStyle(colors.onSecondaryContainer)
        .padding(.horizontal, 24)
        .accessibilityElement()
        .accessibilityLabel(tr("Lyrics"))
        .accessibilityValue(line)
        .accessibilityAddTraits(.isButton)
    }
}

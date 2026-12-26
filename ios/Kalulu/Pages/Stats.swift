import SwiftUI

struct StatsPage: View {
    @Environment(\.colors) private var colors
    @Environment(Player.self) private var player
    @State private var period = 1
    @State private var top = 0
    @State private var data: Listening?

    var body: some View {
        ScrollView {
            VStack(spacing: 18) {
                Picker(tr("Period"), selection: $period.animation(.snappy)) {
                    Text(tr("7 days")).tag(0)
                    Text(tr("Month")).tag(1)
                    Text(tr("Year")).tag(2)
                    Text(tr("Ever")).tag(3)
                }
                .pickerStyle(.segmented)
                if let data {
                    LazyVGrid(columns: [GridItem(spacing: 10), GridItem()], spacing: 10) {
                        number(tr("Time listened"), data.time, "clock.fill", colors.primaryContainer, colors.onPrimaryContainer)
                        number(tr("Plays"), data.plays, "play.fill", colors.secondaryContainer, colors.onSecondaryContainer)
                        number(tr("Longest session"), data.streak, "flame.fill", colors.tertiaryContainer, colors.onTertiaryContainer)
                        number(tr("Favorite hour"), data.hour, "moon.fill", colors.containerHigh, colors.onSurface)
                    }
                    chart(tr("Day by day")) { bars(data.days, tall: 110) }
                    chart(tr("Your habits")) { habits(data.habits) }
                    chart(tr("Hour by hour")) {
                        bars(data.hours, tall: 90)
                        HStack { ForEach([0, 6, 12, 18, 23], id: \.self) { h in Text("\(h)"); if h < 23 { Spacer() } } }.font(.system(size: 11)).foregroundStyle(colors.onSurfaceVariant)
                    }
                    Picker(tr("Most played"), selection: $top.animation(.snappy)) {
                        Text(tr("Songs")).tag(0)
                        Text(tr("Artists")).tag(1)
                        Text(tr("Albums")).tag(2)
                    }
                    .pickerStyle(.segmented)
                    ranking([data.songs, data.artists, data.albums][top])
                } else {
                    LoadingShape().padding(.top, 80)
                }
            }
            .padding(16)
        }
        .page(colors)
        .navigationTitle(tr("Your listening"))
        .task(id: period) {
            let new = await player.engine.listening(period: period)
            withAnimation(.spring(duration: 0.5)) { data = new }
        }
    }

    private func number(_ title: String, _ value: String, _ icon: String, _ back: Color, _ ink: Color) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            Image(systemName: icon).font(.system(size: 18)).opacity(0.8)
            Text(value).font(.system(size: 24, weight: .heavy)).minimumScaleFactor(0.6).lineLimit(1).contentTransition(.numericText())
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
                Text(title).font(.system(size: 16, weight: .semibold)).foregroundStyle(colors.onSurface)
                content()
            }
        }
    }

    private func bars(_ values: [Double], tall: CGFloat) -> some View {
        let most = values.max() ?? 1
        return HStack(alignment: .bottom, spacing: 3) {
            ForEach(values.indices, id: \.self) { i in
                Capsule().fill(values[i] == most ? colors.primary : colors.primary.opacity(0.45)).frame(height: max(4, tall * values[i] / most))
            }
        }
        .frame(height: tall, alignment: .bottom)
        .accessibilityHidden(true)
    }

    private func habits(_ days: [[Double]]) -> some View {
        VStack(spacing: 3) {
            ForEach(days.indices, id: \.self) { d in
                HStack(spacing: 3) {
                    Text(Calendar.current.veryShortStandaloneWeekdaySymbols[(d + 1) % 7]).font(.system(size: 10)).foregroundStyle(colors.onSurfaceVariant).frame(width: 14)
                    ForEach(days[d].indices, id: \.self) { h in
                        RoundedRectangle(cornerRadius: 3).fill(colors.primary.opacity(0.08 + 0.92 * days[d][h])).aspectRatio(1, contentMode: .fit)
                    }
                }
            }
        }
        .accessibilityHidden(true)
    }

    private func ranking(_ all: [Ranked]) -> some View {
        VStack(spacing: 3) {
            ForEach(Array(all.enumerated()), id: \.element.id) { i, one in
                HStack(spacing: 12) {
                    Text("\(i + 1)").font(.system(size: 18, weight: .heavy)).foregroundStyle(colors.primary).frame(width: 22)
                    Artwork(song: one.song, size: 48)
                    VStack(alignment: .leading, spacing: 5) {
                        Text(one.song.title).font(.system(size: 15, weight: .semibold)).foregroundStyle(colors.onSurface).lineLimit(1)
                        GeometryReader { area in Capsule().fill(colors.primary).frame(width: area.size.width * one.part) }.frame(height: 5)
                    }
                    Text(one.note).font(.system(size: 12)).foregroundStyle(colors.onSurfaceVariant)
                }
                .padding(10)
                .background(colors.container, in: .rect(cornerRadius: Radius.small))
            }
        }
    }
}

/// Il racconto dell'anno, una scena alla volta come le storie.
struct StoryPage: View {
    @Environment(\.dismiss) private var dismiss
    @Environment(Player.self) private var player
    @State private var at = 0
    @State private var data: Listening?
    @State private var since = Date.now
    private static let pace = 5.0

    var body: some View {
        let song = DemoEngine.songs[at % DemoEngine.songs.count]
        let colors = Palette(seed: song.tint, light: false, black: false, style: 0)
        ZStack {
            LinearGradient(colors: [colors.primaryContainer, colors.surface], startPoint: .topLeading, endPoint: .bottom).ignoresSafeArea()
            if let data { scene(data, colors).id(at).transition(.asymmetric(insertion: .scale(scale: 0.85).combined(with: .opacity), removal: .opacity)).padding(28) }
            HStack(spacing: 0) {
                Color.clear.contentShape(.rect).onTapGesture { step(-1) }.accessibilityLabel(tr("Back")).accessibilityAddTraits(.isButton)
                Color.clear.contentShape(.rect).onTapGesture { step(1) }.accessibilityLabel(tr("Next")).accessibilityAddTraits(.isButton)
            }
        }
        .overlay(alignment: .top) {
            VStack(spacing: 12) {
                TimelineView(.animation) { clock in
                    HStack(spacing: 4) {
                        ForEach(0..<5) { i in
                            let part = i < at ? 1 : i > at ? 0 : min(1, clock.date.timeIntervalSince(since) / Self.pace)
                            GeometryReader { area in
                                Capsule().fill(.white.opacity(0.25))
                                Capsule().fill(.white).frame(width: area.size.width * part)
                            }
                            .frame(height: 3)
                        }
                    }
                }
                HStack {
                    Image("logo").renderingMode(.template).resizable().scaledToFit().frame(height: 16).foregroundStyle(.white)
                    Spacer()
                    RoundButton(tr("Close"), icon: "xmark", size: 38) { dismiss() }
                }
            }
            .padding(16)
        }
        .environment(\.colors, colors)
        .environment(\.colorScheme, .dark)
        .task { data = await player.engine.listening(period: 2) }
        .task(id: at) {
            since = .now
            try? await Task.sleep(for: .seconds(Self.pace))
            if !Task.isCancelled { step(1) }
        }
    }

    private func step(_ by: Int) {
        if at + by > 4 { return dismiss() }
        withAnimation(.spring(duration: 0.5)) { at = max(0, at + by) }
    }

    @ViewBuilder
    private func scene(_ data: Listening, _ colors: Palette) -> some View {
        VStack(spacing: 18) {
            switch at {
            case 0:
                Bunny(phase: 1, loud: 0.5, ink: colors.primary).frame(width: 280)
                big(tr("Your 2026 in music"), 44)
            case 1:
                small(tr("You listened for"))
                big(data.time, 56)
                small(trf("%@ plays", data.plays))
            case 2:
                small(tr("Your song of the year"))
                if let song = data.songs.first?.song {
                    Cover(song: song).frame(width: 230, height: 230).clipShape(Cookie(sides: 12, depth: 0.035))
                    big(song.title, 36)
                    small(song.artist)
                }
            case 3:
                small(tr("Your artists"))
                ForEach(data.artists) { one in
                    HStack(spacing: 14) {
                        Artwork(song: one.song, size: 56)
                        Text(one.song.title).font(.system(size: 22, weight: .bold)).foregroundStyle(.white)
                        Spacer()
                    }
                }
            default:
                small(tr("Your favorite hour"))
                big(data.hour, 72)
                small(tr("See you next year"))
            }
        }
        .multilineTextAlignment(.center)
    }

    private func big(_ text: String, _ size: CGFloat) -> some View { Text(text).font(.system(size: size, weight: .black)).foregroundStyle(.white).minimumScaleFactor(0.5) }
    private func small(_ text: String) -> some View { Text(text).font(.system(size: 18, weight: .semibold)).foregroundStyle(.white.opacity(0.8)) }
}

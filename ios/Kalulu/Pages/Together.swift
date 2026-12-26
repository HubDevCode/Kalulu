import SwiftUI

struct TogetherPage: View {
    @Environment(\.colors) private var colors
    @Environment(Player.self) private var player
    @Environment(Nav.self) private var nav
    @Environment(Prefs.self) private var prefs
    @State private var joining = false
    @State private var code = ""
    @State private var busy = false
    /// Il codice della stanza in cui si è.
    @State private var room: String?
    @State private var people: [Person] = []
    @State private var waiting: [Person] = []
    @State private var wishes: [Wish] = []
    @FocusState private var writing: Bool

    private var name: String { prefs.text("nickname", "Alba") }

    var body: some View {
        ScrollView {
            VStack(spacing: 18) { if let room { inside(room) } else { entry } }.padding(16)
        }
        .background(alignment: .top) { LinearGradient(colors: [colors.glow, colors.surface], startPoint: .top, endPoint: .bottom).frame(height: 360).ignoresSafeArea() }
        .page(colors)
        .navigationTitle(room == nil ? tr("Listen together") : tr("Room"))
        .toolbarTitleDisplayMode(.inline)
        .toolbar { ToolbarItem(placement: .topBarTrailing) { Button(tr("Settings"), systemImage: "gearshape") { nav.open(.prefs("s:together")) } } }
        .animation(.spring(duration: 0.45), value: room)
        .animation(.spring(duration: 0.45), value: joining)
    }

    @ViewBuilder
    private var entry: some View {
        HStack(spacing: 14) {
            VStack(alignment: .leading, spacing: 8) {
                Text(verbatim: "Listen\nTogether").font(.system(size: 34, weight: .heavy)).foregroundStyle(colors.onSurface)
                Text(tr("Listen to music with your friends in real time.")).foregroundStyle(colors.onSurfaceVariant)
            }
            Spacer(minLength: 0)
            Image(systemName: "person.2.fill").font(.system(size: 30)).foregroundStyle(colors.onPrimaryContainer).frame(width: 88, height: 88).background(colors.primaryContainer, in: ArtistShape(id: "account"))
        }
        Picker(tr("Host or join"), selection: $joining) {
            Text(tr("Host")).tag(false)
            Text(tr("Join")).tag(true)
        }
        .pickerStyle(.segmented)
        .controlSize(.large)
        VStack(alignment: .leading, spacing: 6) {
            Text(joining ? tr("Enter the room code") : tr("Host a room")).font(.system(size: 26, weight: .heavy)).foregroundStyle(colors.onSurface)
            Text(joining ? tr("Ask your friend for the 8-character code.") : tr("Start the session and share the code. Your friends will hear what you play, live.")).foregroundStyle(colors.onSurfaceVariant)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        Panel {
            HStack(spacing: 12) {
                Letter(name: name)
                VStack(alignment: .leading) {
                    Text(name).font(.system(size: 16, weight: .semibold)).foregroundStyle(colors.onSurface)
                    Text(tr("Username")).font(.caption).foregroundStyle(colors.onSurfaceVariant)
                }
                Spacer()
                WideButton(tr("Edit"), icon: "pencil") { nav.sheet = .nickname }
            }
        }
        if joining { cells }
        WideButton(joining ? tr("Join a room") : tr("Create a room"), icon: joining ? "arrow.right" : "plus", main: true, fills: true, action: enter).disabled(busy || joining && code.count < 8)
        if busy {
            HStack(spacing: 10) {
                LoadingShape(size: 30)
                Text(tr("Connecting…")).foregroundStyle(colors.onSurfaceVariant)
            }
        }
    }

    /// Otto caselle: si scrive in un campo invisibile sopra di loro.
    private var cells: some View {
        let letters = Array(code)
        return HStack(spacing: 6) {
            ForEach(0..<8) { i in
                Text(i < letters.count ? String(letters[i]) : "")
                    .font(.system(size: 24, weight: .bold, design: .monospaced))
                    .foregroundStyle(colors.onSurface)
                    .frame(maxWidth: .infinity, minHeight: 56)
                    .background(colors.container, in: .rect(cornerRadius: 14))
                    .overlay { RoundedRectangle(cornerRadius: 14).stroke(writing && i == min(letters.count, 7) ? colors.primary : colors.outlineVariant, lineWidth: writing && i == min(letters.count, 7) ? 2 : 1) }
            }
        }
        .overlay {
            TextField(tr("Room code"), text: $code)
                .textInputAutocapitalization(.characters)
                .autocorrectionDisabled()
                .keyboardType(.asciiCapable)
                .focused($writing)
                .opacity(0.02)
                .onChange(of: code) { code = String(code.uppercased().filter { $0.isASCII && ($0.isLetter || $0.isNumber) }.prefix(8)) }
        }
        .onTapGesture { writing = true }
    }

    private func enter() {
        (busy, writing) = (true, false)
        Task {
            try? await Task.sleep(for: .seconds(1))
            busy = false
            people = [Person(id: 0, name: name, host: !joining, me: true), Person(id: 1, name: "Leo", host: joining), Person(id: 2, name: "Nadir", online: false)]
            waiting = joining ? [] : [Person(id: 3, name: "Vera")]
            wishes = joining ? [] : [Wish(id: 0, song: DemoEngine.songs[2], from: "Leo")]
            room = joining ? code : "K4LU7X2B"
        }
    }

    @ViewBuilder
    private func inside(_ room: String) -> some View {
        let link = URL(string: "https://metrolist.cc/listen?code=\(room.lowercased())")
        Panel(padding: 20) {
            VStack(spacing: 10) {
                Text(tr("Room code")).font(.footnote).foregroundStyle(colors.onSurfaceVariant)
                Text(verbatim: "\(room.prefix(4)) \(room.suffix(4))").font(.system(size: 32, weight: .bold, design: .monospaced)).foregroundStyle(colors.primary)
                GlassEffectContainer(spacing: 8) {
                    HStack(spacing: 8) {
                        WideButton(tr("Copy code"), icon: "doc.on.doc") { UIPasteboard.general.string = room; nav.say(tr("Code copied")) }
                        if let link { ShareLink(item: link) { Image(systemName: "square.and.arrow.up").foregroundStyle(colors.onSurface).frame(width: 46, height: 46) }.glass(in: Circle()) }
                    }
                }
            }
            .frame(maxWidth: .infinity)
        }
        VStack(alignment: .leading, spacing: 8) {
            Text(tr("Participants")).font(.system(size: 16, weight: .semibold)).foregroundStyle(colors.onSurface)
            Panel {
                HStack(alignment: .top, spacing: 18) {
                    ForEach(people) { one in
                        Menu {
                            if !one.me {
                                if people.first(where: \.me)?.host == true {
                                    Button(tr("Hand over control"), systemImage: "crown") { withAnimation { people = people.map { var p = $0; p.host = p.id == one.id; return p } } }
                                    Button(tr("Kick"), systemImage: "rectangle.portrait.and.arrow.right", role: .destructive) { withAnimation { people.removeAll { $0.id == one.id } } }
                                }
                                Button(tr("Block"), systemImage: "nosign", role: .destructive) { withAnimation { people.removeAll { $0.id == one.id } } }
                            }
                        } label: {
                            VStack(spacing: 4) {
                                Letter(name: one.name, online: one.online, size: 60).overlay(alignment: .bottomTrailing) {
                                    if one.host { Image(systemName: "crown.fill").font(.system(size: 11)).foregroundStyle(colors.onPrimary).padding(5).background(colors.primary, in: .circle) }
                                }
                                Text(one.name).font(.system(size: 13, weight: .semibold)).foregroundStyle(colors.onSurface)
                                Text(one.host ? tr("Host") : one.online ? "" : tr("Disconnected")).font(.system(size: 11)).foregroundStyle(colors.onSurfaceVariant)
                            }
                        }
                    }
                }
            }
        }
        if !waiting.isEmpty {
            asks(tr("Waiting to join"), waiting) { Letter(name: $0.name) } text: { ($0.name, "") } answer: { one, yes in
                waiting.removeAll { $0.id == one.id }
                if yes { people.append(one) }
            }
        }
        if !wishes.isEmpty {
            asks(tr("Pending suggestions"), wishes) { Artwork(song: $0.song, size: 44) } text: { ($0.song.title, $0.song.artist + " · " + $0.from) } answer: { wish, yes in
                wishes.removeAll { $0.id == wish.id }
                if yes { player.enqueue([wish.song]) }
            }
        }
        if let song = player.song {
            Panel {
                VStack(alignment: .leading, spacing: 6) {
                    Text(tr("Playing for everyone")).font(.caption).foregroundStyle(colors.onSurfaceVariant)
                    Text(song.title).font(.system(size: 16, weight: .heavy)).foregroundStyle(colors.onSurface)
                    Text(song.artist).font(.subheadline).foregroundStyle(colors.onSurfaceVariant)
                    TimelineView(.periodic(from: .now, by: 0.5)) { ProgressView(value: player.progress(at: $0.date)) }
                }
            }
        }
        Button { self.room = nil } label: {
            Label(people.first(where: \.me)?.host == true ? tr("End session") : tr("Leave room"), systemImage: "rectangle.portrait.and.arrow.right").font(.system(size: 16, weight: .semibold)).foregroundStyle(Color(hex: 0xFFDAD6)).padding(.horizontal, 28).frame(height: 54)
        }
        .buttonStyle(.plain)
        .glass(Color(hex: 0x8C1D18))
    }

    private func asks<One: Identifiable>(_ title: String, _ all: [One], @ViewBuilder icon: @escaping (One) -> some View, text: @escaping (One) -> (String, String), answer: @escaping (One, Bool) -> Void) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            Text(title).font(.system(size: 16, weight: .semibold)).foregroundStyle(colors.onSurface)
            ForEach(all) { one in
                Panel(padding: 12) {
                    HStack(spacing: 12) {
                        icon(one)
                        VStack(alignment: .leading) {
                            Text(text(one).0).font(.system(size: 15, weight: .semibold)).foregroundStyle(colors.onSurface)
                            if !text(one).1.isEmpty { Text(text(one).1).font(.system(size: 13)).foregroundStyle(colors.onSurfaceVariant) }
                        }
                        .lineLimit(1)
                        Spacer(minLength: 0)
                        RoundButton(tr("Decline"), icon: "xmark", size: 40) { withAnimation(.snappy) { answer(one, false) } }
                        RoundButton(tr("Approve"), icon: "checkmark", size: 40, on: true) { withAnimation(.snappy) { answer(one, true) } }
                    }
                }
            }
        }
    }
}

private struct Letter: View {
    let name: String
    var online = true
    var size: CGFloat = 44
    @Environment(\.colors) private var colors

    var body: some View {
        Text(name.prefix(1).uppercased())
            .font(.system(size: size * 0.38, weight: .semibold))
            .foregroundStyle(online ? colors.onPrimaryContainer : colors.onSurfaceVariant)
            .frame(width: size, height: size)
            .background(online ? colors.primaryContainer : colors.containerHighest, in: .circle)
    }
}

import SwiftUI

struct TogetherPage: View {
    @Environment(\.colors) private var colors
    @Environment(Player.self) private var player
    @Environment(Nav.self) private var nav
    @State private var code = ""
    @FocusState private var writing: Bool

    private static let red = Color(hex: 0x8C1D18), onRed = Color(hex: 0xFFDAD6)
    private var busy: Bool { K.together.phase == 1 }

    var body: some View {
        let inside = K.together.phase == 2
        ScrollView {
            VStack(spacing: 18) { if inside { room } else { entry } }.padding(16)
        }
        .background(alignment: .top) { LinearGradient(colors: [colors.glow, colors.surface], startPoint: .top, endPoint: .bottom).frame(height: 360).ignoresSafeArea() }
        .page(colors)
        .navigationTitle(inside ? tr("Room") : tr("Listen together"))
        .toolbarTitleDisplayMode(.inline)
        .toolbar { ToolbarItem(placement: .topBarTrailing) { Button(tr("Settings"), systemImage: "gearshape") { nav.open(.prefs("s:together")) } } }
        .animation(.spring(duration: 0.45), value: K.together.phase)
        .animation(.spring(duration: 0.45), value: K.together.joining)
        .onAppear { nav.arrived(.together) }
        .onChange(of: K.together.invite, initial: true) { _, invite in if !invite.isEmpty { code = invite } }
    }

    // MARK: Fuori

    @ViewBuilder
    private var entry: some View {
        let joining = K.together.joining
        HStack(spacing: 14) {
            VStack(alignment: .leading, spacing: 8) {
                Text(verbatim: "Listen\nTogether").font(.system(size: 34, weight: .heavy)).foregroundStyle(colors.onSurface)
                Text(tr("Listen to music with your friends in real time.")).foregroundStyle(colors.onSurfaceVariant)
            }
            Spacer(minLength: 0)
            Image(systemName: "person.2.fill").font(.system(size: 30)).foregroundStyle(colors.onPrimaryContainer).frame(width: 88, height: 88).background(colors.primaryContainer, in: ArtistShape(id: "account"))
                .accessibilityHidden(true)
        }
        Picker(tr("Host or join"), selection: Binding { K.together.joining } set: { K.together.joining = $0 }) {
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
        nickname
        if joining {
            cells
            problem(K.together.codeError)
        }
        WideButton(joining ? tr("Join a room") : tr("Create a room"), icon: joining ? "arrow.right" : "plus", main: true, fills: true, action: enter).disabled(busy || joining && code.count != 8)
        if !K.together.note.isEmpty {
            HStack(spacing: 10) {
                if busy { LoadingShape(size: 30) }
                Text(K.together.note).foregroundStyle(colors.onSurfaceVariant)
            }
        }
        if busy { WideButton(tr("Cancel"), icon: "xmark") { K.together.leave() } }
    }

    @ViewBuilder
    private var nickname: some View {
        let name = K.together.name
        Panel {
            HStack(spacing: 12) {
                Letter(text: K.together.letter)
                VStack(alignment: .leading) {
                    Text(name.isEmpty ? tr("Not set") : name).font(.system(size: 16, weight: .semibold)).foregroundStyle(colors.onSurface)
                    Text(tr("Username")).font(.caption).foregroundStyle(colors.onSurfaceVariant)
                }
                Spacer()
                WideButton(tr("Edit"), icon: "pencil") { K.nav.dialog = .nickname }
            }
        }
        problem(K.together.nameError)
    }

    @ViewBuilder
    private func problem(_ text: String) -> some View {
        if !text.isEmpty { Text(text).font(.footnote).foregroundStyle(colors.primary).frame(maxWidth: .infinity, alignment: .leading) }
    }

    /// Otto caselle: si scrive in un campo invisibile sopra di loro.
    private var cells: some View {
        let letters = Array(code.uppercased().prefix(8))
        let wrong = !K.together.codeError.isEmpty
        return HStack(spacing: 6) {
            ForEach(0..<8) { i in
                let here = writing && i == min(letters.count, 7)
                Text(i < letters.count ? String(letters[i]) : "")
                    .font(.system(size: 24, weight: .bold, design: .monospaced))
                    .foregroundStyle(colors.onSurface)
                    .frame(maxWidth: .infinity, minHeight: 56)
                    .background(colors.container, in: .rect(cornerRadius: 14))
                    .overlay { RoundedRectangle(cornerRadius: 14).stroke(here || wrong ? colors.primary : colors.outlineVariant, lineWidth: here ? 2 : 1) }
            }
        }
        .accessibilityHidden(true)
        .overlay {
            TextField(tr("Room code"), text: $code)
                .textInputAutocapitalization(.characters)
                .autocorrectionDisabled()
                .keyboardType(.asciiCapable)
                .submitLabel(.join)
                .focused($writing)
                .opacity(0.02)
                .onSubmit { if code.count == 8 { enter() } }
        }
        .onTapGesture { writing = true }
        .onChange(of: code) { _, typed in
            if wrong { K.together.codeError = "" }
            // Lo pulisce il motore, che dai link prende il codice. Se intanto si è scritto altro, tocca alla prossima.
            Task {
                let clean = await K.together.tidy(typed)
                if code == typed, clean != typed { code = clean }
            }
        }
    }

    private func enter() {
        writing = false
        if K.together.joining { K.together.join(code) } else { K.together.create() }
    }

    // MARK: Dentro

    @ViewBuilder
    private var room: some View {
        let hosting = K.together.host
        invitation
        VStack(alignment: .leading, spacing: 8) {
            HStack {
                title(tr("Participants"))
                Spacer()
                Text(K.together.note.isEmpty ? tr("Connected") : K.together.note).font(.footnote).foregroundStyle(colors.onSurfaceVariant)
            }
            Panel(padding: 0) {
                ScrollView(.horizontal) {
                    HStack(alignment: .top, spacing: 18) { ForEach(K.together.people, id: \.id) { person($0) } }.padding(16)
                }
                .scrollIndicators(.hidden)
            }
        }
        if hosting, !K.together.joins.isEmpty {
            VStack(alignment: .leading, spacing: 8) {
                title(tr("Waiting to join"))
                ForEach(K.together.joins, id: \.id) { one in
                    pending(one.name) { Letter(text: one.letter) } answer: { K.together.answer(one.id, $0) }
                }
            }
        }
        if hosting, !K.together.wishes.isEmpty {
            VStack(alignment: .leading, spacing: 8) {
                title(tr("Pending suggestions"))
                ForEach(K.together.wishes, id: \.id) { wish in
                    pending(wish.song.title, wish.song.artist + " · " + wish.from) { Artwork(song: Song(wish.song), size: 44) } answer: { K.together.answerWish(wish.id, $0) }
                }
            }
        }
        if K.together.lost {
            Panel {
                VStack(alignment: .leading, spacing: 10) {
                    Text(hosting ? tr("Connection error") : tr("Connection lost. Try again to pick up the room's playback, or leave to control playback on your own.")).foregroundStyle(colors.onSurface)
                    WideButton(tr("Try again"), icon: "arrow.clockwise") { K.together.retry() }
                }
            }
        }
        ForEach(Array(K.together.proposed.enumerated()), id: \.offset) { _, song in
            Panel {
                VStack(alignment: .leading, spacing: 4) {
                    title(song)
                    Text(tr("Waiting for the host to review your suggestion")).font(.subheadline).foregroundStyle(colors.onSurfaceVariant)
                }
            }
        }
        playing
        Button { K.together.leave() } label: {
            Label(hosting ? tr("End session") : tr("Leave room"), systemImage: "rectangle.portrait.and.arrow.right").font(.system(size: 16, weight: .semibold)).foregroundStyle(Self.onRed).padding(.horizontal, 28).frame(height: 54)
        }
        .buttonStyle(.plain)
        .glass(Self.red)
    }

    private var invitation: some View {
        Panel(padding: 20) {
            VStack(spacing: 10) {
                Text(tr("Room code")).font(.footnote).foregroundStyle(colors.onSurfaceVariant)
                Text(K.together.shown).font(.system(size: 32, weight: .bold, design: .monospaced)).foregroundStyle(colors.primary).textSelection(.enabled)
                if K.together.qr.shown {
                    Squares(picture: K.together.qr)
                    Text(tr("Scan it with the camera in Kalulu's Search to join")).font(.footnote).foregroundStyle(colors.onSurfaceVariant).multilineTextAlignment(.center)
                }
                GlassEffectContainer(spacing: 8) {
                    HStack(spacing: 8) {
                        WideButton(tr("Copy code"), icon: "doc.on.doc") { K.together.copyCode() }
                        WideButton(tr("Copy link"), icon: "link") { K.together.copy() }
                        if let link = URL(string: "https://metrolist.cc/listen?code=" + K.together.code) {
                            ShareLink(item: link) { Image(systemName: "square.and.arrow.up").foregroundStyle(colors.onSurface).frame(width: 46, height: 46) }
                                .buttonStyle(.plain)
                                .glass(in: Circle())
                                .accessibilityLabel(tr("Share"))
                        }
                    }
                }
            }
            .frame(maxWidth: .infinity)
        }
    }

    @ViewBuilder
    private func person(_ one: K.Person) -> some View {
        if one.me { face(one) } else {
            Menu {
                if K.together.host {
                    if one.online { Button(tr("Hand over control"), systemImage: "crown") { K.together.makeHost(one.id) } }
                    Button(tr("Kick"), systemImage: "rectangle.portrait.and.arrow.right", role: .destructive) { K.together.kick(one.id) }
                }
                Button(tr("Block"), systemImage: "nosign", role: .destructive) { K.together.block(one.name) }
            } label: { face(one) }
            .buttonStyle(.plain)
        }
    }

    private func face(_ one: K.Person) -> some View {
        VStack(spacing: 4) {
            Letter(text: one.letter, online: one.online, size: 60).overlay(alignment: .bottomTrailing) {
                if one.host { Image(systemName: "crown.fill").font(.system(size: 11)).foregroundStyle(colors.onPrimary).padding(5).background(colors.primary, in: .circle) }
            }
            Text(one.name).font(.system(size: 13, weight: .semibold)).foregroundStyle(colors.onSurface)
            Text(!one.online ? tr("Disconnected") : one.host ? tr("Host") : "").font(.system(size: 11)).foregroundStyle(colors.onSurfaceVariant)
        }
        .lineLimit(1)
        .frame(width: 80)
        .accessibilityElement(children: .combine)
    }

    /// Il brano della stanza, o perché non si sente.
    @ViewBuilder
    private var playing: some View {
        let together = K.together
        if !together.failed.isEmpty {
            Panel {
                VStack(alignment: .leading, spacing: 8) {
                    title(together.failed)
                    Text(tr("Couldn't load the room's song")).font(.subheadline).foregroundStyle(colors.onSurfaceVariant)
                    WideButton(tr("Try again"), icon: "arrow.clockwise") { together.retrySong() }
                }
            }
        } else if !together.title.isEmpty {
            Panel {
                VStack(alignment: .leading, spacing: 6) {
                    Text(tr("Playing for everyone")).font(.caption).foregroundStyle(colors.onSurfaceVariant)
                    title(together.title)
                    Text(together.artist).font(.subheadline).foregroundStyle(colors.onSurfaceVariant)
                    TimelineView(.periodic(from: .now, by: 0.5)) { ProgressView(value: player.progress(at: $0.date)) }.accessibilityHidden(true)
                }
            }
        }
    }

    private func title(_ text: String) -> some View { Text(text).font(.system(size: 16, weight: .semibold)).foregroundStyle(colors.onSurface) }

    /// Qualcuno che vuole entrare o un brano proposto: si dice sì o no.
    private func pending(_ name: String, _ note: String = "", @ViewBuilder icon: () -> some View, answer: @escaping (Bool) -> Void) -> some View {
        Panel(padding: 12) {
            HStack(spacing: 12) {
                icon()
                VStack(alignment: .leading) {
                    Text(name).font(.system(size: 15, weight: .semibold)).foregroundStyle(colors.onSurface)
                    if !note.isEmpty { Text(note).font(.system(size: 13)).foregroundStyle(colors.onSurfaceVariant) }
                }
                .lineLimit(1)
                Spacer(minLength: 0)
                RoundButton(tr("Decline"), icon: "xmark", size: 40) { answer(false) }
                RoundButton(tr("Approve"), icon: "checkmark", size: 40, on: true) { answer(true) }
            }
        }
    }
}

/// Il QR dell'invito: un punto per quadretto, da ingrandire senza sfumare.
private struct Squares: View {
    let picture: Picture

    var body: some View {
        if let image = picture.image {
            Image(decorative: image, scale: 1)
                .interpolation(.none)
                .resizable()
                .frame(width: 180, height: 180)
                .padding(8)
                .background(.white, in: .rect(cornerRadius: 20))
                .accessibilityElement()
                .accessibilityLabel(tr("QR code to join this room"))
                .accessibilityAddTraits(.isImage)
        }
    }
}

private struct Letter: View {
    let text: String
    var online = true
    var size: CGFloat = 44
    @Environment(\.colors) private var colors

    var body: some View {
        Text(text)
            .font(.system(size: size * 0.38, weight: .semibold))
            .foregroundStyle(online ? colors.onPrimaryContainer : colors.onSurfaceVariant)
            .frame(width: size, height: size)
            .background(online ? colors.primaryContainer : colors.containerHighest, in: .circle)
            .accessibilityHidden(true)
    }
}

/// Il nome con cui ci vedono gli altri.
struct NicknameDialog: View {
    @State private var name = K.together.name
    @FocusState private var writing: Bool

    var body: some View {
        SheetPage(title: tr("Username"), detents: [.medium]) {
            VStack(spacing: 18) {
                TextField(tr("Username"), text: $name)
                    .font(.system(size: 20, weight: .semibold))
                    .multilineTextAlignment(.center)
                    .autocorrectionDisabled()
                    .submitLabel(.done)
                    .focused($writing)
                    .onSubmit(save)
                    .padding(18)
                    .glass(in: .rect(cornerRadius: Radius.medium))
                WideButton(tr("Save"), icon: "checkmark", main: true, fills: true, action: save).disabled(name.isEmpty)
                Spacer()
            }
            .padding(16)
            .onAppear { writing = true }
        }
    }

    private func save() {
        guard !name.isEmpty else { return }
        K.together.setName(name)
        K.nav.dialog = .none
    }
}

/// Un ospite ha scelto un brano: decide se proporlo o andarsene ad ascoltarlo.
struct GuestDialog: View {
    @Environment(\.colors) private var colors

    var body: some View {
        SheetPage(title: "Listen Together", detents: [.medium]) {
            VStack(spacing: 14) {
                Text(K.together.chosen).font(.system(size: 20, weight: .bold)).foregroundStyle(colors.onSurface)
                Text(tr("Do you want to add this song to the room's queue, or leave the session and listen on your own?")).foregroundStyle(colors.onSurfaceVariant)
                WideButton(tr("Add to the room's queue"), icon: "text.append", main: true, fills: true) { decide(true) }
                WideButton(tr("Leave and listen on my own"), icon: "headphones", fills: true) { decide(false) }
                Spacer()
            }
            .multilineTextAlignment(.center)
            .padding(16)
        }
    }

    private func decide(_ stay: Bool) {
        K.together.decide(stay)
        K.nav.dialog = .none
    }
}

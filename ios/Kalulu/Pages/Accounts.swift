import SwiftUI

/// Un servizio a cui si può accedere: come si chiama, il suo marchio e chi è collegato.
private struct Service: Identifiable {
    let dialog: K.Dialog
    let name, logo: String
    let who: String
    var id: K.Dialog { dialog }

    @MainActor static var main: [Service] {
        [
            Service(dialog: .google, name: "YouTube Music", logo: "youtube-music", who: K.accounts.google),
            Service(dialog: .spotify, name: "Spotify", logo: "spotify", who: K.accounts.spotify),
        ]
    }

    @MainActor static var others: [Service] {
        let discord = K.presence.name.isEmpty ? "Discord" : K.presence.name
        return [
            Service(dialog: .discord, name: "Discord", logo: "discord", who: K.presence.signed ? discord : ""),
            Service(dialog: .lastfm, name: "Last.fm", logo: "lastfm", who: K.accounts.lastfm),
            Service(dialog: .listenbrainz, name: "ListenBrainz", logo: "listenbrainz", who: K.accounts.listenbrainz),
            Service(dialog: .sonosphere, name: "Sonosphere", logo: "sonosphere", who: K.accounts.sonosphere),
            // Si entra con un account di Bluesky.
            Service(dialog: .teal, name: "teal.fm", logo: "bluesky", who: K.accounts.teal),
            Service(dialog: .netease, name: "NetEase", logo: "netease", who: K.accounts.netease),
            Service(dialog: .qqmusic, name: "QQ Music", logo: "qqmusic", who: K.accounts.qqmusic),
        ]
    }

    @MainActor func open() {
        if dialog == .discord { return K.presence.login() }
        K.accounts.error = ""
        K.nav.dialog = dialog
    }
}

private struct Logo: View {
    let name: String
    var size: CGFloat = 26

    var body: some View {
        image
            .resizable()
            .scaledToFit()
            .frame(width: size, height: size)
            .accessibilityHidden(true)
    }

    /// Di questi due il marchio usa ritagli che Xcode non garantisce di saper leggere.
    private var image: Image {
        switch name {
        case "qqmusic": Image(systemName: "music.note")
        case "sonosphere": Image(systemName: "waveform.circle.fill")
        default: Image("logo-" + name).renderingMode(.template)
        }
    }
}

/// I tasti per accedere, nella configurazione iniziale. Chi è collegato si scollega dalle impostazioni, non per sbaglio da qui.
struct AccountsButtons: View {
    @Environment(\.colors) private var colors

    var body: some View {
        VStack(spacing: 10) {
            ForEach(Service.main) { one in
                key(one) {
                    HStack(spacing: 14) {
                        Logo(name: one.logo)
                        VStack(alignment: .leading, spacing: 1) {
                            Text(one.name).font(.system(size: 17, weight: .semibold))
                            Text(one.who.isEmpty ? tr("Not signed in") : one.who).font(.footnote).opacity(0.8)
                        }
                        Spacer(minLength: 0)
                        if one.who.isEmpty { Text(tr("Sign in")).font(.subheadline.weight(.semibold)) } else { Image(systemName: "checkmark") }
                    }
                    .padding(.horizontal, 18)
                    .frame(minHeight: 64)
                }
            }
            LazyVGrid(columns: [GridItem(.adaptive(minimum: 100), spacing: 8)], spacing: 8) {
                ForEach(Service.others) { one in
                    key(one) {
                        VStack(spacing: 6) {
                            Logo(name: one.logo, size: 22)
                            Text(one.who.isEmpty ? one.name : one.who).font(.system(size: 12, weight: .semibold)).lineLimit(1)
                        }
                        .padding(.horizontal, 6)
                        .frame(maxWidth: .infinity, minHeight: 64)
                    }
                }
            }
        }
    }

    private func key<Label: View>(_ one: Service, @ViewBuilder _ label: () -> Label) -> some View {
        let on = !one.who.isEmpty
        return Button { if !on { one.open() } } label: {
            label()
                .foregroundStyle(on ? colors.onPrimary : colors.onSurface)
                .background(on ? colors.primary : colors.container, in: .rect(cornerRadius: on ? Radius.large : Radius.small))
                .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityLabel(on ? one.name + ": " + one.who : one.name)
        .accessibilityAddTraits(on ? .isSelected : [])
    }
}

/// Chi sei, gli accessi e le pagine che ti riguardano.
struct AccountSheet: View {
    @Environment(\.colors) private var colors
    @Environment(Nav.self) private var nav
    @State private var leaving: K.Dialog?

    private var google: Bool { !K.accounts.google.isEmpty }

    var body: some View {
        SheetPage(title: tr("Account"), detents: [.large]) {
            List {
                Section { head.frame(maxWidth: .infinity).listRowBackground(Color.clear) }
                Section {
                    ForEach(Service.main) { row($0) }
                    if google { link(tr("Switch YouTube channel"), "person.2") { K.nav.dialog = .channels } }
                    link(google ? tr("Tap to see or edit the tokens") : tr("Sign in with a token"), "key") { K.nav.dialog = .token }
                }
                .glassRow(colors)
                Section {
                    link(tr("History"), "clock.arrow.circlepath") { nav.open(.history) }
                    link(tr("Statistics"), "chart.bar.fill") { nav.open(.stats) }
                    link(tr("Connected services"), "link") { nav.open(.prefs("services")) }
                    link(tr("Settings"), "gearshape.fill") { nav.open(.settings) }
                } footer: {
                    Text(tr("Kalulu · free software, GPL-3.0")).frame(maxWidth: .infinity)
                }
                .glassRow(colors)
            }
            .confirmationDialog(tr("Sign out?"), isPresented: Binding { leaving != nil } set: { if !$0 { leaving = nil } }, titleVisibility: .visible, presenting: leaving) { which in
                Button(tr("Sign out"), role: .destructive) { K.accounts.logout(which) }
                Button(tr("Cancel"), role: .cancel) {}
            } message: { which in
                if which == .google { Text(tr("You'll be signed out of your YouTube Music account on this device. Local and downloaded content stays available.")) }
            }
        }
    }

    private var head: some View {
        VStack(spacing: 8) {
            AccountFace(size: 96)
            if google {
                Text(K.accounts.google).font(.title2.bold()).foregroundStyle(colors.onSurface)
                if !K.accounts.handle.isEmpty { Text(K.accounts.handle).foregroundStyle(colors.onSurfaceVariant) }
            } else {
                Text(tr("With your account connected, recommendations follow your taste")).font(.subheadline).foregroundStyle(colors.onSurfaceVariant).multilineTextAlignment(.center)
            }
        }
    }

    private func row(_ one: Service) -> some View {
        let on = !one.who.isEmpty
        let note = one.dialog == .google ? K.accounts.googleNote : K.accounts.spotifyNote
        let said = on ? [one.who, note].filter { !$0.isEmpty }.joined(separator: " · ") : note.isEmpty ? tr("Not signed in") : note
        return HStack(spacing: 14) {
            Logo(name: one.logo).foregroundStyle(on ? colors.primary : colors.onSurfaceVariant).frame(width: 34)
            VStack(alignment: .leading, spacing: 1) {
                Text(one.name).foregroundStyle(colors.onSurface)
                Text(said).font(.footnote).foregroundStyle(colors.onSurfaceVariant)
            }
            Spacer(minLength: 0)
            Button(on ? tr("Sign out") : tr("Sign in")) { if on { leaving = one.dialog } else { one.open() } }
                .font(.subheadline.weight(.semibold))
                .buttonStyle(.borderless)
        }
    }

    private func link(_ text: String, _ icon: String, _ action: @escaping () -> Void) -> some View {
        Button(action: action) { Label(text, systemImage: icon).foregroundStyle(colors.onSurface) }
    }
}

/// L'accesso a un servizio: per alcuni si apre il loro sito vero, per gli altri si scrivono nome e password o un codice.
struct LoginSheet: View {
    let to: K.Dialog
    @Environment(\.colors) private var colors
    @State private var name = ""
    @State private var word = ""
    @State private var server = ""
    /// Il cookie a mano: un ripiego.
    @State private var byHand = false

    private var china: Bool { to == .netease || to == .qqmusic }
    private var site: Bool { to == .spotify || to == .google || china }
    private var named: Bool { to == .lastfm || to == .teal }
    private var writes: Bool { !site || byHand || !K.accounts.window }
    private var ready: Bool { !K.accounts.busy && !word.isEmpty && (!name.isEmpty || !named) }

    var body: some View {
        SheetPage(title: title) {
            List {
                if site { Section { about } footer: { Text(why) }.glassRow(colors) }
                if writes { fields }
                if !K.accounts.error.isEmpty {
                    Text(K.accounts.error).fontWeight(.semibold).foregroundStyle(colors.primary).glassRow(colors)
                }
            }
            .toolbar {
                if writes {
                    ToolbarItem(placement: .confirmationAction) {
                        if K.accounts.busy { ProgressView() } else { Button(tr("Connect"), action: connect).disabled(!ready) }
                    }
                }
            }
        }
        .task {
            K.accounts.error = ""
            guard site, K.accounts.window else { return }
            // Il sito sale sopra a questa finestra: prima deve essere arrivata.
            try? await Task.sleep(for: .seconds(0.6))
            if !Task.isCancelled { K.accounts.openWindow(to) }
        }
    }

    @ViewBuilder private var about: some View {
        if writes {
            Text(steps).foregroundStyle(colors.onSurface)
        } else {
            HStack(spacing: 14) {
                if K.accounts.busy { LoadingShape(size: 32) } else { Image(systemName: "person.crop.circle").font(.system(size: 26)).foregroundStyle(colors.primary) }
                Text(K.accounts.busy ? tr("One moment, checking the sign-in…") : tr("The sign-in page is closed")).fontWeight(.semibold).foregroundStyle(colors.onSurface)
            }
            if !K.accounts.busy { Button(tr("Open again"), systemImage: "globe") { K.accounts.openWindow(to) } }
            Button(tr("Other ways to sign in"), systemImage: "key") { withAnimation { byHand = true } }
        }
    }

    @ViewBuilder private var fields: some View {
        Section {
            if named {
                TextField(to == .teal ? tr("Username, for example name.bsky.social") : tr("Username"), text: $name)
                    .textContentType(.username).textInputAutocapitalization(.never).autocorrectionDisabled()
            }
            SecureField(secret, text: $word).submitLabel(.go).onSubmit(connect)
            if to == .listenbrainz {
                TextField(tr("Server address (optional)"), text: $server).keyboardType(.URL).textInputAutocapitalization(.never).autocorrectionDisabled()
            }
        } footer: {
            if to == .teal { Text(tr("Your plays on teal.fm are public: anyone can read them.")) }
        }
        .glassRow(colors)
        if !site {
            Section {
                if let place = secretPlace { Button(secret, systemImage: "arrow.up.right.square") { K.accounts.visit(place) } }
                Button(tr("Create an account"), systemImage: "person.badge.plus") { K.accounts.visit(join) }
            }
            .glassRow(colors)
        }
    }

    private func connect() {
        guard ready else { return }
        switch to {
        case .lastfm: K.accounts.loginLastfm(name, word)
        case .teal: K.accounts.loginTeal(name, word)
        case .listenbrainz: K.accounts.loginListenbrainz(server, word)
        case .sonosphere: K.accounts.loginListenbrainz("https://sonosphere.fm/1", word)
        default: K.accounts.paste(to, word)
        }
    }

    private var title: String {
        switch to {
        case .spotify: tr("Connect Spotify")
        case .google: tr("Connect YouTube Music")
        case .netease: tr("Connect NetEase Cloud Music")
        case .qqmusic: tr("Connect QQ Music")
        case .lastfm: tr("Connect Last.fm")
        case .listenbrainz: tr("Connect ListenBrainz")
        case .sonosphere: tr("Connect Sonosphere")
        default: tr("Connect teal.fm")
        }
    }

    private var why: String {
        let text = switch to {
        case .spotify: tr("Kalulu reads your Spotify library and finds the same songs on YouTube Music. Your sign-in stays on this")
        case .google: tr("With an account you get your likes, your playlists and picks made for you. Your sign-in stays on this")
        default: tr("You get your playlists, and the songs your account can play. Your sign-in stays on this")
        }
        return text + " " + K.look.here + "."
    }

    private var steps: String {
        switch to {
        case .spotify: tr("Open open.spotify.com in the browser where you're already signed in, press F12, Application, Cookies, and paste the value of sp_dc here.")
        case .netease: tr("Open music.163.com in the browser where you're already signed in, press F12, Application, Cookies, and paste the value of MUSIC_U here.")
        case .qqmusic: tr("Open y.qq.com in the browser where you're already signed in, press F12, Network, reload, pick a request to y.qq.com and paste the Cookie line here.")
        default: tr("Open music.youtube.com in the browser where you're already signed in, press F12, Network, reload, pick a \"browse\" request and paste the Cookie line here.")
        }
    }

    private var secret: String {
        switch to {
        case .spotify: "sp_dc"
        case .netease: "MUSIC_U"
        case .google, .qqmusic: "Cookie"
        case .lastfm: tr("Password")
        case .teal: tr("App password")
        case .listenbrainz: tr("ListenBrainz user token")
        default: tr("Sonosphere token")
        }
    }

    /// Dove si trova quel codice.
    private var secretPlace: String? {
        switch to {
        case .teal: "https://bsky.app/settings/app-passwords"
        case .listenbrainz: "https://listenbrainz.org/settings/"
        case .sonosphere: "https://sonosphere.fm/settings/applications"
        default: nil
        }
    }

    private var join: String {
        switch to {
        case .lastfm: "https://www.last.fm/join"
        case .teal: "https://bsky.app/"
        case .listenbrainz: "https://listenbrainz.org/login/musicbrainz/?login_hint=register"
        default: "https://sonosphere.fm/join"
        }
    }
}

/// Tutto l'accesso in un testo: si legge, si copia su un altro dispositivo, si incolla qui.
struct TokenSheet: View {
    @Environment(\.colors) private var colors
    @State private var text = ""
    @State private var seen = false
    @FocusState private var writing: Bool

    var body: some View {
        SheetPage(title: tr("Access token"), detents: [.large]) {
            List {
                Section {
                    ZStack {
                        TextEditor(text: $text)
                            .font(.system(size: 13, design: .monospaced))
                            .foregroundStyle(colors.onSurface)
                            .scrollContentBackground(.hidden)
                            .textInputAutocapitalization(.never)
                            .autocorrectionDisabled()
                            .focused($writing)
                            .opacity(hidden ? 0 : 1)
                            .accessibilityHidden(hidden)
                            .accessibilityLabel(tr("Access token"))
                        if hidden {
                            Button { writing = true } label: {
                                Label(tr("Hidden: tap to see it"), systemImage: "eye.slash").frame(maxWidth: .infinity, maxHeight: .infinity).contentShape(.rect)
                            }
                            .buttonStyle(.plain)
                            .foregroundStyle(colors.onSurfaceVariant)
                        } else if text.isEmpty, !writing {
                            Text(verbatim: "***INNERTUBE COOKIE*** =…").foregroundStyle(colors.onSurfaceVariant).allowsHitTesting(false)
                        }
                    }
                    .frame(height: 220)
                } footer: {
                    Text(tr("Whoever has this text can get into your account: don't give it to anyone. You can paste a token from Kalulu or Meld here, or just the Cookie line from music.youtube.com."))
                }
                .glassRow(colors)
                if !K.accounts.error.isEmpty { Text(K.accounts.error).fontWeight(.semibold).foregroundStyle(colors.primary).glassRow(colors) }
                Section {
                    if !K.accounts.token.isEmpty { Button(tr("Copy"), systemImage: "doc.on.doc") { K.accounts.copyToken() } }
                    Button(K.accounts.busy ? tr("Saving…") : tr("Save changes"), systemImage: "checkmark") { K.accounts.saveToken(text) }.disabled(K.accounts.busy || text.isEmpty)
                }
                .glassRow(colors)
            }
        }
        .onAppear {
            K.accounts.error = ""
            K.accounts.showToken()
        }
        .onChange(of: K.accounts.token, initial: true) { text = K.accounts.token }
        .onChange(of: writing) { if writing { seen = true } }
    }

    private var hidden: Bool { !seen && !text.isEmpty }
}

/// I canali dell'account Google.
struct ChannelsSheet: View {
    @Environment(\.colors) private var colors

    var body: some View {
        SheetPage(title: tr("Switch YouTube channel")) {
            List {
                if !K.accounts.error.isEmpty { Text(K.accounts.error).fontWeight(.semibold).foregroundStyle(colors.primary).glassRow(colors) }
                let channels = K.accounts.channels
                if K.accounts.busy, channels.isEmpty { LoadingShape().frame(maxWidth: .infinity).listRowBackground(Color.clear) }
                ForEach(channels.indices, id: \.self) { i in
                    let one = channels[i]
                    Button { K.accounts.chooseChannel(i) } label: { row(one) }
                        .disabled(K.accounts.busy)
                        .listRowBackground(one.chosen ? colors.primaryContainer : colors.containerHigh.opacity(0.6))
                        .accessibilityAddTraits(one.chosen ? .isSelected : [])
                }
            }
        }
        .onAppear {
            K.accounts.error = ""
            K.accounts.showChannels()
        }
    }

    private func row(_ one: K.Channel) -> some View {
        let ink = one.chosen ? colors.onPrimaryContainer : colors.onSurface
        return HStack(spacing: 12) {
            PictureView(picture: one.photo).frame(width: 40, height: 40).background(colors.secondaryContainer).clipShape(.circle)
            VStack(alignment: .leading, spacing: 2) {
                Text(one.name).foregroundStyle(ink)
                Text(one.note).font(.footnote).foregroundStyle(ink.opacity(0.75))
            }
            Spacer(minLength: 0)
            Image(systemName: one.chosen ? "largecircle.fill.circle" : "circle").foregroundStyle(ink)
        }
    }
}

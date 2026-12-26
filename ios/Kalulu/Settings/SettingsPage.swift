import SwiftUI

struct SettingsPage: View {
    @Environment(\.colors) private var colors
    @Environment(Nav.self) private var nav
    @State private var text = ""

    var body: some View {
        List {
            if text.isEmpty {
                Section {
                    Button { nav.sheet = .account } label: {
                        HStack(spacing: 14) {
                            Bunny(ink: colors.onPrimaryContainer, still: true).frame(width: 56).background(colors.primaryContainer, in: .circle)
                            VStack(alignment: .leading, spacing: 2) {
                                Text(tr("Sign in with your accounts")).font(.headline).foregroundStyle(colors.onSurface)
                                Text(tr("Spotify and YouTube Music")).font(.subheadline).foregroundStyle(colors.onSurfaceVariant)
                            }
                        }
                    }
                }
                .listRowBackground(colors.container)
                ForEach(Settings.root.indices, id: \.self) { i in
                    Section(Settings.root[i].title) { ForEach(Settings.root[i].pages) { SettingRow(row: $0) } }.listRowBackground(colors.container)
                }
            } else {
                let found = Settings.all.filter { ($0.row.title + " " + $0.row.note).localizedStandardContains(text) }
                ForEach(found.indices, id: \.self) { i in
                    Button { nav.open(.prefs(found[i].page)) } label: {
                        VStack(alignment: .leading, spacing: 2) {
                            Text(found[i].row.title).foregroundStyle(colors.onSurface)
                            Text(Settings.page(found[i].page).title).font(.footnote).foregroundStyle(colors.primary)
                        }
                    }
                    .listRowBackground(colors.container)
                }
                if found.isEmpty { Nothing(title: tr("No results")).listRowBackground(Color.clear) }
            }
        }
        .page(colors)
        .searchable(text: $text, placement: .navigationBarDrawer(displayMode: .always), prompt: tr("Search settings"))
        .navigationTitle(tr("Settings"))
    }
}

struct PrefsPage: View {
    let id: String
    @Environment(\.colors) private var colors
    @Environment(Prefs.self) private var prefs

    var body: some View {
        if id == "spots" { SpotsPage() } else {
            let page = Settings.page(id)
            List {
                ForEach(page.groups.indices, id: \.self) { i in
                    let group = page.groups[i]
                    Section {
                        ForEach(group.rows) { SettingRow(row: $0).disabled(!$0.enabled(prefs)) }
                    } header: {
                        if !group.id.isEmpty { Text(group.id).foregroundStyle(colors.primary) }
                    } footer: {
                        if !group.note.isEmpty { Text(group.note) }
                    }
                    .listRowBackground(colors.container)
                }
            }
            .page(colors)
            .navigationTitle(page.title)
            .toolbarTitleDisplayMode(.inline)
        }
    }
}

/// Le icone in alto e le voci del menu laterale.
private struct SpotsPage: View {
    @Environment(\.colors) private var colors
    @Environment(Prefs.self) private var prefs

    var body: some View {
        List {
            Section {
                ForEach(0..<3) { i in
                    Picker([tr("First icon"), tr("Second icon"), tr("Third icon")][i], selection: Binding { prefs.topIcons.indices.contains(i) ? prefs.topIcons[i] : nil } set: { prefs.place($0, at: i) }) {
                        Text(tr("None")).tag(Spot?.none)
                        ForEach(Spot.allCases) { Label($0.title, systemImage: $0.icon).tag(Spot?.some($0)) }
                    }
                }
            } header: {
                Text(tr("Top icons")).foregroundStyle(colors.primary)
            } footer: {
                Text(tr("They sit to the right of the logo, on Home."))
            }
            .listRowBackground(colors.container)
            Section {
                ForEach(Spot.allCases) { spot in Toggle(spot.title, systemImage: spot.icon, isOn: prefs.isShown(spot)) }
            } header: {
                Text(tr("Side menu")).foregroundStyle(colors.primary)
            } footer: {
                Text(tr("Settings and Connected services also open by tapping the profile at the top of the menu."))
            }
            .listRowBackground(colors.container)
        }
        .page(colors)
        .navigationTitle(tr("Side menu and top icons"))
        .toolbarTitleDisplayMode(.inline)
    }
}

/// Una riga col comando di iOS che le serve.
struct SettingRow: View {
    let row: Setting
    @Environment(\.colors) private var colors
    @Environment(\.openURL) private var openURL
    @Environment(Prefs.self) private var prefs
    @Environment(Nav.self) private var nav
    @Environment(Player.self) private var player
    @Environment(Library.self) private var library
    @State private var asking = false

    var body: some View {
        switch row.kind {
        case .toggle:
            Toggle(isOn: prefs.isOn(row.id)) { words }
        case let .choice(options):
            Picker(selection: prefs.choice(row.id)) {
                ForEach(options.indices, id: \.self) { Text(options[$0]).tag($0) }
            } label: { words }
        case let .slider(range, step, shown):
            VStack(alignment: .leading, spacing: 8) {
                HStack {
                    words
                    Spacer()
                    Text(shown(prefs.number(row.id))).fontWeight(.semibold).monospacedDigit().foregroundStyle(colors.primary)
                }
                Slider(value: prefs.value(row.id), in: range, step: step).accessibilityLabel(row.title)
            }
        case .link:
            NavigationLink(value: Page.prefs(row.id)) {
                HStack(spacing: 14) {
                    if let icon = row.icon { Image(systemName: icon).font(.system(size: 17)).foregroundStyle(colors.onSecondaryContainer).frame(width: 36, height: 36).background(colors.secondaryContainer, in: .circle) }
                    words
                }
            }
        case .field:
            VStack(alignment: .leading, spacing: 6) {
                words
                TextField(row.title, text: prefs.typed(row.id)).textFieldStyle(.roundedBorder)
            }
        case let .info(shown):
            LabeledContent { Text(shown).foregroundStyle(colors.primary) } label: { words }
        case let .action(ask, act):
            Button { if ask == nil { act(acts) } else { asking = true } } label: { words }
                .confirmationDialog(row.title, isPresented: $asking, titleVisibility: .visible) {
                    Button(row.title, role: .destructive) { act(acts) }
                } message: { Text(ask ?? "") }
        case .seeds: seeds
        case .icons: icons
        case .preview: preview
        }
    }

    private var acts: Acts { Acts(prefs: prefs, nav: nav, player: player, library: library, open: openURL) }

    private var words: some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(row.title).foregroundStyle(colors.onSurface)
            if !row.note.isEmpty { Text(row.note).font(.footnote).foregroundStyle(colors.onSurfaceVariant) }
        }
        .multilineTextAlignment(.leading)
    }

    private var seeds: some View {
        VStack(alignment: .leading, spacing: 12) {
            words
            LazyVGrid(columns: Array(repeating: GridItem(), count: 6), spacing: 12) {
                ForEach(Palette.seeds.indices, id: \.self) { i in
                    Button { prefs.set("seed", Double(i)) } label: {
                        Color(hex: Palette.seeds[i]).frame(width: 42, height: 42).clipShape(prefs.pick("seed") == i ? AnyShape(Cookie(sides: 8, depth: 0.085)) : AnyShape(Circle()))
                            .overlay { if prefs.pick("seed") == i { Image(systemName: "checkmark").font(.system(size: 16, weight: .bold)).foregroundStyle(.white) } }
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel(trf("Color %@", i + 1))
                    .accessibilityAddTraits(prefs.pick("seed") == i ? .isSelected : [])
                }
            }
        }
    }

    static let icons: [(id: String, title: String)] = [
        ("natale", tr("Default (Christmas)")), ("ritratto", tr("Portrait")), ("fedele", tr("Faithful")), ("cuffie", tr("Headphones")), ("equalizzatore", tr("Equalizer")),
        ("biscotto", tr("Cookie")), ("kappa", "Kappa"), ("nota", tr("Note")), ("primopiano", tr("Close-up")), ("classica", tr("Classic")),
    ]

    private var icons: some View {
        VStack(alignment: .leading, spacing: 12) {
            words
            ScrollView(.horizontal) {
                HStack(spacing: 12) {
                    ForEach(Self.icons.indices, id: \.self) { i in
                        Button { change(i) } label: {
                            VStack(spacing: 6) {
                                Image("anteprima-" + Self.icons[i].id).resizable().frame(width: 60, height: 60).clipShape(.rect(cornerRadius: 14))
                                    .overlay { if prefs.pick("app-icon") == i { RoundedRectangle(cornerRadius: 14).stroke(colors.primary, lineWidth: 3) } }
                                Text(Self.icons[i].title).font(.caption2).foregroundStyle(colors.onSurfaceVariant).lineLimit(1)
                            }
                            .frame(width: 72)
                        }
                        .buttonStyle(.plain)
                        .accessibilityAddTraits(prefs.pick("app-icon") == i ? .isSelected : [])
                    }
                }
            }
            .scrollIndicators(.hidden)
        }
    }

    private func change(_ i: Int) {
        // La prima è quella dell'app: iOS la vuole chiamata «nessuna».
        UIApplication.shared.setAlternateIconName(i == 0 ? nil : "icona-" + Self.icons[i].id) { error in
            Task { @MainActor in
                if error == nil { prefs.set("app-icon", Double(i)) } else { nav.say(tr("Couldn't change the icon")) }
            }
        }
    }

    private var preview: some View {
        LyricsView().frame(height: 240).clipShape(.rect(cornerRadius: Radius.small))
    }
}

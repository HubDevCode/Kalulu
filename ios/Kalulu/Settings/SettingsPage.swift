import SwiftUI

/// Le impostazioni: pagine, gruppi e righe li descrive il motore, che ne tiene aperta una alla volta. Qui c'è una pila:
/// ogni pagina che compare si fa dare le sue righe, e le conserva mentre il motore ne mostra un'altra.
struct SettingsPage: View {
    @Environment(\.colors) private var colors
    @Environment(Nav.self) private var nav
    @State private var text = ""

    var body: some View {
        List {
            if text.isEmpty {
                Section {
                    Button { nav.sheet = .dialog(.account) } label: { account }
                    NavigationLink(value: Page.prefs("services")) { Label(tr("Connected services"), systemImage: "link").foregroundStyle(colors.onSurface) }
                }
                .listRowBackground(colors.container)
                SettingGroups(groups: K.prefs.root)
            } else {
                SettingGroups(groups: K.prefs.found)
                if K.prefs.found.isEmpty, K.prefs.query == text { Nothing(title: tr("No settings found")).listRowBackground(Color.clear) }
            }
        }
        .page(colors)
        .searchable(text: $text, placement: .navigationBarDrawer(displayMode: .always), prompt: tr("Search settings"))
        .navigationTitle(tr("Settings"))
        .onChange(of: text) { K.prefs.search(text) }
        .onAppear {
            nav.arrived(prefs: "")
            // Aprire una pagina svuota la ricerca del motore: tornando da un risultato la si rifà.
            if !text.isEmpty { K.prefs.search(text) }
        }
        .onDisappear { leavePrefs(nav) }
    }

    private var account: some View {
        HStack(spacing: 14) {
            AccountFace(size: 56)
            VStack(alignment: .leading, spacing: 2) {
                Text(names.isEmpty ? tr("Sign in with your accounts") : names).font(.headline).foregroundStyle(colors.onSurface)
                Text(tr("Spotify and YouTube Music")).font(.subheadline).foregroundStyle(colors.onSurfaceVariant)
            }
        }
    }

    private var names: String { [K.accounts.google, K.accounts.spotify].filter { !$0.isEmpty }.joined(separator: " · ") }
}

/// Le impostazioni si chiudono solo quando in cima non ce n'è più nessuna: né andando avanti, né tornando indietro tra loro.
@MainActor private func leavePrefs(_ nav: Nav) {
    switch nav.paths[nav.tab]?.last {
    case .settings?, .prefs?: break
    default: K.prefs.close()
    }
}

/// Il risultato toccato nella ricerca, `pagina#riga`: la sua pagina si apre con quella riga accesa.
@MainActor private enum Wanted {
    static var spot = ""

    static func take(_ page: String) -> String? {
        guard spot.hasPrefix(page + "#") else { return nil }
        defer { spot = "" }
        return spot
    }
}

struct PrefsPage: View {
    let id: String
    @Environment(\.colors) private var colors
    @Environment(Nav.self) private var nav
    @State private var kept: Shown?

    private struct Shown: Equatable { let title: String; let groups: [K.SettingGroup] }

    private var now: Shown? { K.prefs.page == id && K.prefs.open ? Shown(title: K.prefs.title, groups: K.prefs.groups) : nil }

    var body: some View {
        let shown = now ?? kept
        ScrollViewReader { scroll in
            List { SettingGroups(groups: shown?.groups ?? []) }
                .onChange(of: K.prefs.marked) { _, row in
                    if now != nil, !row.isEmpty { withAnimation { scroll.scrollTo(row, anchor: .center) } }
                }
        }
        .page(colors)
        .navigationTitle(shown?.title ?? "")
        .toolbarTitleDisplayMode(.inline)
        .onChange(of: now, initial: true) { if let now { kept = now } }
        .onAppear {
            nav.arrived(prefs: id, spot: Wanted.take(id))
        }
        .onDisappear { leavePrefs(nav) }
    }
}

private struct SettingGroups: View {
    let groups: [K.SettingGroup]
    @Environment(\.colors) private var colors

    var body: some View {
        ForEach(groups.indices, id: \.self) { i in
            let group = groups[i]
            Section {
                ForEach(group.rows, id: \.id) { row in
                    let marked = K.prefs.marked == row.id
                    SettingRow(row: row).listRowBackground(marked ? colors.primary.mix(with: colors.container, by: 0.78) : colors.container)
                }
            } header: {
                if !group.title.isEmpty { Text(group.title).foregroundStyle(colors.primary) }
            } footer: {
                if !group.note.isEmpty { Text(group.note) }
            }
        }
    }
}

/// Una riga col comando di iOS che le serve.
struct SettingRow: View {
    let row: K.Setting
    @Environment(\.colors) private var colors
    @Environment(Nav.self) private var nav

    var body: some View {
        HStack(spacing: 10) {
            control
            if row.movable {
                arrow(tr("Move up"), "chevron.up", -1)
                arrow(tr("Move down"), "chevron.down", 1)
            }
        }
        .disabled(!row.enabled)
        .opacity(row.enabled ? 1 : 0.5)
    }

    @ViewBuilder
    private var control: some View {
        switch row.kind {
        case .toggle: Flip(on: row.on, set: { K.prefs.toggled(row.id, $0) }) { words }
        case .choice: if row.id == "app-icon" { icons } else { choice }
        case .slider: slider
        case .link: link
        case .action: action
        case .field:
            VStack(alignment: .leading, spacing: 8) {
                words
                SettingLine(hint: row.title, given: row.shown) { K.prefs.typed(row.id, $0) }
            }
        case .info: LabeledContent { Text(row.shown).foregroundStyle(colors.primary).textSelection(.enabled) } label: { words }
        case .colors:
            VStack(alignment: .leading, spacing: 12) {
                words
                SettingSeeds(chosen: row.chosen) { K.prefs.picked(row.id, $0) }
            }
        case .widget: SettingWidget(row: row)
        }
    }

    private var words: some View {
        HStack(spacing: 14) {
            if row.icon > 0 {
                Image(systemName: Self.icon(row.icon)).font(.system(size: 17)).foregroundStyle(colors.onSecondaryContainer)
                    .frame(width: 36, height: 36).background(colors.secondaryContainer, in: .circle)
            }
            SettingWords(title: row.title, note: row.note)
        }
    }

    private func arrow(_ label: String, _ icon: String, _ by: Int) -> some View {
        Button(label, systemImage: icon) { K.prefs.shifted(row.id, by) }
            .labelStyle(.iconOnly).buttonStyle(.borderless).frame(width: 32, height: 44)
    }

    private var value: some View {
        Text(row.shown).fontWeight(.semibold).foregroundStyle(colors.primary).multilineTextAlignment(.trailing)
    }

    private var choice: some View {
        // Fuori da un elenco il menu non mostrerebbe il suo nome: lo si scrive accanto.
        HStack {
            words
            Spacer(minLength: 8)
            Picker(row.title, selection: Binding { row.chosen } set: { K.prefs.picked(row.id, $0) }) {
                ForEach(row.options.indices, id: \.self) { Text(row.options[$0]).tag($0) }
            }
            .pickerStyle(.menu)
            .labelsHidden()
        }
    }

    private var slider: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack {
                words
                Spacer(minLength: 8)
                value.monospacedDigit()
                if abs(row.value - row.initial) > 0.001 {
                    Button(tr("Restore"), systemImage: "arrow.counterclockwise") { K.prefs.moved(row.id, row.initial) }
                        .labelStyle(.iconOnly).buttonStyle(.borderless)
                }
            }
            SettingKnob(title: row.title, shown: row.shown, value: row.value, range: row.from...max(row.from + 0.001, row.to), step: row.step) { K.prefs.moved(row.id, $0) }
        }
    }

    private var link: some View {
        // Nella ricerca il nome della riga dice anche dove sta: `pagina#riga`.
        Button {
            let page = row.id.prefix { $0 != "#" }
            if page.count < row.id.count { Wanted.spot = row.id }
            nav.open(.prefs(String(page)))
        } label: {
            HStack {
                words
                Spacer(minLength: 8)
                if !row.shown.isEmpty { value }
                Image(systemName: "chevron.right").font(.footnote.weight(.semibold)).foregroundStyle(colors.onSurfaceVariant).accessibilityHidden(true)
            }
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
    }

    private var action: some View {
        Button { if row.confirm.isEmpty { K.prefs.pressed(row.id) } else { K.prefs.asking = row.id } } label: {
            HStack {
                words
                Spacer(minLength: 8)
                if !row.shown.isEmpty { value }
            }
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .confirmationDialog(row.title, isPresented: asking, titleVisibility: .visible) {
            Button(tr("Continue")) { K.prefs.pressed(row.id) }
            Button(tr("Cancel"), role: .cancel) {}
        } message: { Text(row.confirm) }
    }

    private var asking: Binding<Bool> {
        Binding { !row.confirm.isEmpty && K.prefs.asking == row.id } set: { if !$0, K.prefs.asking == row.id { K.prefs.asking = "" } }
    }

    /// Nello stesso ordine di `ICONS` nel motore.
    private static let pictures = ["natale", "ritratto", "fedele", "cuffie", "equalizzatore", "biscotto", "kappa", "nota", "primopiano", "classica"]

    private var icons: some View {
        VStack(alignment: .leading, spacing: 12) {
            words
            ScrollView(.horizontal) {
                HStack(spacing: 12) {
                    ForEach(Array(row.options.prefix(Self.pictures.count).enumerated()), id: \.offset) { i, name in
                        Button { K.prefs.picked(row.id, i) } label: { icon(i, name) }
                            .buttonStyle(.plain)
                            .accessibilityAddTraits(row.chosen == i ? .isSelected : [])
                    }
                }
                .padding(.vertical, 2)
            }
            .scrollIndicators(.hidden)
        }
    }

    private func icon(_ i: Int, _ name: String) -> some View {
        VStack(spacing: 6) {
            Image("anteprima-" + Self.pictures[i]).resizable().frame(width: 60, height: 60).clipShape(.rect(cornerRadius: 14))
                .overlay { if row.chosen == i { RoundedRectangle(cornerRadius: 14).stroke(colors.primary, lineWidth: 3) } }
            Text(name).font(.caption2).foregroundStyle(colors.onSurfaceVariant).lineLimit(1)
        }
        .frame(width: 72)
    }

    /// Le icone di iOS al posto di quelle di `Prefs.icons`, nello stesso ordine; si contano da 1.
    private static let symbols = [
        "gearshape.fill", "paintpalette.fill", "globe", "speaker.wave.2.fill", "quote.bubble.fill", "clock.arrow.circlepath", "icloud.fill",
        "arrow.down.circle.fill", "info.circle.fill", "headphones", "list.bullet", "house.fill", "square.stack.fill", "link", "person.2.fill",
        "airplayaudio", "desktopcomputer", "person.fill", "music.note", "play.fill", "waveform", "slider.vertical.3", "bell.fill",
        "music.note.list", "bubble.left.and.bubble.right.fill", "dot.radiowaves.left.and.right", "forward.fill", "music.quarternote.3", "music.mic",
    ]

    private static func icon(_ number: Int) -> String { symbols.indices.contains(number - 1) ? symbols[number - 1] : symbols[0] }
}

// MARK: I pezzi delle righe

struct SettingWords: View {
    let title: String
    var note = ""
    @Environment(\.colors) private var colors

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(title).foregroundStyle(colors.onSurface)
            if !note.isEmpty { Text(note).font(.footnote).foregroundStyle(colors.onSurfaceVariant) }
        }
        .multilineTextAlignment(.leading)
    }
}

/// L'interruttore segue il dito, poi torna a dire ciò che dice il motore: potrebbe non aver accettato.
private struct Flip<Words: View>: View {
    let on: Bool
    let set: (Bool) -> Void
    @ViewBuilder var words: Words
    @State private var wish: Bool?

    var body: some View {
        Toggle(isOn: Binding { wish ?? on } set: { wish = $0; set($0) }) { words }
            .task(id: wish) {
                guard wish != nil, (try? await Task.sleep(for: .seconds(0.7))) != nil else { return }
                wish = nil
            }
    }
}

/// Un cursore che manda il valore mentre lo si trascina, senza farselo spostare dalle risposte in ritardo.
struct SettingKnob: View {
    let title: String
    let shown: String
    let value: Double
    var range = 0.0...1
    var step = 0.0
    let move: (Double) -> Void
    @State private var now = 0.0
    @State private var held = false

    var body: some View {
        Slider(value: Binding { now } set: { slide($0) }, in: range, onEditingChanged: { held = $0 })
            .accessibilityLabel(title)
            .accessibilityValue(shown)
            .onChange(of: value, initial: true) { if !held { now = value } }
    }

    private func slide(_ to: Double) {
        let near = step > 0 ? range.lowerBound + ((to - range.lowerBound) / step).rounded() * step : to
        let new = min(range.upperBound, max(range.lowerBound, near))
        guard new != now else { return }
        now = new
        move(new)
    }
}

/// Una riga da scrivere col suo tasto. `empties`: si svuota dopo averla mandata.
struct SettingLine: View {
    let hint: String
    var given = ""
    var button = tr("Save")
    var secret = false
    var empties = false
    let done: (String) -> Void
    @State private var text = ""

    var body: some View {
        HStack(spacing: 10) {
            Group {
                if secret { SecureField(hint, text: $text) } else { TextField(hint, text: $text) }
            }
            .textFieldStyle(.roundedBorder)
            .textInputAutocapitalization(.never)
            .autocorrectionDisabled()
            .submitLabel(.done)
            .onSubmit(send)
            Button(button, action: send).buttonStyle(.borderless).fontWeight(.semibold).disabled(text == given)
        }
        .onChange(of: given, initial: true) { text = given }
    }

    private func send() {
        guard text != given else { return }
        done(text)
        if empties { text = "" }
    }
}

/// I colori pronti, gli stessi di `SEEDS` nel motore.
struct SettingSeeds: View {
    let chosen: Int
    let pick: (Int) -> Void

    private static let all: [UInt32] = [
        0x7A5AF0, 0x5C6BC0, 0x2196F3, 0x00ACC1, 0x009688, 0x43A047, 0x9E9D24, 0xF9A825, 0xF4511E, 0xE53935, 0xEC407A, 0x8D6E63,
    ]

    var body: some View {
        LazyVGrid(columns: Array(repeating: GridItem(), count: 6), spacing: 12) {
            ForEach(Self.all.indices, id: \.self) { i in
                let on = chosen == i
                Button { pick(i) } label: {
                    Color(hex: Self.all[i]).frame(width: 42, height: 42).clipShape(on ? AnyShape(Cookie(sides: 8, depth: 0.085)) : AnyShape(Circle()))
                        .overlay { if on { Image(systemName: "checkmark").font(.system(size: 16, weight: .bold)).foregroundStyle(.white) } }
                }
                .buttonStyle(.plain)
                .accessibilityLabel(trf("Color %@", i + 1))
                .accessibilityAddTraits(on ? .isSelected : [])
            }
        }
    }
}

import AVKit
import SwiftUI

/// Dove si sente la musica: qui, su una TV o una cassa, su un altro Kalulu.
struct DevicesDialog: View {
    @Environment(\.colors) private var colors
    @State private var address = ""
    @State private var code = ""

    var body: some View {
        let devices = K.devices
        SheetPage(title: tr("Devices")) {
            List {
                if !devices.problem.isEmpty { Text(devices.problem).foregroundStyle(colors.tertiary).glassRow(colors) }
                if !devices.pairing.kind.isEmpty { Section { pairing(devices.pairing) }.listRowBackground(colors.tertiaryContainer) }
                ForEach(devices.asking, id: \.id) { one in Section { asking(one) }.listRowBackground(colors.tertiaryContainer) }
                Section { here }.glassRow(colors)
                Section(tr("TVs and speakers")) { speakers }.glassRow(colors)
                Section(tr("Other Kalulu and Meld apps")) { others }.glassRow(colors)
            }
            .animation(.snappy, value: devices.pairing)
            .animation(.snappy, value: devices.asking)
        }
        .onAppear {
            // Il motore cerca le casse solo se sa che si guarda questa finestra.
            if K.nav.dialog != .devices { K.nav.dialog = .devices }
            devices.watch()
        }
        .onChange(of: devices.pairing.kind) { code = "" }
    }

    // MARK: Gli elenchi

    @ViewBuilder
    private var here: some View {
        let away = !K.devices.elsewhere.isEmpty
        row(K.Device(name: tr("This") + " " + K.look.here, note: away ? tr("Bring the music back here") : tr("Music is playing here"), kind: 1, active: !away)) { K.devices.here() }
        HStack(spacing: 12) {
            Image(systemName: "speaker.fill")
            HeldSlider(label: tr("Volume"), value: K.player.volume, set: { K.player.setVolume($0) })
            Image(systemName: "speaker.wave.3.fill")
            AirPlay(ink: colors.onSurfaceVariant, active: colors.primary).frame(width: 34, height: 34)
        }
        .foregroundStyle(colors.onSurfaceVariant)
    }

    @ViewBuilder
    private var speakers: some View {
        ForEach(K.devices.casts, id: \.id) { device in row(device) { K.devices.cast(device.id) } }
        if K.devices.casts.isEmpty {
            HStack(spacing: 12) {
                LoadingShape(size: 28)
                Text(tr("Looking around your home network…")).foregroundStyle(colors.onSurfaceVariant)
            }
        }
    }

    @ViewBuilder
    private var others: some View {
        let devices = K.devices
        Toggle(tr("Connect other Kalulu and Meld apps"), isOn: Binding { devices.enabled } set: { devices.enabled = $0; devices.setEnabled($0) })
        if devices.enabled {
            ForEach(devices.near, id: \.id) { device in row(device) { devices.choose(device.id) } }
            if devices.near.isEmpty { Text(tr("None for now")).foregroundStyle(colors.onSurfaceVariant) }
            HStack {
                TextField(tr("Address, if it doesn't show up"), text: $address)
                    .keyboardType(.numbersAndPunctuation)
                    .textInputAutocapitalization(.never)
                    .autocorrectionDisabled()
                    .onSubmit(connect)
                Button(tr("Pair"), action: connect).buttonStyle(.borderless).disabled(address.isEmpty)
            }
            if !devices.address.isEmpty {
                Text(tr("To type on the other one:") + " " + devices.address).font(.footnote).foregroundStyle(colors.onSurfaceVariant).textSelection(.enabled)
            }
        } else {
            Text(tr("Turn it on to move music from one device to another and control it from here. Both need the same account, or none.")).font(.footnote).foregroundStyle(colors.onSurfaceVariant)
        }
    }

    private func connect() {
        guard !address.isEmpty else { return }
        K.devices.connectTo(address)
    }

    private func row(_ device: K.Device, pick: @escaping () -> Void) -> some View {
        let icon = device.kind == 2 ? "hifispeaker.fill" : device.kind == 1 ? "iphone" : "desktopcomputer"
        return HStack(spacing: 8) {
            Button(action: pick) {
                HStack(spacing: 14) {
                    Image(systemName: icon).font(.system(size: 20)).foregroundStyle(device.active ? colors.primary : colors.onSurfaceVariant).frame(width: 30)
                    VStack(alignment: .leading, spacing: 1) {
                        Text(device.name).foregroundStyle(device.active ? colors.primary : colors.onSurface).fontWeight(device.active ? .semibold : .regular)
                        if !device.note.isEmpty { Text(device.note).font(.footnote).foregroundStyle(colors.onSurfaceVariant) }
                    }
                    Spacer(minLength: 0)
                    if device.busy { LoadingShape(size: 24) } else if device.active { Image(systemName: "checkmark").foregroundStyle(colors.primary) }
                }
                .contentShape(.rect)
            }
            .buttonStyle(.plain)
            .accessibilityAddTraits(device.active ? .isSelected : [])
            if device.paired {
                Button { K.devices.forget(device.id) } label: {
                    Image(systemName: "xmark").font(.system(size: 14, weight: .semibold)).foregroundStyle(colors.onSurfaceVariant).frame(width: 36, height: 36).contentShape(.rect)
                }
                .buttonStyle(.plain)
                .accessibilityLabel(tr("Forget") + " " + device.name)
            }
        }
    }

    // MARK: Abbinare

    /// Un altro dispositivo si vuole collegare: il codice deve essere lo stesso sui due schermi.
    private func asking(_ one: K.Asking) -> some View {
        VStack(alignment: .leading, spacing: 10) {
            Text(one.waiting ? tr("Confirm on") + " " + one.name : one.name + " " + tr("wants to connect")).fontWeight(.semibold)
            Text(one.code).font(.system(size: 30, weight: .bold).monospacedDigit())
            Text(tr("The other screen should show the same code")).font(.footnote)
            HStack(spacing: 8) {
                Spacer(minLength: 0)
                WideButton(one.waiting ? tr("Cancel") : tr("Decline"), icon: "xmark") { K.devices.answer(one.id, false) }
                if !one.waiting { WideButton(tr("It matches"), icon: "checkmark", main: true) { K.devices.answer(one.id, true) } }
            }
        }
        .foregroundStyle(colors.onTertiaryContainer)
        .padding(.vertical, 6)
    }

    /// Che cosa serve per collegarsi a una cassa Sendspin o a Music Assistant.
    private func pairing(_ it: K.Pairing) -> some View {
        VStack(alignment: .leading, spacing: 10) {
            Text(title(it)).fontWeight(.semibold)
            if it.kind == "show-code" { Text(it.text).font(.system(size: 30, weight: .bold).monospacedDigit()).textSelection(.enabled) }
            if it.kind == "show-token" { Text(it.text).font(.system(size: 12, design: .monospaced)).textSelection(.enabled) }
            Text(help(it)).font(.footnote)
            if it.rejected { Text(tr("That code isn't right: try again")).fontWeight(.semibold) }
            if it.kind == "code" || it.kind == "token" { answer(it) }
            HStack(spacing: 8) {
                Spacer(minLength: 0)
                WideButton(it.kind == "input" ? tr("Got it") : tr("Cancel"), icon: it.kind == "input" ? "checkmark" : "xmark") { K.devices.stopPairing() }
                if it.kind.hasPrefix("show-") { WideButton(tr("Copy"), icon: "doc.on.doc", main: true) { K.devices.copyCode() } }
            }
        }
        .foregroundStyle(colors.onTertiaryContainer)
        .padding(.vertical, 6)
    }

    private func answer(_ it: K.Pairing) -> some View {
        HStack(spacing: 8) {
            TextField(it.kind == "token" ? "SP:…" : it.digits == 8 ? "12345678" : "123456", text: $code)
                .keyboardType(it.kind == "token" ? .asciiCapable : .numberPad)
                .textInputAutocapitalization(.never)
                .autocorrectionDisabled()
                .onSubmit { send() }
                .padding(.horizontal, 16)
                .frame(height: 46)
                .background(colors.containerHighest, in: .capsule)
                .foregroundStyle(colors.onSurface)
                .accessibilityLabel(title(it))
            WideButton(tr("Pair"), icon: "link", main: true, action: send).disabled(code.isEmpty)
        }
    }

    private func send() {
        guard !code.isEmpty else { return }
        K.devices.sendCode(code)
    }

    private func title(_ it: K.Pairing) -> String {
        let what = switch it.kind {
        case "wait": tr("Confirm on")
        case "code": it.printed ? tr("Type the code printed on") : tr("Type the code given by")
        case "token": tr("Paste the pairing code of")
        case "input": tr("Choose Kalulu on")
        default: tr("Pair Kalulu on")
        }
        return what + " " + it.name
    }

    private func help(_ it: K.Pairing) -> String {
        switch it.kind {
        case "wait": it.text.isEmpty ? tr("Press its button, or do what its instructions say") : it.text
        case "code": it.printed ? tr("It's on the speaker or in its manual") : tr("It shows it or says it aloud")
        case "token": tr("It starts with SP: and comes with the speaker or its app")
        case "show-token": tr("Copy this code and paste it there, in this device's settings")
        case "show-code": tr("Type this code there, in this device's settings")
        default: tr("It's connected: now pick Kalulu there as the source to play")
        }
    }
}

/// Il tasto di iOS per AirPlay e Bluetooth.
private struct AirPlay: UIViewRepresentable {
    let ink: Color
    let active: Color

    func makeUIView(context: Context) -> AVRoutePickerView { AVRoutePickerView() }

    func updateUIView(_ view: AVRoutePickerView, context: Context) {
        view.tintColor = UIColor(ink)
        view.activeTintColor = UIColor(active)
    }
}

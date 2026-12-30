import SwiftUI

/// Un cursore che resta sotto al dito mentre il motore risponde. `step` si arrotonda qui: iOS disegnerebbe le tacche.
struct HeldSlider: View {
    let label: String
    let value: Double
    var range = 0.0...1.0
    var step = 0.01
    var shown: ((Double) -> String)?
    let set: (Double) -> Void
    @State private var held: Double?
    @State private var holding = false

    var body: some View {
        Slider(value: Binding { held ?? value } set: { move($0) }, in: range) { on in
            holding = on
            if !on { held = nil }
        }
        .onChange(of: value) { if !holding { held = nil } }
        .accessibilityLabel(label)
        .accessibilityValue(shown?(held ?? value) ?? "\(Int((held ?? value) * 100))%")
    }

    private func move(_ to: Double) {
        let rounded = min(range.upperBound, max(range.lowerBound, (to / step).rounded() * step))
        guard rounded != held else { return }
        held = rounded
        set(rounded)
    }
}

/// Un cursore col titolo, il valore scritto a destra e una spiegazione.
struct Fader: View {
    let title: String
    var note = ""
    let value: Double
    var range = 0.0...1.0
    var step = 0.01
    let shown: (Double) -> String
    let set: (Double) -> Void
    @Environment(\.colors) private var colors

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            HStack {
                Text(title).font(.system(size: 16, weight: .semibold)).foregroundStyle(colors.onSurface)
                Spacer()
                Text(shown(value)).font(.system(size: 16, weight: .bold).monospacedDigit()).foregroundStyle(colors.primary)
            }
            .accessibilityHidden(true)
            if !note.isEmpty { Text(note).font(.footnote).foregroundStyle(colors.onSurfaceVariant) }
            HeldSlider(label: title, value: value, range: range, step: step, shown: shown, set: set)
        }
    }
}

/// Un interruttore con la spiegazione sotto al titolo.
struct SwitchLine: View {
    let title: String
    let note: String
    @Binding var on: Bool
    @Environment(\.colors) private var colors

    var body: some View {
        Toggle(isOn: $on) {
            VStack(alignment: .leading, spacing: 2) {
                Text(title).font(.system(size: 16, weight: .semibold)).foregroundStyle(colors.onSurface)
                Text(note).font(.footnote).foregroundStyle(colors.onSurfaceVariant)
            }
        }
    }
}

struct TempoDialog: View {
    var body: some View {
        SheetPage(title: tr("Speed and pitch")) {
            ScrollView {
                Panel { TempoControls() }.padding(16)
            }
        }
    }
}

/// Velocità e tonalità: nella loro finestra e in fondo all'equalizzatore.
struct TempoControls: View {
    var body: some View {
        let sound = K.sound
        VStack(spacing: 16) {
            Fader(title: tr("Speed"), value: sound.speed, range: 0.5...2, step: 0.05) { String(format: "%.2f×", $0) } set: { sound.setSpeed($0) }
            Fader(title: tr("Pitch"), value: sound.pitch, range: -12...12, step: 1, shown: Self.semitones) { sound.setPitch($0) }
                .disabled(sound.linked)
                .opacity(sound.linked ? 0.5 : 1)
            SwitchLine(title: tr("Like a record"), note: tr("Pitch follows speed"), on: Binding { sound.linked } set: { sound.setLinked($0) })
            GlassEffectContainer(spacing: 8) {
                HStack(spacing: 8) {
                    preset(tr("Normal"), 1, linked: false)
                    preset("Slowed", 0.85, linked: true)
                    preset("Nightcore", 1.25, linked: true)
                }
            }
        }
    }

    private nonisolated static func semitones(_ pitch: Double) -> String {
        let tenths = (pitch * 10).rounded() / 10
        let number = tenths == tenths.rounded() ? String(Int(tenths)) : String(tenths)
        return (tenths > 0 ? "+" : "") + number + " " + tr("semitones")
    }

    private func preset(_ title: String, _ speed: Double, linked: Bool) -> some View {
        let sound = K.sound
        let same = abs(sound.speed - speed) < 0.001 && sound.linked == linked
        return WideButton(title, main: same && (linked || abs(sound.pitch) < 0.05), fills: true) {
            sound.setLinked(linked)
            sound.setSpeed(speed)
            if !linked { sound.setPitch(0) }
        }
    }
}

struct SleepDialog: View {
    var body: some View {
        SheetPage(title: tr("Sleep timer"), detents: [.large]) {
            ScrollView {
                SleepControls { K.nav.dialog = .none }.padding(16)
            }
        }
    }
}

/// Il timer: due rotelle, la fine del brano o della coda, e come ci si ferma.
struct SleepControls: View {
    var done: () -> Void = {}
    @Environment(\.colors) private var colors
    @State private var hours = K.sound.sleepMinutes / 60
    @State private var minutes = K.sound.sleepMinutes % 60
    /// Dove ci si ferma: 0 a tempo, 1 a fine brano, 2 a fine coda.
    @State private var stop = 0

    var body: some View {
        VStack(spacing: 18) {
            if K.sound.sleepLeft.isEmpty { choices } else { running }
        }
        .animation(.snappy, value: K.sound.sleepLeft.isEmpty)
        .animation(.snappy, value: stop)
    }

    @ViewBuilder
    private var running: some View {
        let left = K.sound.sleepLeft
        VStack(spacing: 6) {
            Image(systemName: "moon.stars.fill").font(.system(size: 44)).foregroundStyle(colors.primary)
            if left == tr("end of song") {
                Text(tr("End of the current song")).font(.system(size: 20, weight: .semibold))
            } else if left == tr("end of queue") {
                Text(tr("End of the playlist")).font(.system(size: 20, weight: .semibold))
            } else {
                Text(left).font(.system(size: 52, weight: .bold).monospacedDigit()).accessibilityLabel(tr("Left:") + " " + left)
            }
            if K.sound.sleepFade {
                Text(tr("The sound will fade during the last minute")).font(.footnote).foregroundStyle(colors.onSurfaceVariant)
            }
        }
        .foregroundStyle(colors.onSurface)
        .multilineTextAlignment(.center)
        .padding(.vertical, 24)
        WideButton(tr("Cancel timer"), icon: "xmark", main: true, fills: true) {
            K.sound.sleep(0)
            done()
        }
    }

    @ViewBuilder
    private var choices: some View {
        HStack(spacing: 0) {
            wheel(tr("Hours"), $hours, 24)
            wheel(tr("Minutes"), $minutes, 60)
        }
        .frame(height: 180)
        .opacity(stop == 0 ? 1 : 0.4)
        GlassEffectContainer(spacing: 8) {
            VStack(spacing: 8) {
                HStack(spacing: 8) {
                    ForEach([15, 30, 45, 60], id: \.self) { value in
                        WideButton("\(value)", fills: true) { withAnimation(.snappy) { (hours, minutes, stop) = (value / 60, value % 60, 0) } }
                            .accessibilityLabel(trf("%@ min", value))
                    }
                }
                HStack(spacing: 8) {
                    end(tr("End of song"), "music.note", 1)
                    end(tr("End of the playlist"), "list.bullet", 2)
                }
            }
        }
        Panel {
            VStack(spacing: 14) {
                SwitchLine(title: tr("Finish the song"), note: tr("When time runs out, lets the current song finish"), on: Binding { K.sound.sleepFinish } set: { K.sound.sleepFinish = $0 })
                    .disabled(stop != 0)
                SwitchLine(title: tr("Crossfade"), note: tr("Slowly lowers the volume during the last minute"), on: Binding { K.sound.sleepFade } set: { K.sound.sleepFade = $0 })
            }
        }
        WideButton(tr("Start"), icon: "moon.fill", main: true, fills: true, action: start).disabled(stop == 0 && hours + minutes == 0)
    }

    private func start() {
        if stop == 0 {
            let all = hours * 60 + minutes
            K.sound.sleepMinutes = all
            K.sound.sleep(all)
        } else {
            K.sound.sleep(-stop)
        }
        done()
    }

    private func wheel(_ title: String, _ value: Binding<Int>, _ count: Int) -> some View {
        VStack(spacing: 0) {
            Text(title).font(.system(size: 13)).foregroundStyle(colors.onSurfaceVariant).accessibilityHidden(true)
            Picker(title, selection: Binding { value.wrappedValue } set: { value.wrappedValue = $0; stop = 0 }) {
                ForEach(0..<count, id: \.self) { Text("\($0)").font(.system(size: 26, weight: .semibold)).tag($0) }
            }
            .pickerStyle(.wheel)
        }
    }

    private func end(_ title: String, _ icon: String, _ which: Int) -> some View {
        WideButton(title, icon: stop == which ? "checkmark" : icon, main: stop == which, fills: true) { stop = stop == which ? 0 : which }
            .accessibilityAddTraits(stop == which ? .isSelected : [])
    }
}

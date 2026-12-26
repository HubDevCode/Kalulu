import SwiftUI

/// I ruoli di Material 3, nell'ordine in cui li scrive `kalulu_palette`. Nascono dalla copertina e arrivano a tutte
/// le viste da `@Environment(\.colors)`: anche il vetro di iOS si tinge con questi.
struct Palette: Equatable {
    var primary, onPrimary, primaryContainer, onPrimaryContainer: Color
    var secondaryContainer, onSecondaryContainer: Color
    var tertiary, tertiaryContainer, onTertiaryContainer: Color
    var surface, containerLow, container, containerHigh, containerHighest: Color
    var onSurface, onSurfaceVariant, outlineVariant, primaryFixed: Color

    /// Il bagliore dietro alle testate.
    var glow: Color { primaryContainer.mix(with: surface, by: 0.66) }

    init(seed: UInt32, light: Bool, black: Bool, style: Int) {
        var raw = [UInt32](repeating: 0, count: Int(KALULU_ROLES))
        kalulu_palette(seed, light, black, Int32(style), &raw)
        let c = raw.map { Color(hex: $0) }
        (primary, onPrimary, primaryContainer, onPrimaryContainer) = (c[0], c[1], c[2], c[3])
        (secondaryContainer, onSecondaryContainer) = (c[4], c[5])
        (tertiary, tertiaryContainer, onTertiaryContainer) = (c[6], c[7], c[8])
        (surface, containerLow, container, containerHigh, containerHighest) = (c[9], c[10], c[11], c[12], c[13])
        (onSurface, onSurfaceVariant, outlineVariant, primaryFixed) = (c[14], c[15], c[16], c[17])
    }

    /// I colori tra cui si sceglie quando non vengono dalla copertina.
    static let seeds: [UInt32] = [
        0x7A5AF0, 0x5C6BC0, 0x2196F3, 0x00ACC1, 0x009688, 0x43A047, 0x9E9D24, 0xF9A825, 0xF4511E, 0xE53935, 0xEC407A, 0x8D6E63,
    ]
}

extension Color {
    init(hex: UInt32) {
        self.init(.sRGB, red: Double(hex >> 16 & 255) / 255, green: Double(hex >> 8 & 255) / 255, blue: Double(hex & 255) / 255)
    }
}

/// Le misure che si ripetono.
enum Radius {
    static let small: CGFloat = 16
    static let medium: CGFloat = 20
    static let panel: CGFloat = 24
    static let large: CGFloat = 28
    static let sheet: CGFloat = 32
}

extension EnvironmentValues {
    @Entry var colors = Palette(seed: Palette.seeds[0], light: false, black: false, style: 0)
}

/// Tiene la tavolozza pari alla copertina e alle scelte di chi usa l'app.
@Observable
final class Look {
    private(set) var palette = Palette(seed: Palette.seeds[0], light: false, black: false, style: 0)
    /// La stessa tavolozza, sempre scura: sopra al Canvas le scritte devono restare chiare.
    private(set) var night = Palette(seed: Palette.seeds[0], light: false, black: false, style: 0)
    private let prefs: Prefs
    private var cover: UInt32?
    private var systemIsLight = false

    init(prefs: Prefs) {
        self.prefs = prefs
        refresh(animated: false)
    }

    /// Quale aspetto chiedere a iOS; `nil` segue il telefono.
    var scheme: ColorScheme? {
        switch prefs.pick("mode") {
        case 0: nil
        case 1: .light
        default: .dark
        }
    }

    func system(isLight: Bool) {
        systemIsLight = isLight
        refresh()
    }

    @MainActor
    func follow(_ song: Song?) async {
        guard let song else { return }
        let color = await Covers.shared.mainColor(of: song)
        guard !Task.isCancelled else { return }
        cover = color
        refresh()
    }

    func refresh(animated: Bool = true) {
        let mode = prefs.pick("mode")
        let seed: UInt32 = if prefs.flag("material-you") {
            prefs.flag("dynamic") ? cover ?? Palette.seeds[0] : Palette.seeds[0]
        } else {
            Palette.seeds[min(prefs.pick("seed"), Palette.seeds.count - 1)]
        }
        let light = mode == 1 || mode == 0 && systemIsLight
        let new = Palette(seed: seed, light: light, black: mode == 3, style: prefs.pick("palette"))
        night = light ? Palette(seed: seed, light: false, black: false, style: prefs.pick("palette")) : new
        guard new != palette else { return }
        if animated {
            withAnimation(.easeInOut(duration: 0.3)) { palette = new }
        } else {
            palette = new
        }
    }
}

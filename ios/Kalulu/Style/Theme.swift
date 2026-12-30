import SwiftUI

/// I ruoli di Material 3, decisi dal motore. Nascono dalla copertina e arrivano a tutte
/// le viste da `@Environment(\.colors)`: anche il vetro di iOS si tinge con questi.
struct Palette: Equatable {
    var primary, onPrimary, primaryContainer, onPrimaryContainer: Color
    var secondaryContainer, onSecondaryContainer: Color
    var tertiary, tertiaryContainer, onTertiaryContainer: Color
    var surface, containerLow, container, containerHigh, containerHighest: Color
    var onSurface, onSurfaceVariant, outlineVariant, primaryFixed: Color

    /// Il bagliore dietro alle testate.
    var glow: Color { primaryContainer.mix(with: surface, by: 0.66) }

    init(_ k: K.Palette) {
        func ink(_ value: UInt32) -> Color { Color(hex: value) }
        (primary, onPrimary, primaryContainer, onPrimaryContainer) = (ink(k.primary), ink(k.onPrimary), ink(k.primaryContainer), ink(k.onPrimaryContainer))
        (secondaryContainer, onSecondaryContainer) = (ink(k.secondaryContainer), ink(k.onSecondaryContainer))
        (tertiary, tertiaryContainer, onTertiaryContainer) = (ink(k.tertiary), ink(k.tertiaryContainer), ink(k.onTertiaryContainer))
        (surface, containerLow, container) = (ink(k.surface), ink(k.containerLow), ink(k.container))
        (containerHigh, containerHighest) = (ink(k.containerHigh), ink(k.containerHighest))
        (onSurface, onSurfaceVariant) = (ink(k.onSurface), ink(k.onSurfaceVariant))
        (outlineVariant, primaryFixed) = (ink(k.outlineVariant), ink(k.primaryFixed))
    }

    /// Una tavolozza sempre scura, da un colore.
    init(dark seed: UInt32) {
        var c = [UInt32](repeating: 0, count: Int(KALULU_ROLES))
        kalulu_palette(seed, false, false, 0, &c)
        self.init(K.Palette(
            primary: c[0], onPrimary: c[1], primaryContainer: c[2], onPrimaryContainer: c[3], secondaryContainer: c[4], onSecondaryContainer: c[5],
            tertiary: c[6], tertiaryContainer: c[7], onTertiaryContainer: c[8], surface: c[9], containerLow: c[10], container: c[11],
            containerHigh: c[12], containerHighest: c[13], onSurface: c[14], onSurfaceVariant: c[15], outlineVariant: c[16], primaryFixed: c[17]
        ))
    }

    static let first = Palette(dark: 0x7A5AF0)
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
    @Entry var colors = Palette.first
}

/// Segue la tavolozza del motore, che la cambia con la copertina e con le scelte di chi usa l'app.
@Observable @MainActor
final class Look {
    private(set) var palette = Palette.first
    /// La stessa, sempre scura: sopra al Canvas le scritte devono restare chiare.
    private(set) var night = Palette.first
    private(set) var light = false

    /// Quale aspetto chiedere a iOS: quello che ha deciso il motore, che conosce la scelta e il telefono.
    var scheme: ColorScheme { light ? .light : .dark }

    func follow(_ k: K.Palette) {
        // Prima che arrivi dal motore è tutta a zero.
        guard k.primary != 0 else { return }
        let c = k.surface
        let isLight = (c >> 16 & 255) + (c >> 8 & 255) + (c & 255) > 384
        withAnimation(.easeInOut(duration: 0.3)) {
            palette = Palette(k)
            night = isLight ? Palette(dark: k.primary) : palette
            light = isLight
        }
    }

    /// Se il telefono è scuro: si guarda lo schermo e non la finestra, che può avere un aspetto imposto da noi.
    static var phoneIsDark: Bool {
        let scene = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.first
        return scene?.screen.traitCollection.userInterfaceStyle != .light
    }
}

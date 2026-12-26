import SwiftUI

/// Il vetro è quello di iOS 26, tinto coi colori della copertina. Sta solo sui comandi che galleggiano: le liste
/// restano piene come nel Kalulu di sempre, altrimenti il vetro non avrebbe niente da far vedere sotto.
extension View {
    func glass(_ tint: Color? = nil, touch: Bool = true, in shape: some Shape = Capsule()) -> some View {
        glassEffect(.regular.tint(tint).interactive(touch), in: shape)
    }

    /// Il fondo di una pagina.
    func page(_ colors: Palette) -> some View {
        scrollContentBackground(.hidden)
            .background(colors.surface.ignoresSafeArea())
    }

    /// Le finestre dal basso: il vetro lo mette iOS, qui solo la tinta della copertina.
    func sheetStyle(_ detents: Set<PresentationDetent> = [.medium, .large]) -> some View {
        modifier(SheetStyle(detents: detents))
    }
}

private struct SheetStyle: ViewModifier {
    let detents: Set<PresentationDetent>
    @Environment(\.colors) private var colors

    func body(content: Content) -> some View {
        content
            .scrollContentBackground(.hidden)
            .containerBackground(.clear, for: .navigation)
            .presentationDetents(detents)
            .presentationDragIndicator(.visible)
            .tint(colors.primary)
    }
}

/// Un tasto tondo di vetro.
struct RoundButton: View {
    let label: String
    let icon: String
    var size: CGFloat = 44
    var on = false
    let action: () -> Void
    @Environment(\.colors) private var colors

    init(_ label: String, icon: String, size: CGFloat = 44, on: Bool = false, action: @escaping () -> Void) {
        (self.label, self.icon, self.size, self.on, self.action) = (label, icon, size, on, action)
    }

    var body: some View {
        Button(action: action) {
            Image(systemName: icon)
                .font(.system(size: size * 0.4, weight: .semibold))
                .foregroundStyle(on ? colors.onPrimary : colors.onSurface)
                .frame(width: size, height: size)
                .contentTransition(.symbolEffect(.replace))
        }
        .buttonStyle(.plain)
        .glass(on ? colors.primary : nil, in: Circle())
        .accessibilityLabel(label)
        .accessibilityAddTraits(on ? .isSelected : [])
    }
}

/// Un tasto con la scritta: pieno se è quello che conta, di vetro altrimenti.
struct WideButton: View {
    let text: String
    var icon: String?
    var main = false
    var fills = false
    let action: () -> Void
    @Environment(\.colors) private var colors

    init(_ text: String, icon: String? = nil, main: Bool = false, fills: Bool = false, action: @escaping () -> Void) {
        (self.text, self.icon, self.main, self.fills, self.action) = (text, icon, main, fills, action)
    }

    var body: some View {
        Button(action: action) {
            HStack(spacing: 8) {
                if let icon { Image(systemName: icon) }
                Text(text).lineLimit(1)
            }
            .font(.system(size: 15, weight: .semibold))
            .foregroundStyle(main ? colors.onPrimary : colors.onSurface)
            .padding(.horizontal, 18)
            .frame(maxWidth: fills ? .infinity : nil, minHeight: 46)
        }
        .buttonStyle(.plain)
        .glass(main ? colors.primary : nil)
    }
}

struct Choice<ID: Hashable>: Identifiable {
    let id: ID
    let title: String

    init(_ id: ID, _ title: String) { (self.id, self.title) = (id, title) }
}

/// Le scelte in fila che scorrono di lato.
struct Chips<ID: Hashable>: View {
    let options: [Choice<ID>]
    @Binding var chosen: ID
    @Environment(\.colors) private var colors

    var body: some View {
        ScrollView(.horizontal) {
            GlassEffectContainer(spacing: 8) {
                HStack(spacing: 8) {
                    ForEach(options) { option in
                        let on = option.id == chosen
                        Button {
                            withAnimation(.snappy) { chosen = option.id }
                        } label: {
                            Text(option.title)
                                .font(.system(size: 14, weight: .semibold))
                                .foregroundStyle(on ? colors.onSecondaryContainer : colors.onSurface)
                                .padding(.horizontal, 16)
                                .frame(height: 38)
                        }
                        .buttonStyle(.plain)
                        .glass(on ? colors.secondaryContainer : nil)
                        .accessibilityAddTraits(on ? .isSelected : [])
                    }
                }
                .padding(.horizontal, 16)
            }
        }
        .scrollIndicators(.hidden)
        .scrollClipDisabled()
    }
}

/// Un riquadro pieno con gli angoli tondi.
struct Panel<Content: View>: View {
    var padding: CGFloat = 16
    @ViewBuilder var content: Content
    @Environment(\.colors) private var colors

    var body: some View {
        content
            .padding(padding)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(colors.container, in: .rect(cornerRadius: Radius.panel))
    }
}

/// Il titolo di una sezione, con ciò che si può fare a destra.
struct Heading<Trailing: View>: View {
    var label: String?
    let title: String
    @ViewBuilder var trailing: Trailing
    @Environment(\.colors) private var colors

    var body: some View {
        HStack(alignment: .center, spacing: 8) {
            VStack(alignment: .leading, spacing: 2) {
                if let label { Text(label).font(.system(size: 13)).foregroundStyle(colors.onSurfaceVariant) }
                Text(title).font(.system(size: 24, weight: .bold)).foregroundStyle(colors.primary)
            }
            .accessibilityElement(children: .combine)
            .accessibilityAddTraits(.isHeader)
            Spacer(minLength: 0)
            trailing
        }
        .padding(.horizontal, 16)
    }
}

extension Heading where Trailing == EmptyView {
    init(label: String? = nil, _ title: String) {
        self.init(label: label, title: title) { EmptyView() }
    }
}

/// Quando non c'è ancora niente: il coniglio e due parole.
struct Nothing: View {
    let title: String
    var note = ""
    @Environment(\.colors) private var colors

    var body: some View {
        VStack(spacing: 10) {
            Bunny(ink: colors.onSurfaceVariant.opacity(0.6)).frame(width: 150)
            Text(title).font(.system(size: 17, weight: .semibold)).foregroundStyle(colors.onSurface)
            if !note.isEmpty { Text(note).font(.system(size: 14)).foregroundStyle(colors.onSurfaceVariant) }
        }
        .multilineTextAlignment(.center)
        .padding(32)
        .frame(maxWidth: .infinity)
    }
}

import SwiftUI

/// Le finestre dal basso si aprono da chi sta più in alto: la pagina, il lettore o la configurazione iniziale.
private struct Sheets: ViewModifier {
    let when: Bool
    @Environment(Nav.self) private var nav

    func body(content: Content) -> some View {
        content.bottomSheet(item: Binding { when ? nav.sheet : nil } set: { if when { nav.sheet = $0 } }) { SheetView(sheet: $0) }
    }
}

extension View {
    func sheets(when: Bool) -> some View { modifier(Sheets(when: when)) }
}

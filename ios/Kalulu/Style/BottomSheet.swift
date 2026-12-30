import SwiftUI

/// Quanto può essere alta una finestra dal basso.
enum SheetHeight: Hashable {
    case medium, large, fraction(Double), height(CGFloat)

    fileprivate func points(of screen: CGFloat, room: CGFloat) -> CGFloat {
        let wish: CGFloat = switch self {
        case .medium: screen * 0.5
        case .large: room
        case let .fraction(part): screen * part
        case let .height(points): points
        }
        // Col telefono coricato mezzo schermo non basta a niente.
        return screen < 500 ? room : min(wish, room)
    }
}

/// Le finestre di iOS 26 a mezza altezza galleggiano staccate dai bordi e non c'è modo di impedirlo. Queste si usano
/// come `.sheet` ma toccano i lati e il fondo, e sono tonde solo sopra. Stanno in una pagina trasparente di iOS:
/// così coprono tutto, anche il lettore, e `dismiss` le chiude.
extension View {
    func bottomSheet<Item: Identifiable, Page: View>(item: Binding<Item?>, @ViewBuilder content: @escaping (Item) -> Page) -> some View {
        modifier(BottomSheet(item: item, page: content))
    }

    func bottomSheet<Page: View>(isPresented: Binding<Bool>, @ViewBuilder content: @escaping () -> Page) -> some View {
        bottomSheet(item: Binding { isPresented.wrappedValue ? Only() : nil } set: { isPresented.wrappedValue = $0 != nil }) { _ in content() }
    }

    /// Le altezze a cui può fermarsi: le dice la pagina che c'è dentro.
    func sheetHeights(_ heights: Set<SheetHeight>) -> some View { preference(key: Heights.self, value: heights) }
}

private struct Only: Identifiable { let id = 0 }

private struct Heights: PreferenceKey {
    static let defaultValue: Set<SheetHeight>? = nil
    static func reduce(value: inout Set<SheetHeight>?, nextValue: () -> Set<SheetHeight>?) { value = nextValue() ?? value }
}

private extension EnvironmentValues {
    /// La finestra che sta sotto se ne va: quella sopra la segue.
    @Entry var sheetLeaving = false
}

private struct BottomSheet<Item: Identifiable, Page: View>: ViewModifier {
    @Binding var item: Item?
    let page: (Item) -> Page
    /// Ciò che si vede: resta anche mentre scende.
    @State private var held: Item?

    func body(content: Content) -> some View {
        content
            .fullScreenCover(isPresented: Binding { held != nil } set: { if !$0 { item = nil } }) {
                Room(item: $item, held: $held, page: page).presentationBackground(.clear)
            }
            .onChange(of: item?.id, initial: true) {
                if held == nil, let item { still { held = item } }
            }
    }
}

/// La pagina trasparente va e viene senza muoversi: si muove solo la finestra.
private func still(_ change: () -> Void) {
    var quiet = Transaction()
    quiet.disablesAnimations = true
    withTransaction(quiet, change)
}

private struct Room<Item: Identifiable, Page: View>: View {
    @Binding var item: Item?
    @Binding var held: Item?
    let page: (Item) -> Page
    @Environment(\.colors) private var colors
    @Environment(\.sheetLeaving) private var leaving
    @Environment(\.accessibilityReduceMotion) private var calm
    @Environment(\.accessibilityReduceTransparency) private var solid
    @State private var heights: Set<SheetHeight> = [.medium, .large]
    /// A quale altezza è ferma, dalla più bassa.
    @State private var level = 0
    @State private var risen = false
    /// Di quanto la tira giù il dito.
    @State private var pull: CGFloat = 0
    @State private var grip = Grip()

    var body: some View {
        // Con la tastiera lo spazio si accorcia da sé e la finestra le sale sopra.
        GeometryReader { area in
            let stops = rests(in: area)
            let rest = stops[min(level, stops.count - 1)]
            let wish = min(rest - pull, stops[stops.count - 1])
            let height = max(wish, stops[0])
            let drop = height - wish
            let under = area.safeAreaInsets.bottom + 80
            let slide = risen || calm ? drop : height + under
            ZStack(alignment: .bottom) {
                shade(1 - Double(drop / stops[0]), top: area.safeAreaInsets.top + area.size.height - height)
                panel(stops, rest: rest, under: under)
                    .frame(maxWidth: 640)
                    .frame(height: height)
                    .offset(y: slide)
                    .opacity(risen || !calm ? 1 : 0)
            }
            .frame(width: area.size.width, height: area.size.height, alignment: .bottom)
        }
        .onAppear { if item == nil { still { held = nil } } else { withAnimation(motion) { risen = true } } }
        .onChange(of: item?.id) { follow() }
        .onChange(of: leaving) { if leaving { item = nil } }
    }

    private var motion: Animation { calm ? .easeOut(duration: 0.2) : .spring(duration: 0.42, bounce: 0.14) }

    private func rests(in area: GeometryProxy) -> [CGFloat] {
        let screen = area.size.height + area.safeAreaInsets.top + area.safeAreaInsets.bottom
        let room = max(1, area.size.height - 10)
        let all = Set(heights.map { $0.points(of: screen, room: room) }).sorted()
        return all.isEmpty ? [room] : all
    }

    /// Il fondo scuro: toccarlo chiude. Chi ascolta lo schermo ha la maniglia, e il gesto per tornare indietro.
    private func shade(_ part: Double, top: CGFloat) -> some View {
        Color.black.opacity(risen ? 0.45 * max(0, part) : 0)
            .contentShape(.rect)
            .ignoresSafeArea()
            // I vuoti della finestra lasciano passare il tocco: conta solo quello che cade sopra di lei.
            .onTapGesture(coordinateSpace: .global) { if risen, $0.y < top { item = nil } }
            .accessibilityHidden(true)
    }

    private func panel(_ stops: [CGFloat], rest: CGFloat, under: CGFloat) -> some View {
        ZStack {
            if let held {
                page(held)
                    .environment(\.sheetLeaving, item == nil)
                    .id(held.id)
                    .transition(.asymmetric(insertion: .opacity, removal: .identity))
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .scrollContentBackground(.hidden)
        .tint(colors.primary)
        .onPreferenceChange(Heights.self) { [$heights, motion, risen] new in
            withAnimation(risen ? motion : nil) { $heights.wrappedValue = new ?? [.medium, .large] }
        }
        .clipShape(Lid())
        .overlay(alignment: .top) { handle(stops.count) }
        // Il vetro continua sotto al bordo dello schermo, anche quando la molla la fa saltare un po' più su.
        .background { pane.padding(.bottom, -under).accessibilityHidden(true) }
        .background {
            Handle(grip: grip, grows: rest < stops[stops.count - 1]) { pull = $0 } ended: { release(stops, from: rest, speed: $0) }
        }
        .accessibilityElement(children: .contain)
        .accessibilityAction(.escape) { item = nil }
    }

    private var pane: some View {
        let shape = UnevenRoundedRectangle(topLeadingRadius: Radius.sheet, topTrailingRadius: Radius.sheet)
        return ZStack {
            if solid { shape.fill(colors.container) } else { Color.clear.glass(colors.surface.opacity(0.55), touch: false, in: shape) }
        }
    }

    private func handle(_ count: Int) -> some View {
        Capsule()
            .fill(colors.onSurfaceVariant.opacity(0.5))
            .frame(width: 36, height: 5)
            .padding(.top, 6)
            .allowsHitTesting(false)
            .accessibilityElement()
            .accessibilityLabel(tr("Close"))
            .accessibilityAddTraits(.isButton)
            .accessibilityAction { item = nil }
            .accessibilityAdjustableAction { way in
                let next = way == .increment ? level + 1 : level - 1
                withAnimation(motion) { level = min(max(0, next), count - 1) }
            }
    }

    /// Lasciata, va all'altezza più vicina a dove la spinta la porterebbe, o se ne va.
    private func release(_ stops: [CGFloat], from rest: CGFloat, speed: CGFloat) {
        let end = rest - pull - speed * 0.2
        guard end > stops[0] * 0.55 else { return item = nil }
        let near = stops.indices.min { abs(stops[$0] - end) < abs(stops[$1] - end) } ?? 0
        withAnimation(motion) { (level, pull) = (near, 0) }
    }

    /// Un'altra finestra prende il posto di questa senza richiuderla; senza più niente da mostrare scende.
    private func follow() {
        if let item {
            withAnimation(motion) {
                if held?.id != item.id { level = 0 }
                (held, pull, risen) = (item, 0, true)
            }
        } else {
            grip.host?.view.endEditing(true)
            withAnimation(motion, completionCriteria: .logicallyComplete) { risen = false } completion: { Task { await leave() } }
        }
    }

    /// Ciò che nel frattempo iOS ha aperto qui sopra (condividi, i file, un sito) se ne andrebbe con lei: prima finisce.
    private func leave() async {
        while item == nil, grip.host?.presentedViewController != nil { try? await Task.sleep(for: .seconds(0.2)) }
        if item == nil, !risen { still { held = nil } }
    }
}

/// Taglia in alto a tondo e lascia passare ciò che scorre dietro alla barra di casa.
private struct Lid: Shape {
    func path(in rect: CGRect) -> Path {
        let tall = CGRect(x: rect.minX, y: rect.minY, width: rect.width, height: rect.height + 400)
        return UnevenRoundedRectangle(topLeadingRadius: Radius.sheet, topTrailingRadius: Radius.sheet).path(in: tall)
    }
}

/// Dice al dito dov'è la finestra.
private struct Handle: UIViewRepresentable {
    let grip: Grip
    /// Se può salire ancora.
    let grows: Bool
    let moved: (CGFloat) -> Void
    let ended: (CGFloat) -> Void

    func makeUIView(context: Context) -> Place {
        let place = Place()
        place.isUserInteractionEnabled = false
        place.grip = grip
        grip.place = place
        return place
    }

    func updateUIView(_ place: Place, context: Context) { (grip.grows, grip.moved, grip.ended) = (grows, moved, ended) }

    final class Place: UIView {
        weak var grip: Grip?

        override func didMoveToWindow() {
            super.didMoveToWindow()
            if window != nil { grip?.hold(self) }
        }
    }
}

/// Il dito che trascina la finestra, da ogni suo punto: le liste scorrono solo quando a lei non serve.
@MainActor
private final class Grip: NSObject, UIGestureRecognizerDelegate {
    var grows = false
    var moved: (CGFloat) -> Void = { _ in }
    var ended: (CGFloat) -> Void = { _ in }
    weak var place: UIView?
    /// La pagina trasparente.
    private(set) weak var host: UIViewController?
    private weak var touched: UIView?
    private var since: TimeInterval = 0

    func hold(_ place: UIView) {
        var above: UIResponder? = place
        while let one = above, !(one is UIViewController) { above = one.next }
        guard host == nil, let page = above as? UIViewController else { return }
        host = page
        page.view.accessibilityViewIsModal = true
        let pan = UIPanGestureRecognizer(target: self, action: #selector(drag))
        pan.maximumNumberOfTouches = 1
        pan.delegate = self
        page.view.addGestureRecognizer(pan)
    }

    @objc private func drag(_ pan: UIPanGestureRecognizer) {
        switch pan.state {
        case .began: pan.setTranslation(.zero, in: pan.view)
        case .changed: moved(pan.translation(in: pan.view).y)
        case .ended: ended(pan.velocity(in: pan.view).y)
        case .cancelled, .failed: ended(0)
        default: break
        }
    }

    func gestureRecognizer(_ pan: UIGestureRecognizer, shouldReceive touch: UITouch) -> Bool {
        (touched, since) = (touch.view, touch.timestamp)
        guard let place else { return false }
        return touch.location(in: place).y >= 0
    }

    func gestureRecognizerShouldBegin(_ gesture: UIGestureRecognizer) -> Bool {
        guard let pan = gesture as? UIPanGestureRecognizer else { return false }
        let speed = pan.velocity(in: pan.view)
        guard abs(speed.y) > abs(speed.x), speed.y > 0 || grows else { return false }
        var above = touched
        while let view = above {
            above = view.superview
            if view is UIPickerView { return false }
            guard let scroll = view as? UIScrollView else { continue }
            if scroll.contentOffset.y > 1 - scroll.adjustedContentInset.top { return false }
            // In una lista chi tiene premuto, o la sta modificando, sposta una riga.
            if let list = scroll as? UICollectionView, list.isEditing || ProcessInfo.processInfo.systemUptime - since > 0.4 { return false }
        }
        return true
    }

    /// Le liste aspettano di sapere se il dito vuole la finestra: lo si decide appena si muove.
    func gestureRecognizer(_ pan: UIGestureRecognizer, shouldBeRequiredToFailBy other: UIGestureRecognizer) -> Bool {
        other is UIPanGestureRecognizer && other.view is UIScrollView
    }
}

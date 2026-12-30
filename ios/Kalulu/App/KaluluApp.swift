import SwiftUI

/// Gira lo schermo quando lo chiede il motore, e gli passa le ultime parole.
final class Delegate: NSObject, UIApplicationDelegate {
    func application(_ app: UIApplication, supportedInterfaceOrientationsFor window: UIWindow?) -> UIInterfaceOrientationMask { Turning.allowed }
    func applicationWillTerminate(_ app: UIApplication) { kalulu_save() }
}

@main
struct KaluluApp: App {
    @UIApplicationDelegateAdaptor(Delegate.self) private var delegate
    @Environment(\.scenePhase) private var phase
    @State private var look = Look()
    @State private var nav = Nav()
    @State private var player = Player()
    @State private var started = false

    init() {
        Phone.model = UIDevice.current.name
        _ = Playing.shared
        Bridge.start(dark: UITraitCollection.current.userInterfaceStyle != .light)
    }

    var body: some Scene {
        WindowGroup {
            ZStack {
                if Life.shared.ready { Root() }
                if !started { Splash().transition(.opacity.combined(with: .scale(scale: 1.1))).zIndex(1) }
            }
            .environment(look)
            .environment(nav)
            .environment(player)
            .environment(\.colors, look.palette)
            .tint(look.palette.primary)
            .preferredColorScheme(look.scheme)
            .onChange(of: K.colors.to, initial: true) { _, to in look.follow(to) }
            .onChange(of: phase, initial: true) { _, phase in
                kalulu_seen(phase == .active)
                if phase == .active { kalulu_dark(Look.phoneIsDark) }
                if phase == .background { kalulu_save() }
            }
            .onOpenURL { Bridge.tell("link", $0.absoluteString) }
            .task(id: Life.shared.ready) {
                guard Life.shared.ready, !started else { return }
                // La storia del coniglio dura così: tagliarla a metà si vedrebbe.
                try? await Task.sleep(for: .seconds(K.look.minimal ? 0.2 : 2.7))
                withAnimation(.easeInOut(duration: 0.45)) { started = true }
                #if targetEnvironment(simulator)
                await Prova.walk(nav, player)
                #endif
            }
        }
    }
}

/// Il coniglio che saluta mentre Kalulu si prepara.
private struct Splash: View {
    @Environment(\.colors) private var colors

    var body: some View {
        ZStack {
            LinearGradient(colors: [colors.glow, colors.surface], startPoint: .top, endPoint: .bottom).ignoresSafeArea()
            VStack(spacing: 24) {
                Greeting(ink: colors.primary).frame(width: 300)
                Image("logo").renderingMode(.template).resizable().scaledToFit().frame(height: 28).foregroundStyle(colors.onSurface)
                if !Life.shared.problem.isEmpty { Text(Life.shared.problem).font(.footnote).foregroundStyle(colors.onSurfaceVariant).multilineTextAlignment(.center).padding(24) }
            }
        }
        .accessibilityElement(children: .combine)
        .accessibilityLabel("Kalulu")
    }
}

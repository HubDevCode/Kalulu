import AVFoundation
import CoreMotion
import UIKit

/// Ciò che il motore chiede al telefono: le stesse domande che su Android trovano risposta in `Main.java`.
/// Arrivano da thread qualunque e non aspettano mai la grafica.
enum Phone {
    /// Come si presentano le pagine web: il motore e la pagina devono dire la stessa cosa.
    static let agent = "Mozilla/5.0 (iPhone; CPU iPhone OS 18_7 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.1 Mobile/15E148 Safari/604.1"

    static func main(_ job: @escaping @MainActor () -> Void) { DispatchQueue.main.async { MainActor.assumeIsolated(job) } }

    private static func fields(_ text: String) -> [String: Any] {
        (try? JSONSerialization.jsonObject(with: Data(text.utf8))) as? [String: Any] ?? [:]
    }

    static func json(_ value: Any) -> String {
        (try? JSONSerialization.data(withJSONObject: value, options: .fragmentsAllowed)).map { String(decoding: $0, as: UTF8.self) } ?? "null"
    }

    /// Un percorso del motore parte dalla cartella dell'app.
    static func file(_ path: String) -> URL {
        path.hasPrefix("/") ? URL(filePath: path) : URL(filePath: NSHomeDirectory()).appending(path: path)
    }

    static func answer(_ what: String, _ text: String) -> String? {
        let on = !text.isEmpty
        switch what {
        case "language": return Locale.preferredLanguages.first ?? "en"
        case "model": return model
        case "agent": return agent
        // Gli scaricati stanno con le cose di Kalulu; la musica di chi usa il telefono nella cartella che si vede in File.
        case "folders": return json(["downloads": "", "music": "Documents", "received": ""])
        case "listen", "calm", "ground", "bars", "background", "tree-forget": return "ok"
        case "session": return Sound.play() ? "ok" : nil
        case "latency": return Sound.latency
        case "ear-open": return Ear.shared.open(rate: Double(text) ?? 48000) ? "ok" : nil
        case "ear-close": Ear.shared.close()
        case "now": let now = fields(text); main { Playing.shared.show(now) }
        case "film-shape": return Animated.shape
        case "film": let film = fields(text); main { Playing.shared.film(film) }
        case "film-next": let film = fields(text); main { Playing.shared.next(film) }
        case "choices": let now = fields(text); main { Playing.shared.choices = now }
        case "icon": main { icon(text) }
        case "awake": main { UIApplication.shared.isIdleTimerDisabled = on }
        case "buzz": main { UIImpactFeedbackGenerator(style: .medium).impactOccurred() }
        case "tilt": main { Tilt.shared.listen(on) }
        case "turn": main { Turning.set(wide: on) }
        case "copy": main { UIPasteboard.general.string = text }
        case "copy-picture": main { UIPasteboard.general.image = UIImage(contentsOfFile: file(text).path) }
        case "open": guard let url = URL(string: text) else { return nil }; main { UIApplication.shared.open(url) }
        case "share": main { Files.give([text]) }
        case "share-file", "share-story": give(file(text))
        // iOS non lascia installare da dentro: il pacchetto si passa all'app con cui si è installato Kalulu.
        case "install": if let path = fields(text)["file"] as? String { give(file(path)) }
        case "share-app": main { Files.give([URL(string: "https://github.com/HubDevCode/Kalulu/releases")!]) }
        case "notification-settings": main { UIApplication.shared.open(URL(string: UIApplication.openNotificationSettingsURLString)!) }
        case "pick": let order = fields(text); main { Files.shared.pick(order) }
        case "deliver": return Files.deliver(fields(text)) ? "ok" : nil
        case "tree-list": return Trees.list(text)
        case "tree-put": let job = fields(text); return Trees.put(job) ? "ok" : nil
        case "tree-remove": let job = fields(text); return Trees.remove(job) ? "ok" : nil
        case "tree-bring": return Trees.bring(text)
        case "allowed": return allowed(text) ? "ok" : nil
        case "permission": return permission(text) ? "ok" : nil
        case "page-open": main { HiddenPage.shared.open(text) }
        case "page-run": main { HiddenPage.shared.run(text) }
        case "page-close": main { HiddenPage.shared.close() }
        case "site-open": let order = fields(text); main { SitePage.open(order) }
        case "site-close": main { SitePage.close() }
        case "eye-open": Eye.shared.open()
        case "eye-torch": Eye.shared.light(on)
        case "eye-close": Eye.shared.close()
        default: return nil
        }
        return "ok"
    }

    /// Il nome dell'iPhone, com'è scritto nelle impostazioni o almeno il modello. Si legge una volta, all'avvio.
    nonisolated(unsafe) static var model = "iPhone"

    /// La copia resta: chi la riceve può metterci un po' a prenderla.
    private static func give(_ from: URL) {
        let copy = URL.temporaryDirectory.appending(path: from.lastPathComponent)
        try? FileManager.default.removeItem(at: copy)
        guard (try? FileManager.default.copyItem(at: from, to: copy)) != nil else { return }
        main { Files.give([copy]) }
    }

    @MainActor private static func icon(_ name: String) {
        let wanted = name.isEmpty || name == "natale" ? nil : "icona-" + name
        // Cambiandola iOS mostra un avviso: solo se è davvero un'altra.
        guard UIApplication.shared.supportsAlternateIcons, UIApplication.shared.alternateIconName != wanted else { return }
        UIApplication.shared.setAlternateIconName(wanted)
    }

    private static func allowed(_ what: String) -> Bool {
        switch what {
        case "microphone": AVAudioApplication.shared.recordPermission == .granted
        case "camera": AVCaptureDevice.authorizationStatus(for: .video) == .authorized
        default: true
        }
    }

    /// Vero se si può già; altrimenti lo chiede iOS, e la risposta arriva come notizia.
    private static func permission(_ what: String) -> Bool {
        if allowed(what) { return true }
        #if targetEnvironment(simulator)
        // Non ha una fotocamera, e la domanda resterebbe davanti a tutto il resto della prova.
        if what == "camera" { return false }
        #endif
        let done: @Sendable (Bool) -> Void = { Bridge.tell("permission", what + ($0 ? ":ok" : ":no")) }
        if what == "microphone" { AVAudioApplication.requestRecordPermission(completionHandler: done) } else { AVCaptureDevice.requestAccess(for: .video, completionHandler: done) }
        return false
    }

    /// Chi può mostrare qualcosa adesso: la finestra più in alto.
    @MainActor static var top: UIViewController? {
        let scenes = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
        var top = scenes.flatMap(\.windows).first { $0.isKeyWindow }?.rootViewController
        while let next = top?.presentedViewController, !next.isBeingDismissed { top = next }
        return top
    }
}

/// Di quanti gradi è inclinato il telefono rispetto a come lo si tiene di solito.
@MainActor
final class Tilt {
    static let shared = Tilt()
    private let motion = CMMotionManager()
    private var rest: (Double, Double)?
    private var (x, y) = (0.0, 0.0)
    private var said = (0.0, 0.0)

    func listen(_ on: Bool) {
        guard motion.isDeviceMotionAvailable, on != motion.isDeviceMotionActive else { return }
        guard on else { return motion.stopDeviceMotionUpdates() }
        (rest, x, y, said) = (nil, 0, 0, (0, 0))
        motion.deviceMotionUpdateInterval = 1 / 60
        motion.startDeviceMotionUpdates(to: .main) { [weak self] news, _ in
            guard let gravity = news?.gravity else { return }
            // Android misura al contrario di iOS.
            MainActor.assumeIsolated { self?.move(right: -gravity.x, up: -gravity.y) }
        }
    }

    private func move(right: Double, up: Double) {
        var rest = self.rest ?? (up, right)
        rest.0 += (up - rest.0) * 0.012
        rest.1 += (right - rest.1) * 0.012
        self.rest = rest
        // Subito sensibile, poi sempre meno.
        x += (16 * tanh((up - rest.0) * 2.4) - x) * 0.3
        y += (16 * tanh((rest.1 - right) * 2.4) - y) * 0.3
        guard abs(x - said.0) + abs(y - said.1) > 0.12 else { return }
        said = (x, y)
        Bridge.tell("tilt", String(format: "%.2f %.2f", locale: Locale(identifier: "en_US_POSIX"), x, y))
    }
}

/// Da che parte può girarsi lo schermo: in piedi, e di lato solo per i video.
@MainActor
enum Turning {
    private(set) static var allowed: UIInterfaceOrientationMask = UIDevice.current.userInterfaceIdiom == .pad ? .all : .portrait

    static func set(wide: Bool) {
        guard UIDevice.current.userInterfaceIdiom != .pad else { return }
        allowed = wide ? .landscape : .portrait
        for case let scene as UIWindowScene in UIApplication.shared.connectedScenes {
            scene.windows.forEach { $0.rootViewController?.setNeedsUpdateOfSupportedInterfaceOrientations() }
            Phone.top?.setNeedsUpdateOfSupportedInterfaceOrientations()
            scene.requestGeometryUpdate(.iOS(interfaceOrientations: allowed))
        }
    }
}

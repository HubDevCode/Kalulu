import Foundation
import Observation

/// Un'immagine disegnata dal motore: qui c'è solo il suo numero, i punti li prende chi la mostra.
struct Picture: Codable, Hashable, Sendable {
    var number: UInt64 = 0
    var shown: Bool { number > 0 }

    init() {}
    init(from decoder: Decoder) throws { number = (try? decoder.singleValueContainer().decode(UInt64.self)) ?? 0 }
    func encode(to encoder: Encoder) throws {
        var one = encoder.singleValueContainer()
        try one.encode(number)
    }
}

/// Il filo col motore in Rust. Ciò che cambia lì arriva in `K`; da qui partono proprietà e comandi.
enum Bridge {
    static func read<T: Decodable>(_ json: Data) -> T? {
        do { return try JSONDecoder().decode(T.self, from: json) } catch {
            print("ponte: \(T.self): \(error)")
            return nil
        }
    }

    /// Scrive come `serde_json`, senza barre di troppo: così si riconosce ciò che torna indietro.
    private static let writer = {
        let one = JSONEncoder()
        one.outputFormatting = .withoutEscapingSlashes
        return one
    }()

    private static func write(_ value: any Encodable) -> String {
        (try? writer.encode(value)).map { String(decoding: $0, as: UTF8.self) } ?? "null"
    }

    /// Ciò che si è appena scritto torna indietro: se intanto si è scritto altro, quello vecchio non si guarda, sennò
    /// scrivendo in fretta sparirebbero lettere.
    nonisolated(unsafe) private static var sent: [String: [(json: String, at: Date)]] = [:]

    static func set(_ name: String, _ value: any Encodable) {
        let json = write(value)
        lock.lock()
        sent[name, default: []].removeAll { $0.at.timeIntervalSinceNow < -1 }
        sent[name, default: []].append((json, .now))
        lock.unlock()
        kalulu_set(name, json)
    }

    private static func isStale(_ name: String, _ json: Data) -> Bool {
        lock.lock()
        defer { lock.unlock() }
        guard let all = sent[name], let at = all.firstIndex(where: { Data($0.json.utf8) == json }) else { return false }
        sent[name] = at == all.count - 1 ? nil : Array(all[(at + 1)...])
        return at < all.count - 1 && all[all.count - 1].at.timeIntervalSinceNow > -1
    }

    private static func list(_ values: [any Encodable]) -> String { "[" + values.map(write).joined(separator: ",") + "]" }

    static func call(_ name: String, _ values: [any Encodable]) { kalulu_call(name, list(values), nil, nil) }

    private final class Reply {
        let use: (Data) -> Void
        init(_ use: @escaping (Data) -> Void) { self.use = use }
    }

    static func ask<T: Decodable & Sendable>(_ name: String, _ values: [any Encodable], or blank: T) async -> T {
        let values = list(values)
        return await withCheckedContinuation { waiting in
            let reply = Reply { waiting.resume(returning: read($0) ?? blank) }
            kalulu_call(name, values, Unmanaged.passRetained(reply).toOpaque()) { context, json in
                guard let context else { return }
                Unmanaged<Reply>.fromOpaque(context).takeRetainedValue().use(Data(bytes: json, count: strlen(json)))
            }
        }
    }

    // MARK: Ciò che arriva

    typealias Change = @MainActor @Sendable () -> Void
    private static let lock = NSLock()
    nonisolated(unsafe) private static var waiting: [Change] = []

    /// Dal thread del motore. Ciò che arriva insieme si applica insieme: la grafica si rifà una volta sola.
    private static func told(_ name: String, _ json: Data) {
        if isStale(name, json) { return }
        let change: Change
        switch name {
        case "ready": change = { Life.shared.ready = true }
        case "failed":
            let why: String = read(json) ?? ""
            change = { Life.shared.problem = why }
        case "Player.progress", "Player.playing":
            guard let set = K.hear(name, json) else { return }
            change = { set(); Life.shared.heard = .now }
        default:
            guard let set = K.hear(name, json) else { return }
            change = set
        }
        lock.lock()
        let first = waiting.isEmpty
        waiting.append(change)
        lock.unlock()
        guard first else { return }
        DispatchQueue.main.async {
            lock.lock()
            let all = waiting
            waiting = []
            lock.unlock()
            MainActor.assumeIsolated { all.forEach { $0() } }
        }
    }

    /// Accende il motore. Le cartelle si danno a partire da quella dell'app, che iOS rinomina a ogni aggiornamento:
    /// così ciò che è stato scritto si ritrova sempre.
    @MainActor static func start(dark: Bool) {
        _ = FileManager.default.changeCurrentDirectoryPath(NSHomeDirectory())
        kalulu_start("Library/Application Support", "Library/Caches", dark, { what, text in
            guard let said = Phone.answer(String(cString: what), String(cString: text)) else { return nil }
            return strdup(said)
        }, { name, json in
            Bridge.told(String(cString: name), Data(bytes: json, count: strlen(json)))
        })
    }

    static func tell(_ what: String, _ text: String = "") { kalulu_tell(what, text) }
}

/// Se il motore è pronto, e quando ha detto l'ultima volta a che punto è il brano.
@Observable @MainActor
final class Life {
    static let shared = Life()
    fileprivate(set) var ready = false
    fileprivate(set) var problem = ""
    fileprivate(set) var heard = Date.now
}

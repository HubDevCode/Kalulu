import UIKit
import UniformTypeIdentifiers

/// I file scelti, salvati e passati alle altre app. Il motore vuole file veri: chi apre riceve una copia nostra.
@MainActor
final class Files: NSObject, UIDocumentPickerDelegate {
    static let shared = Files()
    private var tree = false

    func pick(_ order: [String: Any]) {
        // Dove salvare lo si chiede quando il file c'è: intanto si dice di sì.
        if order["name"] != nil { return Bridge.tell("picked", "[\"iphone\"]") }
        tree = order["tree"] as? Bool ?? false
        let pictures = !(order["kinds"] as? [String] ?? []).isEmpty
        let kinds: [UTType] = tree ? [.folder] : pictures ? [.image] : [.item]
        let picker = UIDocumentPickerViewController(forOpeningContentTypes: kinds, asCopy: false)
        picker.allowsMultipleSelection = order["many"] as? Bool ?? false
        picker.delegate = self
        guard let top = Phone.top else { return Bridge.tell("picked", "[]") }
        top.present(picker, animated: true)
    }

    func documentPickerWasCancelled(_ controller: UIDocumentPickerViewController) { Bridge.tell("picked", "[]") }

    func documentPicker(_ controller: UIDocumentPickerViewController, didPickDocumentsAt urls: [URL]) {
        let tree = self.tree
        Task.detached {
            let all: [String]
            if tree, let url = urls.first { all = Trees.keep(url) } else { all = urls.enumerated().compactMap { Self.bring($1, $0) } }
            Bridge.tell("picked", Phone.json(all))
        }
    }

    /// Una copia nella nostra cache; quelle di prima non servono più.
    private nonisolated static func bring(_ url: URL, _ at: Int) -> String? {
        let opened = url.startAccessingSecurityScopedResource()
        defer { if opened { url.stopAccessingSecurityScopedResource() } }
        let folder = "Library/Caches/scelti/\(at)"
        let to = folder + "/" + url.lastPathComponent
        let files = FileManager.default
        try? files.removeItem(at: Phone.file(folder))
        do {
            try files.createDirectory(at: Phone.file(folder), withIntermediateDirectories: true)
            try files.copyItem(at: url, to: Phone.file(to))
            return to
        } catch {
            print("file: \(error)")
            return nil
        }
    }

    /// Il file appena scritto: iOS chiede dove metterlo e ne fa una copia.
    nonisolated static func deliver(_ job: [String: Any]) -> Bool {
        guard let path = job["from"] as? String else { return false }
        let from = Phone.file(path)
        let copy = URL.temporaryDirectory.appending(path: from.lastPathComponent)
        try? FileManager.default.removeItem(at: copy)
        guard (try? FileManager.default.copyItem(at: from, to: copy)) != nil else { return false }
        Phone.main { Phone.top?.present(UIDocumentPickerViewController(forExporting: [copy], asCopy: true), animated: true) }
        return true
    }

    static func give(_ things: [Any]) {
        guard let top = Phone.top else { return }
        let sheet = UIActivityViewController(activityItems: things, applicationActivities: nil)
        // Su iPad vuole un punto da cui uscire.
        sheet.popoverPresentationController?.sourceView = top.view
        sheet.popoverPresentationController?.sourceRect = CGRect(x: top.view.bounds.midX, y: top.view.bounds.midY, width: 0, height: 0)
        sheet.popoverPresentationController?.permittedArrowDirections = []
        top.present(sheet, animated: true)
    }
}

/// Le cartelle scelte da chi usa il telefono, come iCloud Drive, dove portare le copie: il permesso è un segnalibro.
enum Trees {
    static func keep(_ url: URL) -> [String] {
        let opened = url.startAccessingSecurityScopedResource()
        defer { if opened { url.stopAccessingSecurityScopedResource() } }
        guard let mark = try? url.bookmarkData() else { return [] }
        return [mark.base64EncodedString(), url.lastPathComponent]
    }

    private static func inside<T>(_ tree: String, _ job: (URL) throws -> T) -> T? {
        var old = false
        guard let mark = Data(base64Encoded: tree), let url = try? URL(resolvingBookmarkData: mark, bookmarkDataIsStale: &old) else { return nil }
        let opened = url.startAccessingSecurityScopedResource()
        defer { if opened { url.stopAccessingSecurityScopedResource() } }
        return try? job(url)
    }

    static func list(_ tree: String) -> String {
        let about: Set<URLResourceKey> = [.fileSizeKey, .contentModificationDateKey, .isDirectoryKey]
        let all = inside(tree) { folder in
            try FileManager.default.contentsOfDirectory(at: folder, includingPropertiesForKeys: Array(about)).compactMap { url -> [String: Any]? in
                let known = try? url.resourceValues(forKeys: about)
                guard known?.isDirectory != true else { return nil }
                return ["uri": tree + "|" + url.lastPathComponent, "name": url.lastPathComponent, "size": known?.fileSize ?? 0, "at": Int((known?.contentModificationDate ?? .distantPast).timeIntervalSince1970 * 1000)]
            }
        }
        return Phone.json(all ?? [])
    }

    static func put(_ job: [String: Any]) -> Bool {
        guard let tree = job["tree"] as? String, let from = job["from"] as? String, let name = job["name"] as? String else { return false }
        // Si scrive tutto o niente: una copia a metà sembrerebbe buona.
        return inside(tree) { try Data(contentsOf: Phone.file(from), options: .mappedIfSafe).write(to: $0.appending(path: name), options: .atomic) } != nil
    }

    static func remove(_ job: [String: Any]) -> Bool {
        guard let tree = job["tree"] as? String, let name = job["name"] as? String else { return false }
        return inside(tree) { try FileManager.default.removeItem(at: $0.appending(path: name)) } != nil
    }

    static func bring(_ uri: String) -> String? {
        guard let cut = uri.firstIndex(of: "|") else { return nil }
        let to = "Library/Caches/copia.zip"
        return inside(String(uri[..<cut])) { folder in
            try Data(contentsOf: folder.appending(path: String(uri[uri.index(after: cut)...]))).write(to: Phone.file(to), options: .atomic)
            return to
        }
    }
}

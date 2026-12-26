import Foundation

/// Un testo nella lingua del telefono. La chiave è l'inglese, come nel resto di Kalulu; le traduzioni le scrive
/// `strumenti/ios-lingue.py` da `lang/`.
func tr(_ text: String) -> String {
    Bundle.main.localizedString(forKey: text, value: text, table: nil)
}

/// Lo stesso, con dei pezzi da mettere al posto di `%@`.
func trf(_ text: String, _ parts: Any...) -> String {
    parts.reduce(tr(text)) { text, part in
        guard let at = text.range(of: "%@") else { return text }
        return text.replacingCharacters(in: at, with: "\(part)")
    }
}

/// Minuti e secondi, come nel lettore.
func clock(_ seconds: Double) -> String {
    let s = max(0, Int(seconds))
    return s >= 3600 ? String(format: "%d:%02d:%02d", s / 3600, s / 60 % 60, s % 60) : String(format: "%d:%02d", s / 60, s % 60)
}

#if targetEnvironment(simulator)
import SwiftUI

/// Nel simulatore, con `-passeggiata`, apre le pagine una dopo l'altra: chi la lancia ne fotografa i nomi scritti in
/// `stderr`. Su un iPhone vero non esiste.
@MainActor
enum Prova {
    static func walk(_ nav: Nav, _ player: Player) async {
        guard ProcessInfo.processInfo.arguments.contains("-passeggiata") else { return }
        await setup()
        K.player.setVolume(0)
        await shot("home", wait: 12)
        nav.drawer = true
        await shot("menu-laterale")
        nav.show(.search)
        await shot("cerca")
        K.catalog.typed = "vasco rossi albachiara"
        K.catalog.search("vasco rossi albachiara")
        await shot("risultati", wait: 9)
        let found = K.catalog.results.boxes
        K.catalog.kind = K.catalog.kinds.firstIndex(of: tr("Artists")) ?? 4
        K.catalog.search("vasco rossi")
        await shot("artisti", wait: 7)
        nav.show(.library)
        await shot("libreria")
        for (kind, name) in [(Kind.artist, "artista"), (.album, "album"), (.playlist, "playlist")] {
            guard let one = found.first(where: { $0.kind == kind }) else { say("manca \(name)"); continue }
            nav.open(.collection(one))
            await shot(name, wait: 8)
        }
        if let song = found.first(where: { $0.kind == .song }) {
            K.nav.openMenuAt(song.item, 0, 0)
            await shot("menu-brano")
            K.nav.menu = false
            await pause(1)
            K.player.start(song.item)
            await shot("mini-lettore", wait: 10)
            say("suona \(K.player.playing), punto \(K.player.progress), nota «\(K.player.note)»")
            nav.player = true
            await shot("lettore")
            K.nav.lyrics = true
            await shot("testo")
            K.nav.lyrics = false
            await pause(1)
            for (sheet, name) in [(Sheet.lyricsTools, "strumenti-testo"), (.queue, "coda")] { await present(sheet, name, nav) }
            K.nav.share(song.item)
            await shot("condividi", wait: 7)
            K.nav.dialog = .none
            await pause(1)
            nav.player = false
            await pause(1)
            K.show.setFull(true)
            await shot("visualizer")
            K.show.setFull(false)
            await pause(1)
        } else { say("nessun brano: \(K.catalog.problem)") }
        for (dialog, name) in [(K.Dialog.account, "account"), (.devices, "dispositivi"), (.sleep, "timer"), (.tempo, "velocita")] { await present(.dialog(dialog), name, nav) }
        let pages: [(Page, String)] = [
            (.equalizer, "equalizzatore"), (.dj, "dj"), (.podcasts, "podcast"), (.history, "cronologia"), (.stats, "ascolti"), (.together, "insieme"),
            (.downloads, "scaricati"), (.imports, "importa"), (.settings, "impostazioni"), (.prefs("appearance"), "aspetto"), (.prefs("lyrics"), "impostazioni-testi"),
        ]
        for (page, name) in pages {
            nav.show(.home)
            await pause(0.5)
            nav.open(page)
            await shot(name)
        }
        await more(nav)
        say("configurazione aperta: \(K.nav.setup)")
        say("fine")
    }

    /// Ciò che chiede un brano che suona davvero: i server di YouTube rifiutano i Mac di GitHub, si usano file di prova.
    private static func more(_ nav: Nav) async {
        nav.show(.home)
        nav.visit("local")
        await shot("brani-telefono", wait: 8)
        say("brani sul telefono: \(K.catalog.songs.count)")
        if !K.catalog.songs.isEmpty {
            K.catalog.play(0)
            await pause(6)
            say("suona \(K.player.playing), punto \(K.player.progress), nota «\(K.player.note)»")
            nav.player = true
            await shot("film-vinile")
            (K.look.cover, K.look.coverLive) = (.rounded, true)
            await shot("copertina")
            let sway = Task {
                for step in 0..<600 where !Task.isCancelled {
                    (K.tilt.x, K.tilt.y) = (12 * sin(Double(step) / 12), 12 * cos(Double(step) / 9))
                    await pause(0.03)
                }
            }
            await shot("film-copertina-3d", wait: 2)
            sway.cancel()
            (K.tilt.x, K.tilt.y) = (0, 0)
            // Al posto del Canvas la cartolina, che ha la stessa forma: serve a vedere la disposizione.
            K.nav.share(K.Item(kind: .song, song: K.player.song))
            await pause(6)
            let picture = K.poster.preview
            K.nav.dialog = .none
            await pause(1.5)
            nav.player = true
            // Il motore di un brano del telefono non ha un Canvas da dare: si mette solo sullo schermo.
            K.player.canvas = picture
            await pause(1)
            K.hear("Player.canvas-on", Data("true".utf8))?()
            say("canvas \(picture.shown), acceso \(K.player.canvasOn)")
            await shot("canvas", wait: 2)
            K.player.canvas = Picture()
            K.hear("Player.canvas-on", Data("false".utf8))?()
            K.player.change(1)
            await pause(38)
            nav.player = false
            await pause(1)
        }
        nav.show(.home)
        nav.open(.history)
        await shot("cronologia-piena")
        say("ascolti: \(K.past.days.count)")
        nav.show(.search)
        await shot("film-coniglio-fermo", wait: 3)
        K.catalog.recognize()
        await shot("film-coniglio-ascolta", wait: 2)
        K.catalog.recognize()
        await pause(2)
        K.match.close()
        K.scan.start()
        await shot("scanner")
        K.scan.leave()
        await pause(1)
        K.recap.start()
        await shot("riepilogo", wait: 10)
        K.recap.open = false
        await pause(1)
        nav.show(.home)
        nav.open(.prefs("appearance"))
        await pause(3)
        K.prefs.picked("mode", 1)
        await shot("chiaro-aspetto")
        nav.show(.home)
        await shot("chiaro-home")
        nav.player = true
        await shot("chiaro-lettore")
        nav.player = false
    }

    private static func setup() async {
        guard K.nav.setup else { return }
        await pause(4)
        for (at, step) in K.start.steps.enumerated() {
            K.nav.setupStep = at
            await shot("inizio-\(at)-\(step.kind)", wait: 2.5)
        }
        // Come il tasto «Ascolta».
        K.nav.setup = false
        K.nav.setupStep = 0
        K.nav.setupDone()
        await pause(2)
    }

    private static func present(_ sheet: Sheet, _ name: String, _ nav: Nav) async {
        nav.sheet = sheet
        await shot(name)
        nav.sheet = nil
        await pause(1.2)
    }

    /// Lascia caricare, dice il nome e resta ferma finché la foto non è fatta: la cartella del Mac si legge anche da qui.
    private static func shot(_ name: String, wait: Double = 4) async {
        await pause(wait)
        say("foto \(name)")
        let done = (UserDefaults.standard.string(forKey: "foto") ?? "") + "/" + name + ".fatta"
        for _ in 0..<450 where !FileManager.default.fileExists(atPath: done) { await pause(0.2) }
    }

    private static func pause(_ seconds: Double) async { try? await Task.sleep(for: .seconds(seconds)) }
    private static func say(_ text: String) { FileHandle.standardError.write(Data("passeggiata: \(text)\n".utf8)) }
}
#endif

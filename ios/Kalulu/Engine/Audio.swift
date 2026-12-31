import AVFoundation
import MediaPlayer
import UIKit

/// La sessione audio: decide che cosa succede con le altre app, le chiamate, le cuffie e lo schermo spento.
enum Sound {
    private static var session: AVAudioSession { .sharedInstance() }

    /// Prende la parola: le altre app si fermano adesso, non quando si apre Kalulu.
    static func play() -> Bool {
        do {
            if !Ear.shared.listening { try session.setCategory(.playback, mode: .default, policy: .longFormAudio) }
            try session.setActive(true)
            return true
        } catch {
            print("audio: \(error)")
            return false
        }
    }

    /// Quanto ci mette il suono ad arrivare alle orecchie, in secondi.
    static var latency: String { String(session.outputLatency + session.ioBufferDuration) }
}

/// Il microfono, per riconoscere i brani: un canale solo, alla frequenza che vuole il motore.
final class Ear: @unchecked Sendable {
    static let shared = Ear()
    private let lock = NSLock()
    private var engine: AVAudioEngine?
    var listening: Bool { lock.withLock { engine != nil } }

    func open(rate: Double) -> Bool {
        close()
        let session = AVAudioSession.sharedInstance()
        guard AVAudioApplication.shared.recordPermission == .granted else { return false }
        do {
            try session.setCategory(.playAndRecord, mode: .measurement, options: [.defaultToSpeaker, .allowBluetoothA2DP])
            try session.setActive(true)
            let engine = AVAudioEngine()
            let from = engine.inputNode.outputFormat(forBus: 0)
            guard from.sampleRate > 0, let to = AVAudioFormat(commonFormat: .pcmFormatFloat32, sampleRate: rate, channels: 1, interleaved: false),
                  let change = AVAudioConverter(from: from, to: to) else { return false }
            engine.inputNode.installTap(onBus: 0, bufferSize: 2048, format: from) { sound, _ in
                let room = AVAudioFrameCount(Double(sound.frameLength) * rate / from.sampleRate) + 32
                guard let out = AVAudioPCMBuffer(pcmFormat: to, frameCapacity: room) else { return }
                var given = false
                change.convert(to: out, error: nil) { _, status in
                    status.pointee = given ? .noDataNow : .haveData
                    defer { given = true }
                    return given ? nil : sound
                }
                if let data = out.floatChannelData, out.frameLength > 0 { kalulu_heard(data[0], Int(out.frameLength)) }
            }
            try engine.start()
            lock.withLock { self.engine = engine }
            return true
        } catch {
            print("microfono: \(error)")
            return false
        }
    }

    func close() {
        guard let old = lock.withLock({ () -> AVAudioEngine? in defer { engine = nil }; return engine }) else { return }
        old.inputNode.removeTap(onBus: 0)
        old.stop()
        // La musica torna a uscire come prima.
        let session = AVAudioSession.sharedInstance()
        try? session.setCategory(.playback, mode: .default, policy: .longFormAudio)
        Bridge.tell("audio", "again")
    }
}

/// Ciò che si vede sullo schermo bloccato e nel Centro di Controllo, e i comandi che arrivano da lì, dalle cuffie e
/// dall'auto. Fa le stesse cose di `Playing.java`.
@MainActor
final class Playing {
    static let shared = Playing()
    /// Le «Varie» scelte nelle impostazioni: `bluetooth` riprende collegando le cuffie.
    var choices: [String: Any] = [:]
    private var state: [String: Any] = [:]
    /// Quando il motore ha detto a che punto è il brano.
    private var since = Date.now
    private var cover: (address: String, picture: MPMediaItemArtwork?) = ("", nil)
    /// Il Canvas di un brano: il lavoro che lo prepara e, quando è pronto, ciò che si dà a iOS.
    private var moving: (id: String, job: Task<Void, Never>?, art: MPMediaItemAnimatedArtwork?) = ("", nil, nil)
    /// Ci ha fermati una chiamata: quando finisce si riprende.
    private var silenced = false

    private var playing: Bool { state["playing"] as? Bool ?? false }
    private var remote: Bool { state["remote"] as? Bool ?? false }

    private init() {
        let keys = MPRemoteCommandCenter.shared()
        func on(_ key: MPRemoteCommand, _ order: @escaping @Sendable (MPRemoteCommandEvent) -> String?) {
            key.addTarget { event in
                guard let order = order(event) else { return .commandFailed }
                Bridge.tell("media", order)
                return .success
            }
        }
        on(keys.playCommand) { _ in "play" }
        on(keys.pauseCommand) { _ in "pause" }
        on(keys.stopCommand) { _ in "pause" }
        keys.togglePlayPauseCommand.addTarget { [weak self] _ in
            Phone.main { Bridge.tell("media", self?.playing == true ? "pause" : "play") }
            return .success
        }
        on(keys.nextTrackCommand) { _ in "next" }
        on(keys.previousTrackCommand) { _ in "previous" }
        on(keys.changePlaybackPositionCommand) { ($0 as? MPChangePlaybackPositionCommandEvent).map { "seek:\(Int(max(0, $0.positionTime) * 1000))" } }
        on(keys.likeCommand) { _ in "like" }
        keys.likeCommand.localizedTitle = tr("Like")

        let news = NotificationCenter.default
        news.addObserver(forName: AVAudioSession.interruptionNotification, object: nil, queue: .main) { [weak self] note in
            let began = note.userInfo?[AVAudioSessionInterruptionTypeKey] as? UInt == AVAudioSession.InterruptionType.began.rawValue
            let options = AVAudioSession.InterruptionOptions(rawValue: note.userInfo?[AVAudioSessionInterruptionOptionKey] as? UInt ?? 0)
            MainActor.assumeIsolated { self?.interrupted(began, resume: options.contains(.shouldResume)) }
        }
        news.addObserver(forName: AVAudioSession.routeChangeNotification, object: nil, queue: .main) { [weak self] note in
            let why = AVAudioSession.RouteChangeReason(rawValue: note.userInfo?[AVAudioSessionRouteChangeReasonKey] as? UInt ?? 0)
            MainActor.assumeIsolated { self?.moved(why) }
        }
        news.addObserver(forName: AVAudioSession.mediaServicesWereResetNotification, object: nil, queue: .main) { _ in
            _ = Sound.play()
            Bridge.tell("audio", "anew")
        }
    }

    private func interrupted(_ began: Bool, resume: Bool) {
        guard !remote else { return }
        if began {
            silenced = playing
            if playing { Bridge.tell("media", "pause") }
        } else if silenced {
            silenced = false
            if resume { Bridge.tell("media", "play") }
        }
    }

    private func moved(_ why: AVAudioSession.RouteChangeReason?) {
        guard !remote else { return }
        switch why {
        case .oldDeviceUnavailable:
            // Staccate le cuffie, la musica non deve uscire dall'altoparlante.
            if playing { Bridge.tell("media", "pause") }
        case .newDeviceAvailable:
            let kinds: [AVAudioSession.Port] = [.bluetoothA2DP, .bluetoothLE, .carAudio]
            let found = AVAudioSession.sharedInstance().currentRoute.outputs.contains { kinds.contains($0.portType) }
            if found, !playing, choices["bluetooth"] as? Bool == true { Bridge.tell("media", "play") } else if playing { Bridge.tell("audio", "again") }
        default: break
        }
    }

    func show(_ now: [String: Any]) {
        // Solo se riparte da ferma: durante una chiamata può arrivare ancora qualcosa di prima della pausa.
        if !playing, now["playing"] as? Bool == true { silenced = false }
        (state, since) = (now, .now)
        if let id = now["id"] as? String, id != moving.id { film([:]) }
        draw()
    }

    /// Il filmato arriva dopo, già scaricato dal motore. Senza niente si torna alla copertina ferma.
    func film(_ film: [String: Any]) {
        moving.job?.cancel()
        moving = (film["id"] as? String ?? "", nil, nil)
        guard !moving.id.isEmpty else { return draw() }
        let paths = ["film", "cut", "frame"].map { (film[$0] as? String).map(Phone.file) }
        moving.job = Task {
            guard let whole = paths[0], let frame = paths[2], let art = await Animated.art(whole, cut: paths[1], frame: frame), !Task.isCancelled else { return }
            moving.art = art
            draw()
        }
    }

    /// Il filmato di questo brano è sulla schermata di blocco. Lo chiede la prova.
    var filmed: Bool { moving.art != nil }

    /// Quello del brano dopo: si prepara il file, così quando tocca a lui compare subito.
    func next(_ film: [String: Any]) {
        guard let whole = (film["film"] as? String).map(Phone.file), let frame = (film["frame"] as? String).map(Phone.file) else { return }
        Task { _ = await Animated.art(whole, cut: nil, frame: frame) }
    }

    private func draw() {
        let now = state
        let center = MPNowPlayingInfoCenter.default()
        guard let title = now["title"] as? String else {
            (center.nowPlayingInfo, center.playbackState) = (nil, .stopped)
            return
        }
        func seconds(_ key: String) -> Double { (now[key] as? NSNumber)?.doubleValue ?? 0 }
        let runs = playing && now["waiting"] as? Bool != true
        let (length, start) = (seconds("duration") / 1000, seconds("position") / 1000)
        // Si ridisegna anche quando arrivano copertina e filmato: intanto il brano è andato avanti.
        let place = runs ? start + Date.now.timeIntervalSince(since) : start
        var all: [String: Any] = [
            MPMediaItemPropertyTitle: title, MPMediaItemPropertyArtist: now["artist"] as? String ?? "", MPMediaItemPropertyAlbumTitle: now["album"] as? String ?? "",
            MPMediaItemPropertyPlaybackDuration: length, MPNowPlayingInfoPropertyElapsedPlaybackTime: length > 0 ? min(place, length) : place,
            MPNowPlayingInfoPropertyPlaybackRate: runs ? 1.0 : 0.0, MPNowPlayingInfoPropertyDefaultPlaybackRate: 1.0,
            MPNowPlayingInfoPropertyMediaType: MPNowPlayingInfoMediaType.audio.rawValue,
        ]
        let address = now["cover"] as? String ?? ""
        if address != cover.address {
            cover = (address, nil)
            fetch(address)
        }
        if let picture = cover.picture { all[MPMediaItemPropertyArtwork] = picture }
        if let art = moving.art, moving.id == now["id"] as? String, let kind = Animated.kind { all[kind.key] = art }
        (center.nowPlayingInfo, center.playbackState) = (all, playing ? .playing : .paused)
        MPRemoteCommandCenter.shared().likeCommand.isActive = now["liked"] as? Bool ?? false
    }

    /// La copertina arriva dopo: finché manca si mostra il resto.
    private func fetch(_ address: String) {
        guard !address.isEmpty else { return }
        Task {
            guard let image = await Covers.shared.picture(address, side: 720), cover.address == address else { return }
            // iOS la chiede da un thread suo.
            cover.picture = MPMediaItemArtwork(boundsSize: image.size) { @Sendable _ in image }
            draw()
        }
    }
}

import AVFoundation
import MediaPlayer
import Network
import UIKit

/// Il filmato del brano sulla schermata di blocco, al posto della copertina. iOS lo vuole in un file, nelle sue
/// proporzioni e con la prima immagine già pronta; quando muoverlo e quando no lo decide lui.
enum Animated {
    /// Le proporzioni che questo dispositivo sa mostrare: di solito alte, sennò quadrate.
    static let kind: (key: String, shape: Double)? = {
        let known = MPNowPlayingInfoCenter.supportedAnimatedArtworkKeys
        if known.contains(MPNowPlayingInfoProperty3x4AnimatedArtwork) { return (MPNowPlayingInfoProperty3x4AnimatedArtwork, 0.75) }
        if known.contains(MPNowPlayingInfoProperty1x1AnimatedArtwork) { return (MPNowPlayingInfoProperty1x1AnimatedArtwork, 1) }
        return nil
    }()

    private static let network = {
        let one = NWPathMonitor()
        one.start(queue: .global(qos: .utility))
        return one
    }()

    /// Lo chiede il motore prima di cercare. Niente col risparmio energetico o coi dati ridotti: iOS non lo muoverebbe.
    static var shape: String? {
        guard let kind, !ProcessInfo.processInfo.isLowPowerModeEnabled, !network.currentPath.isConstrained else { return nil }
        return String(kind.shape)
    }

    /// `cut` è lo stesso filmato col ritaglio soltanto scritto dentro: serve se a schermo spento non si può rifarlo.
    static func art(_ film: URL, cut: URL?, frame: URL) async -> MPMediaItemAnimatedArtwork? {
        guard let kind, let image = UIImage(contentsOfFile: frame.path) else { return nil }
        let ready = film.deletingPathExtension().appendingPathExtension("lock.mp4")
        var file = ready
        if FileManager.default.fileExists(atPath: ready.path) {
            // L'ultimo uso decide chi butta il motore quando lo spazio è finito.
            try? FileManager.default.setAttributes([.modificationDate: Date.now], ofItemAtPath: ready.path)
        } else {
            do { try await trim(film, to: kind.shape, into: ready) } catch {
                guard !Task.isCancelled else { return nil }
                // Intanto può averlo finito chi lo preparava in anticipo.
                guard !FileManager.default.fileExists(atPath: ready.path) else { return art(ready, image) }
                guard let cut else { return nil }
                print("schermata di blocco: \(error)")
                file = cut
            }
        }
        return art(file, image)
    }

    private static func art(_ shown: URL, _ image: UIImage) -> MPMediaItemAnimatedArtwork {
        MPMediaItemAnimatedArtwork(
            artworkID: shown.lastPathComponent,
            previewImageRequestHandler: { @Sendable _, done in done(image) },
            videoAssetFileURLRequestHandler: { @Sendable _, done in done(FileManager.default.fileExists(atPath: shown.path) ? shown : nil) }
        )
    }

    /// Solo le immagini, ritagliate al centro.
    private static func trim(_ film: URL, to shape: Double, into ready: URL) async throws {
        let asset = AVURLAsset(url: film)
        guard let track = try await asset.loadTracks(withMediaType: .video).first else { throw AVError(.noSourceTrack) }
        let (size, turn, range, every) = try await track.load(.naturalSize, .preferredTransform, .timeRange, .minFrameDuration)
        let whole = CGRect(origin: .zero, size: size).applying(turn)
        func even(_ side: Double) -> Double { (side / 2).rounded(.down) * 2 }
        let part = CGSize(width: even(min(whole.width, whole.height * shape)), height: even(min(whole.height, whole.width / shape)))
        let left = whole.minX + ((whole.width - part.width) / 2).rounded()
        let top = whole.minY + ((whole.height - part.height) / 2).rounded()

        let silent = AVMutableComposition()
        guard let line = silent.addMutableTrack(withMediaType: .video, preferredTrackID: kCMPersistentTrackID_Invalid) else { throw AVError(.exportFailed) }
        try line.insertTimeRange(range, of: track, at: .zero)
        let layer = AVMutableVideoCompositionLayerInstruction(assetTrack: line)
        layer.setTransform(turn.concatenating(CGAffineTransform(translationX: -left, y: -top)), at: .zero)
        let step = AVMutableVideoCompositionInstruction()
        step.timeRange = CMTimeRange(start: .zero, duration: range.duration)
        step.layerInstructions = [layer]
        let frames = AVMutableVideoComposition()
        frames.renderSize = part
        // Sopra i sessanta al secondo iOS non lo mostra.
        frames.frameDuration = every.isNumeric && every > .zero ? CMTimeMaximum(every, CMTime(value: 1, timescale: 60)) : CMTime(value: 1, timescale: 30)
        frames.instructions = [step]

        // Le copertine di Apple hanno già la forma giusta: basta togliere l'audio, senza rifare le immagini.
        let right = turn.isIdentity && abs(whole.width / whole.height - shape) < 0.01
        guard let export = AVAssetExportSession(asset: silent, presetName: right ? AVAssetExportPresetPassthrough : AVAssetExportPresetHighestQuality) else { throw AVError(.exportFailed) }
        if !right { export.videoComposition = frames }
        let draft = URL.temporaryDirectory.appending(path: UUID().uuidString + ".mp4")
        defer { try? FileManager.default.removeItem(at: draft) }
        try await export.export(to: draft, as: .mp4)
        try Task.checkCancellation()
        try FileManager.default.moveItem(at: draft, to: ready)
    }
}

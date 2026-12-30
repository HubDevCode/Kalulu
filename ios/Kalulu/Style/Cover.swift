import SwiftUI

/// Le copertine: le scarica, le conserva e le ritaglia il motore. Qui si tengono pronte quelle viste da poco.
final class Covers: @unchecked Sendable {
    static let shared = Covers()
    private let ready = NSCache<NSString, UIImage>()
    /// Ognuna aspetta la rete: in fila, poche alla volta, e mai nel thread della grafica.
    private let hands = OperationQueue()

    private init() {
        ready.totalCostLimit = 96 << 20
        hands.maxConcurrentOperationCount = 8
        hands.qualityOfService = .userInitiated
    }

    private static func key(_ address: String, _ side: Int) -> NSString { "\(side) \(address)" as NSString }

    func kept(_ address: String, side: Int) -> UIImage? { ready.object(forKey: Self.key(address, side)) }

    /// `side` è in punti dello schermo veri, non in quelli di SwiftUI.
    func picture(_ address: String, side: Int) async -> UIImage? {
        if address.isEmpty { return nil }
        if let image = kept(address, side: side) { return image }
        return await withCheckedContinuation { waiting in
            hands.addOperation { [ready] in
                let image = kalulu_cover(address, UInt32(side)).image.map { UIImage(cgImage: $0) }
                if let image { ready.setObject(image, forKey: Self.key(address, side), cost: Int(image.size.width * image.size.height) * 4) }
                waiting.resume(returning: image)
            }
        }
    }
}

extension kalulu_picture {
    /// Senza copiare i punti: li restituisce al motore quando l'immagine non serve più.
    var image: CGImage? {
        guard let owner else { return nil }
        guard let bytes, width > 0, height > 0, let data = CGDataProvider(dataInfo: owner, data: bytes, size: length, releaseData: { owner, _, _ in kalulu_picture_free(owner) }) else {
            kalulu_picture_free(owner)
            return nil
        }
        let alpha: CGImageAlphaInfo = channels == 4 ? .premultipliedLast : .none
        return CGImage(
            width: Int(width), height: Int(height), bitsPerComponent: 8, bitsPerPixel: Int(channels) * 8, bytesPerRow: Int(width * channels),
            space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGBitmapInfo(rawValue: alpha.rawValue),
            provider: data, decode: nil, shouldInterpolate: true, intent: .defaultIntent
        )
    }
}

extension Picture {
    var image: CGImage? { shown ? kalulu_picture_get(number).image : nil }
}

/// Un'immagine disegnata dal motore: Canvas, video, visualizer, riepilogo, cartoline, codici.
struct PictureView: View {
    let picture: Picture
    var mode = ContentMode.fill

    var body: some View {
        if let image = picture.image { Image(decorative: image, scale: 1).resizable().aspectRatio(contentMode: mode) }
    }
}

/// Una copertina che riempie lo spazio che le si dà. La forma gliela dà chi la usa. `side` è quanto sarà grande a
/// schermo: serve solo a chiederla della misura giusta.
struct Cover: View {
    let song: Song
    var side: CGFloat = 160
    @State private var image: UIImage?

    /// Poche misure uguali per tutti: così la stessa copertina si riusa.
    private var points: Int { side <= 60 ? 180 : side <= 200 ? 480 : 1080 }

    var body: some View {
        LinearGradient(colors: [Color(hex: song.tint), Color(hex: song.shade)], startPoint: .topLeading, endPoint: .bottomTrailing)
            .overlay {
                if let image = image ?? Covers.shared.kept(song.art, side: points) {
                    Image(uiImage: image).resizable().scaledToFill().transition(.opacity)
                }
            }
            .clipped()
            .task(id: song.art) {
                let new = await Covers.shared.picture(song.art, side: points)
                if !Task.isCancelled { withAnimation(.easeInOut(duration: 0.2)) { image = new } }
            }
            .accessibilityHidden(true)
    }
}

/// La copertina nella forma che dice che cos'è: tonda da biscotto gli artisti, col vinile gli album.
struct Artwork: View {
    let song: Song
    var size: CGFloat

    var body: some View {
        switch song.kind {
        case .artist:
            Cover(song: song, side: size).frame(width: size, height: size).clipShape(ArtistShape(id: song.id))
        case .album:
            ZStack(alignment: .leading) {
                Record().frame(width: size * 0.7, height: size * 0.7).offset(x: size * 0.3)
                Cover(song: song, side: size).frame(width: size * 0.84, height: size * 0.84).clipShape(.rect(cornerRadius: corner))
            }
            .frame(width: size, height: size, alignment: .leading)
        default:
            Cover(song: song, side: size).frame(width: size, height: size).clipShape(.rect(cornerRadius: corner))
        }
    }

    private var corner: CGFloat {
        let soft = K.look.rounder
        return size > 90 ? (soft ? 22 : 12) : (soft ? 14 : 8)
    }
}

/// Il disco che spunta dagli album.
private struct Record: View {
    @Environment(\.colors) private var colors

    var body: some View {
        GeometryReader { area in
            let side = area.size.width
            ZStack {
                Circle().fill(Color(hex: 0x0B0A0A))
                ForEach([0.86, 0.7, 0.54], id: \.self) { part in
                    Circle().stroke(colors.primary.opacity(0.28), lineWidth: 1).frame(width: side * part, height: side * part)
                }
                Circle().fill(colors.primary).frame(width: side * 0.3, height: side * 0.3)
                Circle().fill(colors.surface).frame(width: side * 0.06, height: side * 0.06)
            }
        }
    }
}

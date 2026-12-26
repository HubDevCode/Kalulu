import SwiftUI

/// Le copertine: quelle dell'app, quelle in rete e, finché mancano, il disegno nei colori del brano.
actor Covers {
    static let shared = Covers()
    private let pictures = NSCache<NSString, UIImage>()
    private var tints: [String: UInt32] = [:]

    private static func key(_ song: Song) -> String {
        song.asset ?? song.cover?.absoluteString ?? "\(song.tint)-\(song.shade)"
    }

    func picture(of song: Song) async -> UIImage {
        let key = Self.key(song)
        if let ready = pictures.object(forKey: key as NSString) { return ready }
        let image = await load(song)
        pictures.setObject(image, forKey: key as NSString)
        return image
    }

    private func load(_ song: Song) async -> UIImage {
        if let asset = song.asset, let image = UIImage(named: asset) { return image }
        if let url = song.cover, let (data, _) = try? await URLSession.shared.data(from: url), let image = UIImage(data: data) { return image }
        return Self.drawn(tint: song.tint, shade: song.shade, side: 300)
    }

    /// Il colore da cui nasce il tema.
    func mainColor(of song: Song) async -> UInt32 {
        let key = Self.key(song)
        if let ready = tints[key] { return ready }
        guard let image = await picture(of: song).cgImage else { return song.tint }
        let side = 64
        var pixels = [UInt8](repeating: 0, count: side * side * 4)
        let drawn = pixels.withUnsafeMutableBytes { buffer -> Bool in
            guard let context = CGContext(
                data: buffer.baseAddress, width: side, height: side, bitsPerComponent: 8, bytesPerRow: side * 4,
                space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue
            ) else { return false }
            context.interpolationQuality = .medium
            context.draw(image, in: CGRect(x: 0, y: 0, width: side, height: side))
            return true
        }
        guard drawn else { return song.tint }
        let color = kalulu_main_color(pixels, side * side)
        tints[key] = color
        return color
    }

    /// Un sole e delle onde nei colori del brano, come `demo.rs`.
    private static func drawn(tint: UInt32, shade: UInt32, side: Int) -> UIImage {
        func part(_ color: UInt32, _ at: UInt32) -> Float { Float(color >> at & 255) }
        let from = [part(shade, 16), part(shade, 8), part(shade, 0)]
        let to = [part(tint, 16) * 1.25, part(tint, 8) * 1.25, part(tint, 0) * 1.25]
        var pixels = [UInt8](repeating: 255, count: side * side * 4)
        for row in 0..<side {
            let y = Float(row) / Float(side)
            for column in 0..<side {
                let x = Float(column) / Float(side)
                let wave = (sin(x * 9) * 0.05 + y - 0.62) * 9
                let sun = 1 - min(1, pow(hypot(x - 0.62, y - 0.36) / 0.24, 6))
                let light = min(1, max(0, 0.25 + 0.5 * (1 - y) + 0.6 * sun - 0.3 * min(1, max(0, wave))))
                let at = (row * side + column) * 4
                for i in 0..<3 {
                    pixels[at + i] = UInt8(min(255, max(0, from[i] + (to[i] - from[i]) * light)))
                }
            }
        }
        guard let data = CGDataProvider(data: Data(pixels) as CFData), let image = CGImage(
            width: side, height: side, bitsPerComponent: 8, bitsPerPixel: 32, bytesPerRow: side * 4,
            space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGBitmapInfo(rawValue: CGImageAlphaInfo.noneSkipLast.rawValue),
            provider: data, decode: nil, shouldInterpolate: true, intent: .defaultIntent
        ) else { return UIImage() }
        return UIImage(cgImage: image)
    }
}

/// Una copertina che riempie lo spazio che le si dà. La forma gliela dà chi la usa.
struct Cover: View {
    let song: Song
    @State private var image: UIImage?

    var body: some View {
        Color(hex: song.shade)
            .overlay {
                if let image {
                    Image(uiImage: image).resizable().scaledToFill().transition(.opacity)
                }
            }
            .clipped()
            .task(id: song.id + (song.asset ?? "")) {
                let new = await Covers.shared.picture(of: song)
                if image == nil { image = new } else { withAnimation(.easeInOut(duration: 0.3)) { image = new } }
            }
            .accessibilityHidden(true)
    }
}

/// La copertina nella forma che dice che cos'è: tonda da biscotto gli artisti, col vinile gli album.
struct Artwork: View {
    let song: Song
    var size: CGFloat
    @Environment(Prefs.self) private var prefs

    var body: some View {
        switch song.kind {
        case .artist:
            Cover(song: song).frame(width: size, height: size).clipShape(ArtistShape(id: song.id))
        case .album:
            ZStack(alignment: .leading) {
                Record().frame(width: size * 0.7, height: size * 0.7).offset(x: size * 0.3)
                Cover(song: song).frame(width: size * 0.84, height: size * 0.84).clipShape(.rect(cornerRadius: corner))
            }
            .frame(width: size, height: size, alignment: .leading)
        default:
            Cover(song: song).frame(width: size, height: size).clipShape(.rect(cornerRadius: corner))
        }
    }

    private var corner: CGFloat {
        let soft = prefs.flag("rounder")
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

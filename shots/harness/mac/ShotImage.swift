import CoreGraphics

/// Pixels the capture hands back, put on the grid every host's shot shares.
enum ShotImage {
    /// `image` at exactly `width` by `height` pixels. The window server
    /// captures a window at its display's scale, whatever size the capture
    /// asks for: a host whose display is not Retina (an external monitor, say) hands
    /// back a 1x image, which would fill a corner of the 2x file with the
    /// rest empty. Drawing it up to the asked size puts every host's shot
    /// on the same pixel grid.
    nonisolated static func scaled(
        _ image: CGImage,
        width: Int,
        height: Int,
        sceneId: String
    ) throws -> CGImage {
        if image.width == width, image.height == height { return image }
        guard
            let space = CGColorSpace(name: CGColorSpace.sRGB),
            let context = CGContext(
                data: nil,
                width: width,
                height: height,
                bitsPerComponent: 8,
                bytesPerRow: 0,
                space: space,
                bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
            )
        else { throw ShotError.bitmapAllocationFailed(sceneId) }
        context.interpolationQuality = .high
        context.draw(
            image,
            in: CGRect(x: 0, y: 0, width: width, height: height)
        )
        guard let scaled = context.makeImage() else {
            throw ShotError.bitmapAllocationFailed(sceneId)
        }
        return scaled
    }

    /// How far a window's rounded corners reach along its edges, in points:
    /// past macOS's 23.5 pt curve.
    nonisolated static let cornerPoints = 32

    /// The corners of a picture whose outermost pixel has its blue, green and
    /// red in `shades`.
    nonisolated static func corners(
        of image: CGImage,
        in shades: ClosedRange<UInt8>,
        sceneId: String
    ) throws -> Set<Corner> {
        try Set(
            Corner.allCases.filter { corner in
                let place = CGRect(
                    x: corner.isRight ? image.width - 1 : 0,
                    y: corner.isBottom ? image.height - 1 : 0,
                    width: 1,
                    height: 1
                )
                guard let pixel = image.cropping(to: place) else {
                    throw ShotError.bitmapAllocationFailed(sceneId)
                }
                let context = try bitmap(of: pixel, sceneId: sceneId)
                // The context frees its pixels.
                defer { withExtendedLifetime(context) {} }
                guard let data = context.data else {
                    throw ShotError.bitmapAllocationFailed(sceneId)
                }
                let colors = data.assumingMemoryBound(to: UInt8.self)
                return (0..<3).allSatisfy { shades.contains(colors[$0]) }
            }
        )
    }

    enum Corner: CaseIterable {
        case topLeft
        case topRight
        case bottomLeft
        case bottomRight

        fileprivate var isRight: Bool {
            self == .topRight || self == .bottomRight
        }

        fileprivate var isBottom: Bool {
            self == .bottomLeft || self == .bottomRight
        }
    }

    /// The picture of a window with rounded corners, taken over a black
    /// backdrop and over a white one, with the backdrop taken out: a pixel
    /// that covers the backdrop reads the same in both, and one that lets it
    /// through is lighter over white by what it lets through, as much in each
    /// colour. The picture over black already has each colour multiplied by
    /// its alpha.
    ///
    /// The backdrop shows only outside the curves of the window's corners,
    /// which reach at most `corner` pixels along each edge: in each row there
    /// it runs in from the row's two ends, no further than in the row before
    /// it, nearer the window's top or bottom edge. Any other difference means
    /// the scene changed between the pictures.
    nonisolated static func cutOut(
        overBlack: CGImage,
        overWhite: CGImage,
        corner: Int,
        sceneId: String
    ) throws -> CGImage {
        let cut = try bitmap(of: overBlack, sceneId: sceneId)
        let white = try bitmap(of: overWhite, sceneId: sceneId)
        // The context frees its pixels.
        defer { withExtendedLifetime(white) {} }
        guard cut.width == white.width, cut.height == white.height,
            let cutData = cut.data, let whiteData = white.data
        else { throw ShotError.bitmapAllocationFailed(sceneId) }
        let limit = min(corner, cut.width / 2, cut.height / 2)
        /// Takes the backdrop out of `row`, up to `left` and `right` pixels
        /// in from its ends, and returns how far it showed from each.
        func clear(
            row: Int,
            left: Int,
            right: Int
        ) throws -> (left: Int, right: Int) {
            let under = (cutData + row * cut.bytesPerRow)
                .assumingMemoryBound(to: UInt8.self)
            let over = (whiteData + row * white.bytesPerRow)
                .assumingMemoryBound(to: UInt8.self)
            /// Whether the pixel in `column` lets the backdrop through, once
            /// it is taken out.
            func clearPixel(_ column: Int) throws -> Bool {
                let blue = column * 4
                let added = (blue..<blue + 3)
                    .map { Int(over[$0]) - Int(under[$0]) }
                guard added != [0, 0, 0] else { return false }
                let least = added.min() ?? 0
                let most = added.max() ?? 0
                guard least >= 0, most - least <= roundingSpread
                else { throw ShotError.changedDuringCapture(sceneId) }
                under[blue + 3] = UInt8(255 - added[1])
                return true
            }
            var shown = (left: 0, right: 0)
            while shown.left < left, try clearPixel(shown.left) {
                shown.left += 1
            }
            while shown.right < right,
                try clearPixel(cut.width - 1 - shown.right)
            {
                shown.right += 1
            }
            let hidden = cut.width - shown.left - shown.right
            guard
                memcmp(
                    under + shown.left * 4,
                    over + shown.left * 4,
                    hidden * 4
                ) == 0
            else { throw ShotError.changedDuringCapture(sceneId) }
            return shown
        }
        var top = (left: limit, right: limit)
        var bottom = top
        for inset in 0..<limit {
            top = try clear(row: inset, left: top.left, right: top.right)
            bottom = try clear(
                row: cut.height - 1 - inset,
                left: bottom.left,
                right: bottom.right
            )
        }
        for row in limit..<cut.height - limit {
            _ = try clear(row: row, left: 0, right: 0)
        }
        guard let image = cut.makeImage() else {
            throw ShotError.bitmapAllocationFailed(sceneId)
        }
        return image
    }

    /// How far apart rounding puts the lightness that the white backdrop adds
    /// to the colours of one pixel: each of the two pictures rounds each
    /// colour by up to half a step, so each difference is off by up to one.
    nonisolated private static let roundingSpread = 2

    /// `image` drawn in a bitmap of its own colour space, each pixel its
    /// blue, green, red and alpha bytes.
    nonisolated private static func bitmap(
        of image: CGImage,
        sceneId: String
    ) throws -> CGContext {
        guard let space = image.colorSpace,
            let context = CGContext(
                data: nil,
                width: image.width,
                height: image.height,
                bitsPerComponent: 8,
                bytesPerRow: 0,
                space: space,
                bitmapInfo: CGImageAlphaInfo.premultipliedFirst.rawValue
                    | CGBitmapInfo.byteOrder32Little.rawValue
            )
        else { throw ShotError.bitmapAllocationFailed(sceneId) }
        context.draw(
            image,
            in: CGRect(x: 0, y: 0, width: image.width, height: image.height)
        )
        return context
    }
}

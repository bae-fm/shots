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

    /// The picture of a window with rounded corners, taken over a black
    /// backdrop and over a white one, with the backdrop taken out: a pixel
    /// that covers the backdrop reads the same in both, and one that lets it
    /// through is lighter over white by what it lets through. The picture
    /// over black already has each colour multiplied by its alpha.
    ///
    /// The backdrop shows only past the window's edge, so in each row the
    /// pixels that let it through run in from the two ends. A difference
    /// between those runs means the scene changed between the pictures.
    nonisolated static func cutOut(
        overBlack: CGImage,
        overWhite: CGImage,
        sceneId: String
    ) throws -> CGImage {
        let cut = try bitmap(of: overBlack, sceneId: sceneId)
        let white = try bitmap(of: overWhite, sceneId: sceneId)
        guard cut.width == white.width, cut.height == white.height,
            let cutData = cut.data, let whiteData = white.data
        else { throw ShotError.bitmapAllocationFailed(sceneId) }
        for row in 0..<cut.height {
            let under = cutData + row * cut.bytesPerRow
            let over = whiteData + row * white.bytesPerRow
            guard memcmp(under, over, cut.width * 4) != 0 else { continue }
            let pixels = under.assumingMemoryBound(to: UInt8.self)
            let lighter = over.assumingMemoryBound(to: UInt8.self)
            /// Takes the backdrop out of the pixel in `column`, and returns
            /// whether the pixel let it through.
            func clear(_ column: Int) throws -> Bool {
                let blue = column * 4
                let colors = blue..<blue + 3
                if colors.allSatisfy({ pixels[$0] == lighter[$0] }) {
                    return false
                }
                guard colors.allSatisfy({ pixels[$0] <= lighter[$0] })
                else { throw ShotError.changedDuringCapture(sceneId) }
                let green = blue + 1
                pixels[blue + 3] = 255 - (lighter[green] - pixels[green])
                return true
            }
            var left = 0
            while left < cut.width, try clear(left) { left += 1 }
            var right = cut.width
            while right > left, try clear(right - 1) { right -= 1 }
            guard
                memcmp(
                    pixels + left * 4,
                    lighter + left * 4,
                    (right - left) * 4
                ) == 0
            else { throw ShotError.changedDuringCapture(sceneId) }
        }
        guard let image = cut.makeImage() else {
            throw ShotError.bitmapAllocationFailed(sceneId)
        }
        return image
    }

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

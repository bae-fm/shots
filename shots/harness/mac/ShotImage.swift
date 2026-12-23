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

    /// Whether each pixel of a picture is opaque, with its blue, green and
    /// red in `shades`. A pixel that no pictured window covers is transparent
    /// black.
    nonisolated static func isWhole(
        _ image: CGImage,
        in shades: ClosedRange<UInt8>,
        sceneId: String
    ) throws -> Bool {
        let context = try bitmap(of: image, sceneId: sceneId)
        // The context frees its pixels.
        defer { withExtendedLifetime(context) {} }
        guard let data = context.data else {
            throw ShotError.bitmapAllocationFailed(sceneId)
        }
        return (0..<context.height)
            .allSatisfy { row in
                let bytes = (data + row * context.bytesPerRow)
                    .assumingMemoryBound(to: UInt8.self)
                return (0..<context.width * 4)
                    .allSatisfy {
                        $0 % 4 == 3
                            ? bytes[$0] == 255 : shades.contains(bytes[$0])
                    }
            }
    }

    /// What differs between two pictures.
    enum Difference: Equatable, CustomStringConvertible {
        /// The pictures have these sizes, in pixels.
        case sizes(CGSize, CGSize)
        /// The pictures have one size, and `count` of their pixels differ,
        /// all of them within `bounds`, in pixels from the top left. No
        /// colour of a pixel differs by more than `largestStep`.
        case pixels(count: Int, bounds: CGRect, largestStep: Int)

        var description: String {
            switch self {
            case .sizes(let first, let second):
                "their sizes, \(Int(first.width))x\(Int(first.height)) and "
                    + "\(Int(second.width))x\(Int(second.height)) pixels"
            case .pixels(let count, let bounds, let largestStep):
                "\(count) \(count == 1 ? "pixel" : "pixels") in x "
                    + "\(Int(bounds.minX))-"
                    + "\(Int(bounds.maxX) - 1) and y \(Int(bounds.minY))-"
                    + "\(Int(bounds.maxY) - 1), by \(largestStep) at most in "
                    + "one colour"
            }
        }
    }

    /// The pictures of one scene that `cutOut` compares.
    struct Pair {
        let overBlack: CGImage
        let overWhite: CGImage
    }

    /// Why `cutOut` refuses a pair of pictures.
    enum Refusal: Error, CustomStringConvertible {
        /// The pictures differ away from the window's rounded corners, by
        /// this much there.
        case showsThrough(Difference)
        /// A pixel at the window's rounded corners got lighter over the white
        /// backdrop by other amounts in each colour than rounding explains.
        /// The two values are its blue, green and red over each backdrop.
        case unevenCorner(black: [UInt8], white: [UInt8])

        var description: String {
            switch self {
            case .showsThrough(let difference):
                "its pictures over black and over white differ away from its "
                    + "window's rounded corners, in \(difference)"
            case .unevenCorner(let black, let white):
                "a pixel at its window's rounded corners has the blue, green "
                    + "and red \(black) over black and \(white) over white, "
                    + "further apart than rounding puts them"
            }
        }
    }

    /// What differs between `first` and `second`; nil when they are alike.
    nonisolated static func difference(
        _ first: CGImage,
        _ second: CGImage,
        sceneId: String
    ) throws -> Difference? {
        let one = try bitmap(of: first, sceneId: sceneId)
        let other = try bitmap(of: second, sceneId: sceneId)
        // The contexts free their pixels.
        defer { withExtendedLifetime((one, other)) {} }
        guard one.width == other.width, one.height == other.height else {
            return .sizes(
                CGSize(width: one.width, height: one.height),
                CGSize(width: other.width, height: other.height)
            )
        }
        guard let oneData = one.data, let otherData = other.data else {
            throw ShotError.bitmapAllocationFailed(sceneId)
        }
        var differing = DifferingPixels()
        for row in 0..<one.height {
            differing.add(
                (oneData + row * one.bytesPerRow)
                    .assumingMemoryBound(to: UInt8.self),
                (otherData + row * other.bytesPerRow)
                    .assumingMemoryBound(to: UInt8.self),
                columns: 0..<one.width,
                row: row
            )
        }
        return differing.difference
    }

    /// The pixels that differ between two bitmaps of one size, gathered from
    /// one run of a row at a time.
    private struct DifferingPixels {
        private var count = 0
        private var left = Int.max
        private var right = Int.min
        private var top = Int.max
        private var bottom = Int.min
        private var largestStep = 0

        /// Adds the pixels in `columns` of `row` that differ between `first`
        /// and `second`, the row's bytes in each bitmap.
        mutating func add(
            _ first: UnsafeMutablePointer<UInt8>,
            _ second: UnsafeMutablePointer<UInt8>,
            columns: Range<Int>,
            row: Int
        ) {
            // Most rows are alike, which `memcmp` tells fastest.
            guard
                memcmp(
                    first + columns.lowerBound * 4,
                    second + columns.lowerBound * 4,
                    columns.count * 4
                ) != 0
            else { return }
            for column in columns {
                var step = 0
                for byte in column * 4..<column * 4 + 4 {
                    step = max(step, abs(Int(first[byte]) - Int(second[byte])))
                }
                guard step > 0 else { continue }
                count += 1
                left = min(left, column)
                right = max(right, column)
                top = min(top, row)
                bottom = max(bottom, row)
                largestStep = max(largestStep, step)
            }
        }

        var difference: Difference? {
            guard count > 0 else { return nil }
            return .pixels(
                count: count,
                bounds: CGRect(
                    x: left,
                    y: top,
                    width: right - left + 1,
                    height: bottom - top + 1
                ),
                largestStep: largestStep
            )
        }
    }

    /// The picture of a still window with rounded corners, taken over a black
    /// backdrop and over a white one, with the backdrop taken out: a pixel
    /// that covers the backdrop reads the same in both, and one that lets it
    /// through is lighter over white by what it lets through. The picture over
    /// black already has each colour multiplied by its alpha.
    ///
    /// White adds as much to each colour of a pixel, but for the window
    /// server's rounding (`roundingError`), which goes by the window's colour
    /// and size. A pixel whose colours are further apart fails. The rounding
    /// says nothing of whether the window stood still, which two pictures over
    /// one shade do (`difference`).
    ///
    /// The backdrop shows only outside the curves of the window's corners,
    /// which reach at most `corner` pixels along each edge: in each row there
    /// it runs in from the row's two ends, no further than in the row before
    /// it, nearer the window's top or bottom edge. A window that differs
    /// anywhere else lets the backdrop through its face. A refused pair
    /// throws its `Refusal`.
    ///
    /// A difference of one step is refused too, whichever way it goes and
    /// however few pixels have it. Rounding cannot be told from a backdrop
    /// that shows by a hair: over white, a window whose fill was 99.75 %
    /// opaque was one step lighter in each pixel of the bare fill, but with a
    /// system material and a 70 % opaque colour over the fill, 1,332,747 of
    /// 1,889,664 pixels differed by one step, most of them darker, in only
    /// part of the pixels of one flat colour.
    nonisolated static func cutOut(
        _ pair: Pair,
        corner: Int,
        sceneId: String
    ) throws -> CGImage {
        let cut = try bitmap(of: pair.overBlack, sceneId: sceneId)
        let white = try bitmap(of: pair.overWhite, sceneId: sceneId)
        // The context frees its pixels.
        defer { withExtendedLifetime(white) {} }
        guard cut.width == white.width, cut.height == white.height,
            let cutData = cut.data, let whiteData = white.data
        else { throw ShotError.bitmapAllocationFailed(sceneId) }
        let limit = min(corner, cut.width / 2, cut.height / 2)
        var throughFace = DifferingPixels()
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
                let even = added.allSatisfy { one in
                    one >= -roundingError
                        && added.allSatisfy { one - $0 <= 2 * roundingError }
                }
                guard even else {
                    throw Refusal.unevenCorner(
                        black: (blue..<blue + 3).map { under[$0] },
                        white: (blue..<blue + 3).map { over[$0] }
                    )
                }
                // Rounding can leave a pixel that hides nearly all of the
                // backdrop darker over white.
                under[blue + 3] = UInt8(255 - max(0, added[1]))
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
            throughFace.add(
                under,
                over,
                columns: shown.left..<cut.width - shown.right,
                row: row
            )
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
        if let difference = throughFace.difference {
            throw Refusal.showsThrough(difference)
        }
        guard let image = cut.makeImage() else {
            throw ShotError.bitmapAllocationFailed(sceneId)
        }
        return image
    }

    /// How far rounding puts the lightness that white adds to one colour of a
    /// pixel from what the pixel lets through, at most. Over 16 greys, the
    /// colours of corner pixels lie up to 1.2 steps from a straight line, so
    /// the window server rounds each colour more than twice, by up to half a
    /// step each time. Three times put a colour off by up to 1.5 steps, and
    /// the difference of two pictures by up to 3.
    nonisolated private static let roundingError = 3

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

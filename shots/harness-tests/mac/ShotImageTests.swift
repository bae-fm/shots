import CoreGraphics
import Testing

@testable import ShotHarness

/// The row of pixels that a picture over black and one over white leave once
/// the backdrop is out.
struct ShotImageTests {
    /// A pixel's blue, green, red and alpha bytes.
    private typealias Pixel = [UInt8]

    private let face: Pixel = [10, 20, 30, 255]

    private func bitmap(width: Int) throws -> CGContext {
        let space = try #require(CGColorSpace(name: CGColorSpace.sRGB))
        return try #require(
            CGContext(
                data: nil,
                width: width,
                height: 1,
                bitsPerComponent: 8,
                bytesPerRow: width * 4,
                space: space,
                bitmapInfo: CGImageAlphaInfo.premultipliedFirst.rawValue
                    | CGBitmapInfo.byteOrder32Little.rawValue
            )
        )
    }

    private func picture(_ row: [Pixel]) throws -> CGImage {
        let context = try bitmap(width: row.count)
        let bytes = try #require(context.data)
            .assumingMemoryBound(to: UInt8.self)
        for (index, byte) in row.joined().enumerated() { bytes[index] = byte }
        return try #require(context.makeImage())
    }

    private func cut(black: [Pixel], white: [Pixel]) throws -> [Pixel] {
        let image = try ShotImage.cutOut(
            overBlack: picture(black),
            overWhite: picture(white),
            sceneId: "a row"
        )
        let context = try bitmap(width: black.count)
        context.draw(
            image,
            in: CGRect(x: 0, y: 0, width: black.count, height: 1)
        )
        let bytes = try #require(context.data)
            .assumingMemoryBound(to: UInt8.self)
        return black.indices.map { column in
            (0..<4).map { bytes[column * 4 + $0] }
        }
    }

    @Test
    func thePixelsAtTheEndsAreAsClearAsTheWhiteTheyLetThrough() throws {
        #expect(
            try cut(
                black: [[0, 0, 0, 255], face, face, [17, 15, 15, 255]],
                white: [
                    [240, 240, 240, 255], face, face, [120, 116, 116, 255],
                ]
            ) == [[0, 0, 0, 15], face, face, [17, 15, 15, 154]]
        )
    }

    @Test
    func aRowThatHidesTheBackdropStaysAsItIs() throws {
        #expect(
            try cut(black: [face, face], white: [face, face]) == [face, face]
        )
    }

    @Test
    func aDifferenceInsideTheWindowMeansTheSceneChanged() throws {
        #expect(throws: ShotError.self) {
            try cut(
                black: [face, face, face],
                white: [face, [110, 120, 130, 255], face]
            )
        }
    }

    @Test
    func aPixelDarkerOverWhiteMeansTheSceneChanged() throws {
        #expect(throws: ShotError.self) {
            try cut(black: [face, face], white: [[5, 15, 25, 255], face])
        }
    }
}

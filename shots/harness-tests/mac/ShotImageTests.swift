import CoreGraphics
import Testing

@testable import ShotHarness

/// The pixels that a picture over black and one over white leave once the
/// backdrop is out.
struct ShotImageTests {
    /// A pixel's blue, green, red and alpha bytes.
    private typealias Pixel = [UInt8]

    private let face: Pixel = [10, 20, 30, 255]

    private func bitmap(width: Int, height: Int) throws -> CGContext {
        let space = try #require(CGColorSpace(name: CGColorSpace.sRGB))
        return try #require(
            CGContext(
                data: nil,
                width: width,
                height: height,
                bitsPerComponent: 8,
                bytesPerRow: width * 4,
                space: space,
                bitmapInfo: CGImageAlphaInfo.premultipliedFirst.rawValue
                    | CGBitmapInfo.byteOrder32Little.rawValue
            )
        )
    }

    private func picture(_ rows: [[Pixel]]) throws -> CGImage {
        let context = try bitmap(width: rows[0].count, height: rows.count)
        let bytes = try #require(context.data)
            .assumingMemoryBound(to: UInt8.self)
        for (index, byte) in rows.joined().joined().enumerated() {
            bytes[index] = byte
        }
        return try #require(context.makeImage())
    }

    /// Six rows of six pixels of the window's face, but for `changed`.
    private func window(
        _ changed: [(row: Int, column: Int, pixel: Pixel)] = []
    ) -> [[Pixel]] {
        var rows = [[Pixel]](
            repeating: [Pixel](repeating: face, count: 6),
            count: 6
        )
        for change in changed { rows[change.row][change.column] = change.pixel }
        return rows
    }

    /// The window's picture with the backdrop taken out of the two pixels
    /// next to each corner in each direction.
    private func cut(
        black: [[Pixel]],
        white: [[Pixel]]
    ) throws -> [[Pixel]] {
        let image = try ShotImage.cutOut(
            ShotImage.Pair(
                overBlack: picture(black),
                overWhite: picture(white)
            ),
            corner: 2,
            sceneId: "a window"
        )
        let width = black[0].count
        let context = try bitmap(width: width, height: black.count)
        context.draw(
            image,
            in: CGRect(x: 0, y: 0, width: width, height: black.count)
        )
        let bytes = try #require(context.data)
            .assumingMemoryBound(to: UInt8.self)
        return black.indices.map { row in
            (0..<width)
                .map { column in
                    (0..<4).map { bytes[(row * width + column) * 4 + $0] }
                }
        }
    }

    /// Whether the two pictures are refused as a window whose face lets the
    /// backdrop through.
    private func showsThrough(
        black: [[Pixel]],
        white: [[Pixel]]
    ) throws -> Bool {
        do {
            _ = try cut(black: black, white: white)
            return false
        }
        catch ShotImage.Refusal.showsThrough { return true }
    }

    private let lighterFace: Pixel = [110, 120, 130, 255]

    @Test
    func thePixelsAtTheCornersAreAsClearAsTheWhiteTheyLetThrough() throws {
        let rim: Pixel = [17, 15, 15, 255]
        #expect(
            try cut(
                black: window([
                    (0, 0, [0, 0, 0, 255]), (0, 1, rim), (1, 0, rim),
                    (5, 5, [0, 0, 0, 255]),
                ]),
                white: window([
                    (0, 0, [240, 240, 240, 255]),
                    (0, 1, [120, 116, 116, 255]),
                    (1, 0, [120, 116, 116, 255]),
                    (5, 5, [184, 184, 184, 255]),
                ])
            )
                == window([
                    (0, 0, [0, 0, 0, 15]), (0, 1, [17, 15, 15, 154]),
                    (1, 0, [17, 15, 15, 154]), (5, 5, [0, 0, 0, 71]),
                ])
        )
    }

    @Test
    func aPictureThatHidesTheBackdropStaysAsItIs() throws {
        #expect(try cut(black: window(), white: window()) == window())
    }

    /// The backdrop shows only outside the corners' curves: not in the
    /// window, at its edge between two corners, along its top past a corner,
    /// or in a corner under a row that hides the backdrop.
    @Test(arguments: [[(2, 2)], [(2, 0)], [(0, 0), (0, 1), (0, 2)], [(1, 0)]])
    func aBackdropThatShowsPastTheCornersFails(
        at places: [(Int, Int)]
    ) throws {
        let white = window(places.map { ($0.0, $0.1, lighterFace) })
        #expect(try showsThrough(black: window(), white: white))
    }

    /// A window that lets a hair of the backdrop through is one step lighter
    /// over white in each pixel, or, under a system material, one step darker
    /// in some of them.
    @Test(
        arguments: [
            [Pixel](repeating: [11, 21, 31, 255], count: 36),
            [Pixel](repeating: [9, 19, 29, 255], count: 36),
            [Pixel](repeating: [10, 20, 30, 255], count: 21)
                + [[9, 20, 30, 255]]
                + [Pixel](repeating: [10, 20, 30, 255], count: 14),
        ]
    )
    func aFaceThatDiffersByOneStepFails(white: [[UInt8]]) throws {
        let rows = stride(from: 0, to: 36, by: 6)
            .map { Array(white[$0..<$0 + 6]) }
        #expect(try showsThrough(black: window(), white: rows))
    }

    /// The window server rounds a pixel's colours apart, or a step darker
    /// over white where the window hides nearly all of the backdrop.
    @Test(
        arguments: [
            ([40, 36, 36, 255], [78, 77, 77, 255], 214),
            ([40, 36, 36, 255], [40, 35, 36, 255], 255),
        ] as [([UInt8], [UInt8], UInt8)]
    )
    func aCornersPixelIsClearHoweverItsColoursAreRounded(
        black: [UInt8],
        white: [UInt8],
        alpha: UInt8
    ) throws {
        #expect(
            try cut(
                black: window([(0, 0, black)]),
                white: window([(0, 0, white)])
            ) == window([(0, 0, black.prefix(3) + [alpha])])
        )
    }

    /// White lightens each colour of a corner's pixel alike, but for rounding:
    /// not one that gets darker, or lighter in one colour alone.
    @Test(arguments: [[40, 0, 36, 255], [140, 36, 36, 255]] as [[UInt8]])
    func aCornersPixelThatWhiteLightensUnevenlyFails(
        white: [UInt8]
    ) throws {
        do {
            _ = try cut(
                black: window([(0, 0, [40, 36, 36, 255])]),
                white: window([(0, 0, white)])
            )
            Issue.record("the pixel was taken for a clear one")
        }
        catch ShotImage.Refusal.unevenCorner {}
    }

    /// The difference of two pictures counts the pixels that differ, bounds
    /// them and gives the largest step of one colour.
    @Test
    func theDifferenceOfTwoPicturesIsThePixelsThatDiffer() throws {
        func difference(
            _ first: [[Pixel]],
            _ second: [[Pixel]]
        ) throws -> ShotImage.Difference? {
            try ShotImage.difference(
                picture(first),
                picture(second),
                sceneId: "a window"
            )
        }
        #expect(try difference(window(), window()) == nil)
        #expect(
            try difference(
                window(),
                window([(1, 4, [10, 21, 30, 255]), (3, 2, [7, 20, 32, 255])])
            )
                == .pixels(
                    count: 2,
                    bounds: CGRect(x: 2, y: 1, width: 3, height: 3),
                    largestStep: 3
                )
        )
        #expect(
            try difference(window(), Array(window().dropLast()))
                == .sizes(
                    CGSize(width: 6, height: 6),
                    CGSize(width: 6, height: 5)
                )
        )
    }

    @Test
    func aPictureIsWholeInAShadeWhenEachPixelHasIt() throws {
        func isWhole(_ last: Pixel) throws -> Bool {
            try ShotImage.isWhole(
                picture([
                    [[0, 0, 0, 255], [0, 0, 0, 255]], [[0, 0, 0, 255], last],
                ]),
                in: 0...0,
                sceneId: "a window"
            )
        }
        #expect(try isWhole([0, 0, 0, 255]))
        #expect(try !isWhole([0, 0, 9, 255]))
        // No window covers a transparent pixel.
        #expect(try !isWhole([0, 0, 0, 0]))
    }
}

import CoreGraphics
import Foundation
import ImageIO
import Testing

@testable import ShotHarness

/// The pictures that a refused scene leaves beside the shots.
@MainActor
struct RefusedPicturesTests {
    /// A new folder for a capture's shots.
    private func shotsFolder() throws -> URL {
        let out = FileManager.default.temporaryDirectory
            .appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(
            at: out,
            withIntermediateDirectories: true
        )
        return out
    }

    private func files(in out: URL) throws -> [String] {
        try FileManager.default.contentsOfDirectory(atPath: out.path).sorted()
    }

    /// Whether the PNG at `url` has the pixels of a flat picture in `gray`.
    private func isGray(_ url: URL, _ gray: CGFloat) throws -> Bool {
        let source = try #require(
            CGImageSourceCreateWithURL(url as CFURL, nil)
        )
        let image = try #require(
            CGImageSourceCreateImageAtIndex(source, 0, nil)
        )
        return try ShotImage.difference(
            image,
            flatPicture(gray: gray),
            sceneId: "mac.welcome"
        ) == nil
    }

    /// What the capture fails with when its pictures are `grays` in turn.
    private func failure(grays: [CGFloat]) async throws -> any Error {
        var rest = grays[...]
        do {
            _ = try await ShotRenderer.stillPicture(
                sceneId: "mac.welcome",
                by: ContinuousClock.now.advanced(by: HangGuard.duration)
            ) { _ in
                guard let gray = rest.popFirst() else {
                    throw Wait.TimedOut(file: #filePath, line: #line)
                }
                return try flatPicture(gray: gray)
            }
        }
        catch { return error }
        throw NotRefused()
    }

    private struct NotRefused: Error {}

    @Test
    func aSceneRefusedTwiceKeepsBothPairsAndNamesThem() async throws {
        let error = try await failure(grays: [0.1, 0.2, 0.1, 0.2, 0.1])
        let out = try shotsFolder()
        defer { try? FileManager.default.removeItem(at: out) }
        let why = RefusedPictures.keep(
            from: error,
            of: "mac.welcome",
            in: out
        )
        let pictures = [
            ("mac.welcome@macos.refused-1-over-black.png", 0.1),
            ("mac.welcome@macos.refused-1-over-white.png", 0.2),
            ("mac.welcome@macos.refused-2-over-black.png", 0.1),
            ("mac.welcome@macos.refused-2-over-white.png", 0.2),
        ]
        #expect(try files(in: out) == pictures.map(\.0))
        for (name, gray) in pictures {
            #expect(try isGray(out.appendingPathComponent(name), gray))
            #expect(why.contains(name))
        }
        #expect(why.hasPrefix("\(error)"))
    }

    /// The scene can also leave a window up, whose failure carries the
    /// refusal.
    @Test
    func aRefusalThatAnotherFailureCarriesKeepsItsPair() async throws {
        let refusal = try await failure(grays: [0.1, 0.2, 0.1])
        let out = try shotsFolder()
        defer { try? FileManager.default.removeItem(at: out) }
        _ = RefusedPictures.keep(
            from: ShotError.windowsLeftUp(
                "mac.welcome",
                ["a sheet"],
                after: refusal
            ),
            of: "mac.welcome",
            in: out
        )
        #expect(
            try files(in: out) == [
                "mac.welcome@macos.refused-1-over-black.png",
                "mac.welcome@macos.refused-1-over-white.png",
            ]
        )
    }

    @Test
    func aFailureThatIsNoRefusalKeepsNoPicture() throws {
        let out = try shotsFolder()
        defer { try? FileManager.default.removeItem(at: out) }
        let error = ShotError.noPicture("mac.welcome")
        #expect(
            RefusedPictures.keep(from: error, of: "mac.welcome", in: out)
                == "\(error)"
        )
        #expect(try files(in: out).isEmpty)
    }

    /// The reason still says why the scene failed, and what went wrong with
    /// the pictures.
    @Test
    func aPictureThatCannotBeWrittenIsSaidInTheReason() async throws {
        let error = try await failure(grays: [0.1, 0.2, 0.1])
        let why = RefusedPictures.keep(
            from: error,
            of: "mac.welcome",
            in: URL(fileURLWithPath: "/dev/null/shots")
        )
        #expect(why.hasPrefix("\(error)"))
        #expect(why.contains("could not write the pictures"))
    }
}

import AppKit
import SwiftUI
import Testing
import VisionKit

@testable import ShotHarness

/// A picture under VisionKit's overlay, which lets the person select the text
/// that Live Text read in it, over a text area of the app's own.
private struct PictureWithText: NSViewRepresentable {
    let picture: CGImage
    let analysis: ImageAnalysis

    func makeNSView(context: Context) -> NSView {
        let size = NSSize(width: 400, height: 200)
        let view = NSView(frame: NSRect(origin: .zero, size: size))
        let image = NSImageView(frame: view.bounds)
        image.image = NSImage(cgImage: picture, size: size)
        image.setAccessibilityLabel("Cover")
        let overlay = ImageAnalysisOverlayView(frame: view.bounds)
        overlay.preferredInteractionTypes = .textSelection
        overlay.isSupplementaryInterfaceHidden = true
        overlay.analysis = analysis
        let notes = NSTextView(
            frame: NSRect(x: 0, y: 0, width: 400, height: 40)
        )
        notes.string = "Notes"
        notes.setAccessibilityLabel("Notes")
        view.subviews = [image, overlay, notes]
        return view
    }

    func updateNSView(_ view: NSView, context: Context) {}
}

/// A pointer that stands in for the Mac's, which a test may not move while the
/// person can see it.
@MainActor
private final class StandInPointer: MacPointer {
    private(set) var location: CGPoint
    private(set) var moves = 0

    init(at location: CGPoint) {
        self.location = location
    }

    func move(to point: CGPoint) {
        location = point
        moves += 1
    }
}

/// What a scene shows whatever the person's pointer, the scene's own scroll
/// and Live Text did before its shot.
extension ShotDisplayTests {
    /// The person can leave the pointer on the shot display, where macOS says
    /// it is over the scene's window and over each sheet and panel there. It
    /// is on the main display before the scene is built.
    @Test
    func aSceneIsDrawnWithThePointerOffItsDisplay() async throws {
        let display = try ShotDisplay.leased()
        let bounds = CGDisplayBounds(display.id)
        let pointer = StandInPointer(
            at: CGPoint(x: bounds.midX, y: bounds.midY)
        )
        var whileBuilt: CGPoint?
        let scene = ShotScene(
            id: "a scene under the pointer",
            size: CGSize(width: 40, height: 40)
        ) {
            whileBuilt = pointer.location
            return ShotStage(Color.gray)
        }
        _ = try await render(scene, on: display, pointer: pointer)
        let place = try #require(whileBuilt)
        #expect(CGDisplayBounds(CGMainDisplayID()).contains(place))
        #expect(pointer.moves == 1)
    }

    @Test
    func aPointerOnTheShotDisplayMovesToTheMainDisplay() throws {
        let display = try ShotDisplay.leased()
        let bounds = CGDisplayBounds(display.id)
        let pointer = StandInPointer(
            at: CGPoint(x: bounds.midX, y: bounds.midY)
        )
        // Another of the Mac's displays stands in for the main one.
        let main = try #require(
            NSScreen.screens.compactMap(\.shotDisplayNumber)
                .first { $0 != display.id }
        )
        try display.moveAway(pointer, to: main)
        let other = CGDisplayBounds(main)
        #expect(pointer.location == CGPoint(x: other.midX, y: other.midY))
    }

    /// The pointer has no other display to go to, so no scene is drawn under
    /// it.
    @Test
    func aShotDisplayThatIsMainFailsTheScene() throws {
        let display = try ShotDisplay.leased()
        let bounds = CGDisplayBounds(display.id)
        let pointer = StandInPointer(
            at: CGPoint(x: bounds.midX, y: bounds.midY)
        )
        let error = #expect(throws: ShotError.self) {
            try display.moveAway(pointer, to: display.id)
        }
        guard case .shotDisplayIsMain = error else {
            Issue.record("\(String(describing: error))")
            return
        }
        #expect(pointer.moves == 0)
    }

    /// The person may be looking at the pointer on another display.
    @Test
    func aPointerOffTheShotDisplayStaysWhereItIs() throws {
        let display = try ShotDisplay.leased()
        let bounds = CGDisplayBounds(display.id)
        // The first point past the display's right edge.
        let pointer = StandInPointer(
            at: CGPoint(x: bounds.maxX, y: bounds.midY)
        )
        try display.moveAway(pointer)
        #expect(pointer.moves == 0)
    }

    /// AppKit shows an overlay scroll bar as a view scrolls, and fades it once
    /// the scroll ends. The shot shows the page and no scroll bar.
    @Test
    func aSceneThatScrollsItselfIsShotWithoutItsScrollBar() async throws {
        let display = try ShotDisplay.leased()
        let scene = ShotScene(
            id: "a page that scrolls itself",
            size: CGSize(width: 300, height: 200)
        ) {
            ShotStage(
                ScrollView {
                    Color.gray.frame(width: 300, height: 1_000)
                },
                isDrawn: { host in
                    guard let page = host.views(of: NSScrollView.self).first
                    else { return false }
                    let clip = page.contentView
                    guard clip.bounds.minY != 200 else { return true }
                    page.scrollerStyle = .overlay
                    clip.scroll(to: NSPoint(x: 0, y: 200))
                    page.reflectScrolledClipView(clip)
                    return false
                }
            )
        }
        let capture = try await render(scene, on: display)
        let image = try #require(NSBitmapImageRep(data: capture.png))
        // The scroll bar's strip, at the right edge.
        let greens = Set(
            try (0..<image.pixelsHigh)
                .flatMap { y in
                    try (image.pixelsWide - 32..<image.pixelsWide)
                        .map { x in
                            try #require(image.colorAt(x: x, y: y))
                                .greenComponent
                        }
                }
        )
        #expect(greens.count == 1, "\(greens)")
    }

    /// The person can select the text that Live Text read in a picture, and a
    /// board draws the picture whole: the list gives the picture and the app's
    /// own text area, and leaves out the text in the picture.
    @Test
    func aPicturesLiveTextIsNotListed() async throws {
        let display = try ShotDisplay.leased()
        let picture = try pictureOfWords("Harbor Lights")
        let analysis = try await ImageAnalyzer()
            .analyze(
                picture,
                orientation: .up,
                configuration: ImageAnalyzer.Configuration([.text])
            )
        #expect(analysis.hasResults(for: .text))
        let scene = ShotScene(
            id: "a picture with words",
            size: CGSize(width: 400, height: 200)
        ) {
            ShotStage(PictureWithText(picture: picture, analysis: analysis))
        }
        let elements = try await render(scene, on: display).elements.elements
        #expect(elements.contains { $0.role == "image" })
        #expect(
            elements.filter { $0.role == "field" }.map(\.value) == ["Notes"]
        )
    }

    /// A picture with `words` in black on white.
    private func pictureOfWords(_ words: String) throws -> CGImage {
        let size = NSSize(width: 800, height: 400)
        let picture = NSImage(size: size, flipped: false) { bounds in
            NSColor.white.setFill()
            bounds.fill()
            NSAttributedString(
                string: words,
                attributes: [
                    .font: NSFont.systemFont(ofSize: 90),
                    .foregroundColor: NSColor.black,
                ]
            )
            .draw(at: NSPoint(x: 80, y: 150))
            return true
        }
        return try #require(
            picture.cgImage(forProposedRect: nil, context: nil, hints: nil)
        )
    }
}

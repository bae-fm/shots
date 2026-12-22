import AppKit
import SwiftUI
import Testing
import VisionKit

@testable import ShotHarness

/// A view under the pointer that draws again each time `updates` changes:
/// SwiftUI asks where the pointer is after an update.
private struct HoverView: View {
    let state: HoverState

    var body: some View {
        Text(verbatim: "\(state.updates)")
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .background(Color.white)
            .onHover { if $0 { state.wasHovered = true } }
    }
}

/// What a `HoverView` draws, and whether the pointer ever hovered it.
@MainActor
@Observable
private final class HoverState {
    var updates = 0
    @ObservationIgnored
    var wasHovered = false
}

/// Live Text's reading of a picture, once it is there.
@MainActor
@Observable
private final class PictureReading {
    var analysis: ImageAnalysis?
}

/// A picture under VisionKit's overlay, which lets the person select the text
/// that Live Text read in it, over a text area of the app's own.
private struct PictureWithText: NSViewRepresentable {
    let picture: CGImage
    let reading: PictureReading

    func makeNSView(context: Context) -> NSView {
        let size = NSSize(width: 400, height: 200)
        let view = NSView(frame: NSRect(origin: .zero, size: size))
        let image = NSImageView(frame: view.bounds)
        image.image = NSImage(cgImage: picture, size: size)
        image.setAccessibilityLabel("Cover")
        let overlay = ImageAnalysisOverlayView(frame: view.bounds)
        overlay.preferredInteractionTypes = .textSelection
        overlay.isSupplementaryInterfaceHidden = true
        overlay.analysis = reading.analysis
        let notes = NSTextView(
            frame: NSRect(x: 0, y: 0, width: 400, height: 40)
        )
        notes.string = "Notes"
        notes.setAccessibilityLabel("Notes")
        view.subviews = [image, overlay, notes]
        return view
    }

    func updateNSView(_ view: NSView, context: Context) {
        for case let overlay as ImageAnalysisOverlayView in view.subviews {
            overlay.analysis = reading.analysis
        }
    }
}

/// The scroll view below `view`, or `view` itself.
@MainActor
private func scrollView(in view: NSView) -> NSScrollView? {
    view as? NSScrollView
        ?? view.subviews.lazy.compactMap(scrollView(in:)).first
}

/// What a scene shows whatever the person's pointer, the scene's own scroll
/// and Live Text did before its shot.
extension ShotDisplayTests {
    /// The window of a scene opens where the person's pointer rests, which
    /// stays where it is, and the view under the pointer never hovers.
    @Test
    func aViewUnderThePersonsPointerIsNotHovered() async throws {
        let personInput = try PersonInputDrop()
        defer { personInput.stop() }
        let pointer = NSEvent.mouseLocation
        let screen = try #require(
            NSScreen.screens.first { $0.frame.contains(pointer) }
        )
        let window = ShotPanel(
            contentRect: NSRect(
                x: pointer.x - screen.frame.minX - 20,
                y: pointer.y - screen.frame.minY - 20,
                width: 40,
                height: 40
            ),
            style: .borderless,
            screen: screen
        )
        window.isReleasedWhenClosed = false
        window.animationBehavior = .none
        window.alphaValue = 0
        let state = HoverState()
        let host = NSHostingView(rootView: HoverView(state: state))
        window.contentView = host
        window.orderFront(nil)
        defer { window.close() }
        #expect(window.frame.contains(pointer))
        for _ in 0..<10 {
            state.updates += 1
            try await Wait.untilSteady { host.fittingSize }
            try await Wait.frames(1, of: host)
        }
        #expect(!state.wasHovered)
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
                    guard let page = scrollView(in: host) else { return false }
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
        let reading = PictureReading()
        reading.analysis = try await ImageAnalyzer()
            .analyze(
                picture,
                orientation: .up,
                configuration: ImageAnalyzer.Configuration([.text])
            )
        #expect(reading.analysis?.hasResults(for: .text) == true)
        let scene = ShotScene(
            id: "a picture with words",
            size: CGSize(width: 400, height: 200)
        ) {
            ShotStage(PictureWithText(picture: picture, reading: reading))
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

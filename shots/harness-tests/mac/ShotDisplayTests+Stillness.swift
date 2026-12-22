import AppKit
import SwiftUI
import Testing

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

/// The scroll view below `view`, or `view` itself.
@MainActor
private func scrollView(in view: NSView) -> NSScrollView? {
    view as? NSScrollView
        ?? view.subviews.lazy.compactMap(scrollView(in:)).first
}

/// What a scene shows whatever the person's pointer and the scene's own scroll
/// did before its shot.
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
}

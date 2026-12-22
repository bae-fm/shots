import AppKit

/// A flat window of this app right under a scene's window, over the same
/// frame. A capture of an area of the screen is opaque: outside the window's
/// rounded corners it draws what lies under the window's shadow, which would
/// be the host's desktop picture. The backdrop puts a known colour there,
/// and two pictures over two colours tell how transparent each pixel is
/// (`ShotImage.cutOut`).
@MainActor
final class ShotBackdrop {
    enum Shade {
        case black
        case white

        fileprivate var color: NSColor {
            switch self {
            case .black: .black
            case .white: .white
            }
        }
    }

    private let window: NSWindow
    private let panel: NSPanel

    init(under window: NSWindow) {
        self.window = window
        panel = NSPanel(
            contentRect: window.frame,
            styleMask: [.borderless, .nonactivatingPanel],
            backing: .buffered,
            defer: false
        )
        panel.isReleasedWhenClosed = false
        panel.animationBehavior = .none
        panel.hidesOnDeactivate = false
        panel.hasShadow = false
        panel.ignoresMouseEvents = true
        panel.level = window.level
    }

    /// Draws the backdrop in `shade`, and returns once the display shows it
    /// under the window.
    func show(
        _ shade: Shade,
        scene: ShotScene,
        requiring placement: Wait.Requirement,
        by end: ContinuousClock.Instant
    ) async throws {
        guard let view = window.contentView else {
            throw ShotError.noContentView(scene.id)
        }
        panel.backgroundColor = shade.color
        panel.order(.below, relativeTo: window.windowNumber)
        panel.displayIfNeeded()
        CATransaction.flush()
        // The window server shows what AppKit drew at the display's next
        // frame, which the second frame follows.
        try await Wait.frames(2, of: view, requiring: placement, by: end)
    }

    func close() {
        panel.close()
        CATransaction.flush()
    }
}

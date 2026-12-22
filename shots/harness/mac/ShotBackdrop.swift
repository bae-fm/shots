import AppKit

/// A flat window of this app right under a scene's window, over the free area
/// of the shot display. A capture of an area of the screen is opaque: outside
/// the window's rounded corners it draws what lies under the window's shadow,
/// which would be the host's desktop picture. The backdrop puts a known
/// colour there, and two pictures over two colours tell how transparent each
/// pixel is (`ShotImage.cutOut`).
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

        /// The colours of a pixel that shows the backdrop, also under a
        /// window's shadow, which only darkens it, by less than half.
        var shown: ClosedRange<UInt8> {
            switch self {
            case .black: 0...0
            case .white: 128...255
            }
        }
    }

    private let window: NSWindow
    private let panel: NSPanel
    /// The bottom right point of the backdrop, in the window server's
    /// coordinates, which tells whether the server shows the backdrop
    /// (`draw`). The scene's window is at the top left of the free area, and
    /// its pictures leave this point out.
    let probe: CGRect

    init(under window: NSWindow, on display: ShotDisplay) throws {
        self.window = window
        let screen = try display.screen()
        let room = screen.visibleFrame
        let bounds = CGDisplayBounds(display.id)
        probe = CGRect(
            x: bounds.minX + room.maxX - screen.frame.minX - 1,
            y: bounds.minY + screen.frame.maxY - room.minY - 1,
            width: 1,
            height: 1
        )
        panel = NSPanel(
            contentRect: room,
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

    /// Hands the window server the backdrop in `shade`, under the window. The
    /// server draws it at a later frame of the display and tells the app of
    /// none, so a picture of `probe` says whether it did (`Shade.shown`).
    func draw(_ shade: Shade) {
        panel.backgroundColor = shade.color
        panel.order(.below, relativeTo: window.windowNumber)
        panel.displayIfNeeded()
        CATransaction.flush()
    }

    func close() {
        panel.close()
        CATransaction.flush()
    }
}

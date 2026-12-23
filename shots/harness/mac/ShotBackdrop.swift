import AppKit

/// A flat window of this app right under a scene's window, over the whole
/// shot display. A picture of the app's windows has the backdrop in it
/// where the scene's window lets it through, as outside the window's rounded
/// corners, under the window's shadow. The backdrop puts a known colour
/// there, and two pictures over two colours tell how transparent each pixel
/// is (`ShotImage.cutOut`).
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

        /// The colours of a pixel beside a window that shows the backdrop. The
        /// window's rim lightens a black backdrop there by a step or so, and
        /// the window's shadow leaves about two thirds of a white one, so
        /// shadows of several windows leave it lighter than any rim leaves
        /// black.
        var shown: ClosedRange<UInt8> {
            switch self {
            case .black: 0...15
            case .white: 16...255
            }
        }
    }

    private let window: NSWindow
    private let panel: NSPanel

    init(under window: NSWindow, on display: ShotDisplay) throws {
        self.window = window
        panel = NSPanel(
            contentRect: try display.screen().frame,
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
    /// none, so each picture says itself whether the server had
    /// (`strips(beside:on:)`).
    func draw(_ shade: Shade) {
        panel.backgroundColor = shade.color
        panel.order(.below, relativeTo: window.windowNumber)
        panel.displayIfNeeded()
        CATransaction.flush()
    }

    /// Where a picture of windows that lie in `frame` shows the backdrop
    /// beside them, on a display with these `bounds`: a strip one point wide
    /// along each edge of `frame`, one point away from it, where the rim that
    /// the window server draws around a window has all but ended. An edge at the display's own
    /// edge has no strip.
    nonisolated static func strips(
        beside frame: CGRect,
        on bounds: CGRect
    ) -> [CGRect] {
        let outer = frame.insetBy(dx: -2, dy: -2)
        return [
            CGRect(x: outer.minX, y: outer.minY, width: outer.width, height: 1),
            CGRect(
                x: outer.minX,
                y: outer.maxY - 1,
                width: outer.width,
                height: 1
            ),
            CGRect(
                x: outer.minX,
                y: outer.minY,
                width: 1,
                height: outer.height
            ),
            CGRect(
                x: outer.maxX - 1,
                y: outer.minY,
                width: 1,
                height: outer.height
            ),
        ]
        .map { $0.intersection(bounds) }
        .filter { !$0.isEmpty }
    }

    func close() {
        panel.close()
        CATransaction.flush()
    }
}

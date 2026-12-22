import AppKit
import VisionKit

/// The text that Live Text read in the pictures of a window. VisionKit's overlay
/// over a picture lists the text as a text area of its own, which the person can
/// select, and a board draws the picture whole.
@MainActor
enum PictureText {
    /// The text areas that the overlays in `window` and the sheets over it
    /// list.
    static func areas(in window: NSWindow) -> [any NSAccessibilityProtocol] {
        ([window] + window.hungSheets)
            .compactMap(\.contentView)
            .flatMap(overlays(below:))
            .flatMap { $0.accessibilityChildren() ?? [] }
            .compactMap { $0 as? any NSAccessibilityProtocol }
            .filter { $0.accessibilityRole() == .textArea }
    }

    private static func overlays(below view: NSView)
        -> [ImageAnalysisOverlayView]
    {
        (view as? ImageAnalysisOverlayView).map { [$0] }
            ?? view.subviews.flatMap(overlays(below:))
    }
}

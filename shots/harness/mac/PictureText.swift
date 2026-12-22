import AppKit
import VisionKit

/// The text that Live Text read in the pictures of a window. VisionKit's overlay
/// over a picture lists the text as a text area of its own, which the person can
/// select, and a board draws the picture whole.
@MainActor
enum PictureText {
    /// The text areas that the overlays in `window` and the sheets over it
    /// list.
    static func areas(
        in window: NSWindow,
        subject: String
    ) throws -> [any NSAccessibilityProtocol] {
        try ([window] + window.hungSheets)
            .flatMap { $0.views(of: ImageAnalysisOverlayView.self) }
            .flatMap { $0.accessibilityChildren() ?? [] }
            .map { child in
                guard let element = child as? any NSAccessibilityProtocol
                else {
                    throw AccessibilityTree.ReadError.pictureTextNotAnElement(
                        subject,
                        child: String(describing: child)
                    )
                }
                return element
            }
            .filter { $0.accessibilityRole() == .textArea }
    }
}

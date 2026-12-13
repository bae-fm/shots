import UIKit

/// Hides the text caret of each field and text view a shot draws. The caret
/// blinks, so two shots of one screen would differ where it shows, and a
/// board draws none. The field keeps the focus, and the keyboard stays up.
@MainActor
enum ShotCaret {
    /// Hides the cursor views in the laid-out scene. UIKit can keep drawing
    /// a cursor in the field editor after its selection display interaction
    /// receives a replacement.
    static func hide(below view: UIView) {
        if view is any UITextCursorView {
            view.isHidden = true
        }
        for subview in view.subviews { hide(below: subview) }
    }
}

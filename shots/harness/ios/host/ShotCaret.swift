import UIKit

/// Hides the text caret of each field and text view a shot draws. The caret
/// blinks, so two shots of one screen would differ where it shows, and a
/// board draws none. The field keeps the focus, and the keyboard stays up.
@MainActor
enum ShotCaret {
    /// Gives each selection display interaction a blank cursor. UIKit can
    /// leave the previous cursor attached to the field editor, so detach it
    /// after installing the blank view that subsequent selection updates use.
    static func hide(below view: UIView) {
        for case let display as UITextSelectionDisplayInteraction in view
            .interactions
        {
            let cursor = display.cursorView
            guard !(cursor is NoCaret) else { continue }
            display.cursorView = NoCaret()
            cursor.removeFromSuperview()
        }
        for subview in view.subviews { hide(below: subview) }
    }
}

/// A caret that draws nothing and never blinks.
private final class NoCaret: UIView, UITextCursorView {
    var isBlinking = false

    func resetBlinkAnimation() {}
}

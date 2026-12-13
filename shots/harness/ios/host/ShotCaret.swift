import UIKit

/// Hides the text caret of each field and text view a shot draws. The caret
/// blinks, so two shots of one screen would differ where it shows, and a
/// board draws none. The field keeps the focus, and the keyboard stays up.
@MainActor
enum ShotCaret {
    /// Hides the cursor of a field that takes focus after the scene settles.
    /// UIKit posts the editing notification from the field that began editing.
    static func watchEditing(
        in scene: UIWindowScene,
        from center: NotificationCenter
    ) -> [any NSObjectProtocol] {
        [
            UITextField.textDidBeginEditingNotification,
            UITextView.textDidBeginEditingNotification,
        ]
        .map { name in
            center.addObserver(forName: name, object: nil, queue: .main) {
                [weak scene] notification in
                guard let field = notification.object as? UIView else { return }
                MainActor.assumeIsolated {
                    guard let scene, field.window?.windowScene === scene
                    else { return }
                    hide(below: field)
                }
            }
        }
    }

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

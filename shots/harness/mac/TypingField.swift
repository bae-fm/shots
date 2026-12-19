import AppKit

private let logger = ShotLog("TypingField")

/// The field that takes the keys typed in the window that draws as key. The
/// renderer draws a scene's key window with the key appearance and does not
/// make it key (`KeyAppearance`), and the accessibility API reports a field
/// as focused only in the key window. A tree read gives the field an
/// identifier of its own for the read, and lists the element that carries it
/// as focused.
@MainActor
struct TypingField {
    /// The identifier the field carries during the read.
    let token: String
    private let field: NSView
    private let previous: String

    /// Gives the field edited by the first responder of `read`, or of a
    /// sheet hung from it, whichever draws as key, an identifier of its
    /// own; nil when neither draws as key or its first responder edits no
    /// text.
    static func mark(in read: NSWindow) -> TypingField? {
        guard
            let window = ([read] + read.hungSheets)
                .first(where: { KeyAppearance.shows(.key, $0) })
        else {
            logger.info(
                "\(read.className) and its sheets draw as key nowhere, so no field takes the keys"
            )
            return nil
        }
        guard let editor = window.firstResponder as? NSTextView else {
            logger.info(
                "\(window.className) draws as key, and its first responder \(String(describing: window.firstResponder)) edits no text"
            )
            return nil
        }
        // A field edits its text in its window's field editor, whose
        // delegate is the field. A text view edits its own text.
        guard
            let field = editor.isFieldEditor
                ? editor.delegate as? NSView : editor
        else {
            logger.info(
                "the field editor of \(window.className) edits no view's text"
            )
            return nil
        }
        logger.info("\(String(describing: field)) takes the keys typed")
        let marked = TypingField(
            token: UUID().uuidString,
            field: field,
            previous: field.accessibilityIdentifier()
        )
        field.setAccessibilityIdentifier(marked.token)
        return marked
    }

    /// Gives the field back the identifier it had.
    func unmark() {
        field.setAccessibilityIdentifier(previous)
    }
}

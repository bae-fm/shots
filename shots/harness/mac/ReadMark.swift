import AppKit

/// An identifier that a tree read gives one window or view of the app for
/// the read alone, so that the read tells apart the element the
/// accessibility API lists for it. `remove` gives the window or view back
/// the identifier it had.
@MainActor
struct ReadMark {
    /// The identifier the window or view carries during the read.
    let token = UUID().uuidString
    private let marked: any Identified
    private let previous: String

    /// Gives `marked` an identifier of its own.
    init(_ marked: any Identified) {
        self.marked = marked
        previous = marked.accessibilityIdentifier()
        marked.setAccessibilityIdentifier(token)
    }

    /// Gives the window or view back the identifier it had.
    func remove() {
        marked.setAccessibilityIdentifier(previous)
    }
}

/// A window or view, whose accessibility identifier a read sets.
@MainActor
protocol Identified: AnyObject {
    func accessibilityIdentifier() -> String
    func setAccessibilityIdentifier(_ identifier: String?)
}

extension NSWindow: Identified {}
extension NSView: Identified {}

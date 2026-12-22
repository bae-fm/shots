import AppKit

/// An identifier that a tree read gives one window, view or other element of
/// the app for the read alone, so that the read tells apart the element the
/// accessibility API lists for it. `remove` gives it back the identifier it had.
@MainActor
struct ReadMark {
    /// The identifier the element carries during the read.
    let token = UUID().uuidString
    private let marked: any NSAccessibilityProtocol
    private let previous: String?

    /// Gives `marked` an identifier of its own.
    init(_ marked: any NSAccessibilityProtocol) {
        self.marked = marked
        previous = marked.accessibilityIdentifier()
        marked.setAccessibilityIdentifier(token)
    }

    /// Gives the element back the identifier it had.
    func remove() {
        marked.setAccessibilityIdentifier(previous)
    }
}

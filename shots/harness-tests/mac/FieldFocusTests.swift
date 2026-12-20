import AppKit
import Testing

@testable import ShotHarness

/// How the list reads which field takes the keys typed, in a window the
/// renderer draws as key without making it key.
@MainActor
struct FieldFocusTests {
    /// A window with a field that takes the keys and one that does not.
    private func window(at y: CGFloat) -> NSWindow {
        NSApplication.shared.setActivationPolicy(.accessory)
        NSApplication.shared.finishLaunching()
        let window = NSWindow(
            contentRect: NSRect(x: 0, y: y, width: 400, height: 120),
            styleMask: [.titled],
            backing: .buffered,
            defer: false
        )
        window.isReleasedWhenClosed = false
        window.alphaValue = 0
        let name = NSTextField(string: "Ana")
        name.frame = NSRect(x: 20, y: 60, width: 300, height: 24)
        let address = NSTextField(string: "ana@example.com")
        address.frame = NSRect(x: 20, y: 20, width: 300, height: 24)
        window.contentView?.addSubview(name)
        window.contentView?.addSubview(address)
        window.orderFront(nil)
        window.makeFirstResponder(name)
        return window
    }

    private func focus(in window: NSWindow) throws -> [Bool?] {
        try ShotElementList.read(
            board: "mac.welcome.create.name",
            window: window,
            overlays: [],
            size: window.frame.size,
            scale: 2
        )
        .elements
        .filter { $0.role == "field" }
        .map(\.focused)
    }

    /// mac.welcome.create.name: the shot draws the name field's focus ring
    /// in a window that draws as key, and the list says the field is
    /// focused, though the window is not the key window.
    @Test
    func listsTheFieldThatTakesTheKeysOfAWindowDrawnAsKey() throws {
        let window = window(at: 0)
        defer { window.close() }
        try KeyAppearance.give(.key, to: window, from: [], scene: "test")
        #expect(!window.isKeyWindow)
        #expect(try focus(in: window) == [true, false])
    }

    /// A window that another window's key look leaves inactive lists no
    /// field as focused, though its first responder edits one.
    @Test
    func listsNoFocusInAWindowThatDoesNotDrawAsKey() throws {
        let window = window(at: 0)
        let other = self.window(at: 200)
        defer {
            window.close()
            other.close()
        }
        try KeyAppearance.give(.key, to: other, from: [window], scene: "test")
        #expect(try focus(in: window) == [false, false])
    }

    /// mac.welcome.create.name: a window whose typing field is a text field
    /// also holds a labelled text view with no identifier, whose text area AppKit
    /// answers the identifier read of with a general failure. The list still
    /// reads, and says the text field is focused.
    @Test
    func listsTheFocusedFieldBesideATextViewWithNoIdentifier() throws {
        let window = window(at: 0)
        defer { window.close() }
        let notes = NSTextView(
            frame: NSRect(x: 20, y: 90, width: 300, height: 24)
        )
        notes.string = "Notes"
        notes.setAccessibilityLabel("Notes")
        window.contentView?.addSubview(notes)
        try KeyAppearance.give(.key, to: window, from: [], scene: "test")
        let focused = try focus(in: window)
        #expect(focused.count == 3)
        #expect(focused.filter { $0 == true }.count == 1)
    }
}

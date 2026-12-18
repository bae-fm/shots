import AppKit
import Testing

@testable import ShotHarness

/// How the list reads the text a field selects.
@MainActor
struct FieldSelectionTests {
    /// A window with one field that holds an address and one that holds a
    /// name, the first editing with its whole text selected.
    private func window() -> NSWindow {
        NSApplication.shared.setActivationPolicy(.accessory)
        NSApplication.shared.finishLaunching()
        let window = NSWindow(
            contentRect: NSRect(x: 0, y: 0, width: 400, height: 120),
            styleMask: [.titled],
            backing: .buffered,
            defer: false
        )
        window.isReleasedWhenClosed = false
        window.alphaValue = 0
        let address = NSTextField(string: "dan@example.com")
        address.frame = NSRect(x: 20, y: 60, width: 300, height: 24)
        let name = NSTextField(string: "Music")
        name.frame = NSRect(x: 20, y: 20, width: 300, height: 24)
        window.contentView?.addSubview(address)
        window.contentView?.addSubview(name)
        window.orderFront(nil)
        window.makeFirstResponder(address)
        address.currentEditor()?.selectAll(nil)
        return window
    }

    /// mac.settings.invite.dropbox: the shot selects all of the address in
    /// the focused field, and the list says so of that field alone.
    @Test
    func listsTheWordsAFieldSelects() throws {
        let window = window()
        defer { window.close() }
        let list = try ShotElementList.read(
            board: "mac.settings.invite.dropbox",
            window: window,
            overlays: [],
            size: window.frame.size,
            scale: 2
        )
        let fields = list.elements.filter { $0.role == "field" }
        #expect(fields.map(\.value) == ["dan@example.com", "Music"])
        #expect(fields.map(\.selection) == ["dan@example.com", nil])
    }
}

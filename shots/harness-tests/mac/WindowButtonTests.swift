import AppKit
import Testing

@testable import ShotHarness

/// What the tree lists of a window's title-bar buttons.
@MainActor
struct WindowButtonTests {
    /// The full-screen button holds the view of its menu, which the
    /// window-button service draws and answers for: the tree lists each
    /// window button and nothing it holds, so the read asks that service
    /// nothing.
    @Test
    func listsEachWindowButtonAndNothingItHolds() throws {
        // AppKit answers the accessibility API for a process once its
        // application has finished launching.
        NSApplication.shared.setActivationPolicy(.accessory)
        NSApplication.shared.finishLaunching()
        let window = NSWindow(
            contentRect: NSRect(x: 0, y: 0, width: 400, height: 300),
            styleMask: [.titled, .closable, .miniaturizable, .resizable],
            backing: .buffered,
            defer: false
        )
        window.isReleasedWhenClosed = false
        window.orderFront(nil)
        defer { window.close() }
        let nodes = try AccessibilityTree.read(of: window, subject: "window")
            .nodes
        let buttons = nodes.indices.filter {
            nodes[$0].subrole.map(AccessibilityTree.windowButtons.contains)
                == true
        }
        #expect(buttons.count == 3)
        #expect(
            nodes.filter { $0.parent.map(buttons.contains) == true }.isEmpty
        )
    }
}

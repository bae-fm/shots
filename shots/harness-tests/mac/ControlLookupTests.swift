import AppKit
import ApplicationServices
import Testing

@testable import ShotHarness

/// The lookup of one control of a window, and how a failed read names the
/// element it was made of.
@MainActor
struct ControlLookupTests {
    /// A window with two buttons named Queue, the first turned off and each
    /// at its own height, and one named Play.
    private func window() -> NSWindow {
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
        // The tree lists a clear window too, and nobody at the Mac sees it.
        window.alphaValue = 0
        for (index, title) in ["Queue", "Queue", "Queue", "Play"].enumerated() {
            let button = NSButton(title: title, target: nil, action: nil)
            button.isEnabled = index != 0
            button.frame.origin = NSPoint(x: 20, y: 40 * index + 20)
            window.contentView?.addSubview(button)
        }
        window.orderFront(nil)
        return window
    }

    private func lookUp(_ name: String, in window: NSWindow) throws
        -> AccessibilityTree.Node?
    {
        try AccessibilityTree.control(
            of: window,
            role: kAXButtonRole,
            subject: "window",
            named: { $0 == name }
        )
    }

    /// The control found is the first enabled one of the full read, with the
    /// box that read gives it.
    @Test
    func findsTheFirstEnabledControlOfAName() throws {
        let window = window()
        defer { window.close() }
        let listed = try AccessibilityTree.read(of: window, subject: "window")
            .nodes
            .filter { $0.title == "Queue" }
        let expected = try #require(listed.first { $0.enabled })
        #expect(listed.count == 3)

        let found = try #require(try lookUp("Queue", in: window))

        #expect(found.enabled)
        #expect(found.role == kAXButtonRole)
        #expect(found.frame == expected.frame)
        #expect(found.parent == nil)
    }

    @Test
    func findsNoControlOfANameTheWindowLacks() throws {
        let window = window()
        defer { window.close() }

        #expect(try lookUp("Shuffle", in: window) == nil)
    }

    /// The element of a process that does not exist answers no read, so the
    /// error names it by the elements that hold it.
    @Test
    func aFailedReadNamesTheElementAndWhatHoldsIt() throws {
        let window = window()
        defer { window.close() }
        let listed = try AccessibilityTree.listedWindow(
            window,
            subject: "window"
        )
        let gone = AXUIElementCreateApplication(pid_t(Int32.max))

        let error = #expect(
            throws: AccessibilityTree.ReadError.AttributeFailure.self
        ) {
            try AccessibilityTree.Reader.naming(
                gone,
                under: [listed.element],
                subject: "the grid"
            ) {
                try AccessibilityTree.Reader.frame(of: gone)
            }
        }

        let words = try #require(error).description
        #expect(words.contains(kAXPositionAttribute))
        #expect(words.contains("an element under AXWindow"))
        #expect(words.contains("in the grid's window"))
    }

    @Test
    func describesAnElementByItsRoleNameAndHolders() throws {
        let window = window()
        defer { window.close() }
        let listed = try AccessibilityTree.listedWindow(
            window,
            subject: "window"
        )
        let play = try #require(
            try AccessibilityTree.Reader
                .children(
                    of: listed.element,
                    subject: "window"
                )
                .first {
                    try AccessibilityTree.Reader.string($0, kAXTitleAttribute)
                        == "Play"
                }
        )

        let words = AccessibilityTree.Reader.described(
            play,
            under: [listed.element]
        )

        #expect(words.hasPrefix("AXButton \"Play\" at "))
        #expect(words.hasSuffix(" under AXWindow"))
    }

    /// An element of another process is not the window's to read.
    @Test
    func leavesOutTheElementsOfAnotherProcess() {
        let own = AXUIElementCreateApplication(getpid())
        let other = AXUIElementCreateApplication(1)

        let kept = AccessibilityTree.Reader.ofThisProcess([other, own])

        #expect(kept.count == 1)
        #expect(kept.first.map { CFEqual($0, own) } == true)
    }
}

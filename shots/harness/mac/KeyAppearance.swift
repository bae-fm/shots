import AppKit

/// A window's key and main appearances, which AppKit and the window server
/// keep apart from the Mac's key focus and from the app's key and main
/// windows. A window with the key appearance draws its focused field's ring,
/// its controls' accent and its title bar's buttons as the key window does,
/// and one with the main appearance draws its title bar as the main window
/// under a key sheet or alert does. Neither takes the key focus from the app
/// that holds it, so window tests on the same Mac keep their menus and
/// keyboard. AppKit declares these calls only in its own headers; `require`
/// fails the capture when AppKit lacks them.
@MainActor
enum KeyAppearance {
    /// What a window posts as its key appearance changes. AppKit posts
    /// nothing as a main appearance changes.
    static let changes = [
        "NSWindowDidAcquireKeyAppearanceNotification",
        "NSWindowDidResignKeyAppearanceNotification",
    ]
    .map { Notification.Name($0) }

    /// Fails when AppKit does not answer the calls this type makes.
    static func require() throws {
        let selectors = [
            #selector(getter: Calls.hasKeyAppearance),
            #selector(getter: Calls.hasMainAppearance),
            #selector(Calls.acquireKeyAppearance),
            #selector(Calls.resignKeyAppearance),
            #selector(Calls.acquireMainAppearance),
            #selector(Calls.resignMainAppearance),
        ]
        for selector in selectors
        where !NSWindow.instancesRespond(to: selector) {
            throw ShotError.noKeyAppearance(NSStringFromSelector(selector))
        }
    }

    /// Whether `window` draws as the key window does.
    static func showsKey(_ window: NSWindow) -> Bool {
        calls(window).hasKeyAppearance
    }

    /// Whether `window` draws as the main window under a key sheet or alert
    /// does.
    static func showsMain(_ window: NSWindow) -> Bool {
        calls(window).hasMainAppearance
    }

    /// Gives `window` the key appearance and takes it from each of `others`
    /// that has it, as AppKit moves the key from window to window.
    static func giveKey(to window: NSWindow, from others: [NSWindow]) {
        for other in others where other !== window && showsKey(other) {
            calls(other).resignKeyAppearance()
            redraw(other)
        }
        if !showsKey(window) {
            calls(window).acquireKeyAppearance()
            redraw(window)
        }
    }

    /// Gives `window` the main appearance and takes it from each of `others`
    /// that has it, as AppKit moves main from window to window.
    static func giveMain(to window: NSWindow, from others: [NSWindow]) {
        for other in others where other !== window && showsMain(other) {
            calls(other).resignMainAppearance()
            redraw(other)
        }
        if !showsMain(window) {
            calls(window).acquireMainAppearance()
            redraw(window)
        }
    }

    /// Marks each view of `window`, its frame included, to draw again: AppKit
    /// draws again none of a window's views when one of its appearances
    /// changes after it has drawn, so its buttons and title bar would keep
    /// the look they had.
    private static func redraw(_ window: NSWindow) {
        func mark(_ view: NSView) {
            view.needsDisplay = true
            view.subviews.forEach(mark)
        }
        // A window with no content draws nothing of its own to change.
        if let frame = window.contentView?.superview { mark(frame) }
    }

    private static func calls(_ window: NSWindow) -> Calls {
        unsafeBitCast(window, to: Calls.self)
    }
}

/// NSWindow's appearance calls, which `require` checks it answers.
@objc
private protocol Calls {
    var hasKeyAppearance: Bool { get }
    var hasMainAppearance: Bool { get }
    func acquireKeyAppearance()
    func resignKeyAppearance()
    func acquireMainAppearance()
    func resignMainAppearance()
}

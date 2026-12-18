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

    /// The two appearances a window draws in use.
    enum Appearance {
        /// The key window's look: its focused field's ring, its controls'
        /// accent and its title bar's buttons.
        case key
        /// The main window's look under a key sheet or alert: its title bar.
        case main
    }

    /// Whether `window` draws with `appearance`.
    static func shows(_ appearance: Appearance, _ window: NSWindow) -> Bool {
        switch appearance {
        case .key: calls(window).hasKeyAppearance
        case .main: calls(window).hasMainAppearance
        }
    }

    /// Gives `window` `appearance`, when there is one, and takes it from each
    /// of `others` that has it, as AppKit moves the key or main from window
    /// to window. Fails, naming `scene`, when a window it changes has no
    /// frame view to draw the change.
    static func give(
        _ appearance: Appearance,
        to window: NSWindow?,
        from others: [NSWindow],
        scene: String
    ) throws {
        for other in others
        where other !== window && shows(appearance, other) {
            switch appearance {
            case .key: calls(other).resignKeyAppearance()
            case .main: calls(other).resignMainAppearance()
            }
            try redraw(other, scene: scene)
        }
        if let window, !shows(appearance, window) {
            switch appearance {
            case .key: calls(window).acquireKeyAppearance()
            case .main: calls(window).acquireMainAppearance()
            }
            try redraw(window, scene: scene)
        }
    }

    /// Marks each view of `window`, its frame included, to draw again: AppKit
    /// draws again none of a window's views when one of its appearances
    /// changes after it has drawn, so its buttons and title bar would keep
    /// the look they had.
    private static func redraw(_ window: NSWindow, scene: String) throws {
        guard let frame = window.contentView?.superview else {
            throw ShotError.noFrameView(scene)
        }
        func mark(_ view: NSView) {
            view.needsDisplay = true
            view.subviews.forEach(mark)
        }
        mark(frame)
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

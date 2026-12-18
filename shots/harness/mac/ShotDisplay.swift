import AppKit

/// The virtual display a capture draws its windows on: 1600 by 1200 points
/// at two pixels per point. A shot taken from a real display would depend on
/// that display: a small display leaves less free area than the library
/// window's scenes need, and a display at 1 pixel a point would back the
/// window at half the shot's scale. On this display every Mac draws a window
/// scene the same way, and the window server still composes the window with
/// the alert panels the app raises over it.
///
/// The builds daemon keeps these displays on each Mac that takes window tests,
/// at this size and scale, and leases one to each test that asks for a
/// display, naming its number in `BUILDS_DISPLAY` (`builds help`, CORES). A
/// run adds and removes no display, since macOS moves other processes'
/// windows between displays on each change.
@MainActor
final class ShotDisplay {
    /// The display's size, in points.
    static let size = CGSize(width: 1_600, height: 1_200)
    /// The display draws at the scale every shot is captured at.
    nonisolated static let scale = 2
    /// The variable that names the leased display's number.
    nonisolated static let variable = "BUILDS_DISPLAY"

    let id: CGDirectDisplayID

    private init(id: CGDirectDisplayID) {
        self.id = id
    }

    /// The display that `environment` names in `BUILDS_DISPLAY`, which
    /// AppKit lists at the display's size and scale.
    static func leased(
        _ environment: [String: String] = ProcessInfo.processInfo.environment
    ) throws -> ShotDisplay {
        try leased(named: environment[variable]) { id in
            screen(for: id)
                .map {
                    Listing(size: $0.frame.size, scale: $0.backingScaleFactor)
                }
        }
    }

    /// How AppKit lists a display.
    struct Listing {
        let size: CGSize
        let scale: CGFloat
    }

    /// The display `named` gives the number of, which `listed` gives the
    /// listing of.
    static func leased(
        named: String?,
        listed: (CGDirectDisplayID) -> Listing?
    ) throws -> ShotDisplay {
        guard let named, !named.isEmpty else {
            throw ShotDisplayError(
                "\(variable) is unset: builds sets it to the number of the "
                    + "display it leases to a test that asks for one"
            )
        }
        guard let id = CGDirectDisplayID(named) else {
            throw ShotDisplayError(
                "\(variable) holds \"\(named)\", which is no display number"
            )
        }
        guard let listing = listed(id) else {
            throw ShotDisplayError(
                "AppKit lists no display \(id), which \(variable) names"
            )
        }
        guard listing.size == size, listing.scale == CGFloat(scale) else {
            throw ShotDisplayError(
                "display \(id), which \(variable) names, is "
                    + "\(Int(listing.size.width)) by \(Int(listing.size.height)) "
                    + "points at \(listing.scale) pixels a point, not "
                    + "\(Int(size.width)) by \(Int(size.height)) at \(scale)"
            )
        }
        return ShotDisplay(id: id)
    }

    func visibleFrame() throws -> CGRect {
        try screen().visibleFrame
    }

    /// The screen AppKit lists for the display, with its free area.
    func screen() throws -> NSScreen {
        guard let screen = Self.screen(for: id) else {
            throw ShotDisplayError("AppKit no longer lists display \(id)")
        }
        return screen
    }

    static func screen(for id: CGDirectDisplayID) -> NSScreen? {
        NSScreen.screens.first { $0.shotDisplayNumber == id }
    }

    static let screenChanges = Wait.Notice(
        NSApplication.didChangeScreenParametersNotification,
        of: nil
    )

    /// Who holds the display, for a failure that names it.
    var holder: String {
        "leased to this process (pid \(getpid())) in \(Self.variable)"
    }
}

struct ShotDisplayError: Error, CustomStringConvertible {
    let reason: String

    init(_ reason: String) {
        self.reason = reason
    }

    var description: String { "The renderer needs a shot display. \(reason)" }
}

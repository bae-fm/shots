import AppKit
import Testing

@testable import ShotHarness

/// The window server's description of a window numbered `id` of the app
/// `owner` in process `pid`, on the screen in `frame`.
private func described(
    _ id: CGWindowID,
    _ owner: String,
    pid: pid_t,
    frame: CGRect
) -> [String: Any] {
    [
        kCGWindowNumber as String: Int(id),
        kCGWindowOwnerName as String: owner,
        kCGWindowOwnerPID as String: Int(pid),
        kCGWindowBounds as String: frame.dictionaryRepresentation,
        kCGWindowLayer as String: 0,
        kCGWindowIsOnscreen as String: true,
    ]
}

private let frame = CGRect(x: 1, y: 2, width: 3, height: 4)

/// The words of the failure for each check, before the window state.
private let notDrawnWords: [(WindowNotDrawn.Check, String)] = [
    (
        .notVisible(frame),
        """
        macOS did not mark scene a scene's window with AppKit frame \
        (1.0, 2.0, 3.0, 4.0) as visible before the capture's time ran out
        """
    ),
    (
        .visibleLate,
        """
        the wait for the window server to show scene a scene's windows ran \
        out, and each of them read as visible after it
        """
    ),
    (
        .offScreen(frame),
        """
        the window server shows scene a scene's window with frame \
        (1.0, 2.0, 3.0, 4.0), off the screen or empty
        """
    ),
]

/// What a failure for a window the window server did not show says.
struct ShotWindowStateTests {
    @Test
    @MainActor
    func aMissingWindowListReadsAsUnread() {
        let windows = ShotWindowState.windowList(
            [41],
            listed: nil,
            onScreen: nil,
            shotBounds: .zero
        )
        #expect(windows == .unread)
        let state = ShotWindowState(
            windows: windows,
            displays: [],
            shotDisplay: 7,
            holder: "leased to this process"
        )
        #expect(
            state.description
                == "the window server gave no list of windows; "
                + "shot display held as: leased to this process"
        )
    }

    /// A window of another process is listed when the window server shows it
    /// on the shot display in front of the scene's, and not when it is behind
    /// or on another display.
    @Test
    @MainActor
    func listsTheOtherProcessesWindowsInFrontOfTheScenes() {
        let shot = CGRect(x: 1000, y: 0, width: 800, height: 600)
        let inside = CGRect(x: 1100, y: 100, width: 300, height: 200)
        let elsewhere = CGRect(x: 0, y: 0, width: 300, height: 200)
        let other = getpid() + 1
        let front = [
            described(7, "Safari", pid: other, frame: inside),
            described(8, "Finder", pid: other, frame: elsewhere),
            described(41, "shots", pid: getpid(), frame: inside),
            described(9, "Mail", pid: other, frame: inside),
        ]
        let state = ShotWindowState(
            windows: ShotWindowState.windowList(
                [41],
                listed: front,
                onScreen: front,
                shotBounds: shot
            ),
            displays: [],
            shotDisplay: 7,
            holder: "leased to this process"
        )
        #expect(
            state.description
                == "window 41: window server frame \(inside), layer 0, on the "
                + "screen; window 7 of Safari (pid \(other)) in front of the "
                + "scene's: window server frame \(inside), layer 0; shot "
                + "display held as: leased to this process"
        )
    }

    /// Each check that finds a window not shown says which it is.
    @Test(arguments: notDrawnWords)
    func aWindowNotDrawnSaysWhichCheckFailed(
        check: WindowNotDrawn.Check,
        words: String
    ) {
        let state = ShotWindowState(
            windows: .unread,
            displays: [],
            shotDisplay: 7,
            holder: "leased to this process"
        )
        #expect(
            ShotError.windowNotDrawn("a scene", check, state).description
                == "\(words). \(state.description)"
        )
    }
}

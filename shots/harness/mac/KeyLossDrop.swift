import AppKit

private let logger = ShotLog("KeyLossDrop")

/// Keeps the window server from taking the key and main look that the
/// harness gives a window it does not make key (`KeyAppearance`), from its
/// creation until `stop`.
///
/// While the app is not active, the window server sends a window that
/// AppKit has drawn as key an AppKit-defined event of a subtype that AppKit
/// leaves out of its public headers, 22, and AppKit then takes the key look
/// from the window as it handles the event. The event can arrive at any
/// moment after the window shows, a capture included, so the capture would
/// draw the window inactive. No window of an app that is not active holds
/// the key focus, so such an event takes back only the look the harness
/// gave. While the app is active, as during a scene's turn in the Mac's
/// foreground, every such event passes.
@MainActor
final class KeyLossDrop {
    /// The subtype of the AppKit-defined event that takes the key look.
    private nonisolated static let keyLoss: Int16 = 22

    private let drop: EventDrop

    /// Start dropping each event that would take a harness-given look.
    init() throws {
        drop = try EventDrop(
            matching: .appKitDefined,
            to:
                "keep the window server's key changes from the harness's windows",
            drops: { event in
                guard event.subtype.rawValue == Self.keyLoss else {
                    return false
                }
                let windowNumber = event.windowNumber
                return MainActor.assumeIsolated {
                    Self.takesGivenLook(windowNumber)
                }
            }
        )
    }

    /// Let the window server's key changes through again.
    func stop() {
        drop.stop()
    }

    /// Whether an event of subtype `keyLoss` for window `windowNumber`
    /// would take the key or main look that the harness gave a window of an
    /// app that is not active.
    private static func takesGivenLook(_ windowNumber: Int) -> Bool {
        let app = NSApplication.shared
        guard !app.isActive,
            let window = app.window(withWindowNumber: windowNumber),
            KeyAppearance.shows(.key, window)
                || KeyAppearance.shows(.main, window)
        else { return false }
        logger.info(
            "dropped the window server's key change for \(window.className)"
        )
        return true
    }
}

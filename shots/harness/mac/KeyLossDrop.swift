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
    /// AppKit gave no monitor for the window server's events.
    struct NotInstalled: Error, CustomStringConvertible {
        var description: String {
            "AppKit installed no monitor to keep the window server's key changes from the harness's windows"
        }
    }

    /// The subtype of the AppKit-defined event that takes the key look.
    private nonisolated static let keyLoss: Int16 = 22

    private let monitor: Any

    /// Start dropping each event that would take a harness-given look.
    init() throws {
        guard
            let monitor = NSEvent.addLocalMonitorForEvents(
                matching: .appKitDefined,
                handler: { event in
                    guard event.subtype.rawValue == Self.keyLoss else {
                        return event
                    }
                    let windowNumber = event.windowNumber
                    let drops = MainActor.assumeIsolated {
                        Self.takesGivenLook(windowNumber)
                    }
                    return drops ? nil : event
                }
            )
        else { throw NotInstalled() }
        self.monitor = monitor
    }

    /// Let the window server's key changes through again.
    func stop() {
        NSEvent.removeMonitor(monitor)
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

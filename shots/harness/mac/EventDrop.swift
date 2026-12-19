import AppKit

/// A monitor that drops some of the app's events, from its creation until
/// `stop`.
@MainActor
final class EventDrop {
    /// AppKit gave no monitor; `purpose` is what the monitor was to do.
    struct NotInstalled: Error, CustomStringConvertible {
        let purpose: String

        var description: String {
            "AppKit installed no monitor to \(purpose)"
        }
    }

    private let monitor: Any

    /// Start dropping each event of `kinds` that `drops` picks.
    init(
        matching kinds: NSEvent.EventTypeMask,
        to purpose: String,
        drops: @escaping (NSEvent) -> Bool
    ) throws {
        guard
            let monitor = NSEvent.addLocalMonitorForEvents(
                matching: kinds,
                handler: { drops($0) ? nil : $0 }
            )
        else { throw NotInstalled(purpose: purpose) }
        self.monitor = monitor
    }

    /// Let the events through again.
    func stop() {
        NSEvent.removeMonitor(monitor)
    }
}

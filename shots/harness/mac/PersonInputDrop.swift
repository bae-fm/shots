import AppKit

/// Keeps what the person does at the Mac out of a process that draws shots or
/// runs tests in windows, from its creation until `stop`. The person's
/// clicks and scrolls would otherwise change a scene or a test's window, and
/// a test's key window takes the person's typing even while the app is not
/// active.
///
/// The HID system stamps every event that comes from a keyboard, mouse or
/// trackpad as its own. Events a test or the harness makes carry no such
/// stamp, whether made as `NSEvent`s or as Quartz events with no source, and
/// pass.
@MainActor
final class PersonInputDrop {
    /// The kinds of event a person's keyboard, mouse or trackpad sends.
    private static let kinds: NSEvent.EventTypeMask = [
        .keyDown, .keyUp, .flagsChanged,
        .leftMouseDown, .leftMouseUp, .leftMouseDragged,
        .rightMouseDown, .rightMouseUp, .rightMouseDragged,
        .otherMouseDown, .otherMouseUp, .otherMouseDragged,
        .mouseMoved, .scrollWheel,
        .magnify, .rotate, .swipe, .smartMagnify, .pressure,
    ]

    private let drop: EventDrop

    /// Start dropping each of the person's events.
    init() throws {
        drop = try EventDrop(
            matching: Self.kinds,
            to: "drop the person's input",
            drops: { Self.isFromPerson($0) }
        )
    }

    /// Let the person's events through again.
    func stop() {
        drop.stop()
    }

    /// Whether the HID system sent `event`, from a keyboard, mouse or
    /// trackpad.
    nonisolated static func isFromPerson(_ event: NSEvent) -> Bool {
        event.cgEvent?.getIntegerValueField(.eventSourceStateID)
            == Int64(CGEventSourceStateID.hidSystemState.rawValue)
    }
}

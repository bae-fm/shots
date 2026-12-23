import AppKit

/// SwiftPM runs the window suites in one process. They share one AppKit
/// launch because setting the accessory policy again can return false
/// even when the app already has that policy.
@MainActor
enum TestApp {
    private enum Failure: Error {
        case refusedBackgroundPolicy
    }

    /// Wait for the event loop so AppKit lists the display and answers
    /// accessibility requests for the windows.
    static func launch() async throws {
        try await launching.value
    }

    private static let launching = Task { @MainActor in
        guard NSApplication.shared.setActivationPolicy(.accessory) else {
            throw Failure.refusedBackgroundPolicy
        }
        MacTurn.requireForKeyFocus()
        await withCheckedContinuation { running in
            // A run loop block, since the event loop never returns: started
            // from the main queue it would hold the queue, and no main-actor
            // work would run again.
            CFRunLoopPerformBlock(
                CFRunLoopGetMain(),
                CFRunLoopMode.commonModes.rawValue
            ) {
                MainActor.assumeIsolated {
                    DispatchQueue.main.async { running.resume() }
                    NSApplication.shared.run()
                }
            }
            CFRunLoopWakeUp(CFRunLoopGetMain())
        }
    }
}

import Foundation

/// The wake-up of one wait, of which each harness's `Wait` has its own kind.
protocol IdleWake: Sendable {
    /// Ends the wait's sleep, or the next one when nothing sleeps.
    func fire()

    /// Returns when fired; throws when `end` comes first.
    func fired(
        before end: ContinuousClock.Instant,
        file: StaticString,
        line: UInt
    ) async throws
}

/// A wait's readings at the idles of the main run loop, which the mac and ios
/// harnesses share.
///
/// Each reading runs in a run loop observer, once the loop has run SwiftUI's
/// and Core Animation's updates and is about to sleep. A reading that does
/// not end the wait resumes no task, so it wakes nothing: the loop sleeps
/// until something wakes it, and the next reading is at the idle after that.
@MainActor
enum IdleReadings {
    /// What one reading found.
    enum Reading {
        /// What ends the wait.
        case done
        /// Not that yet, and the loop turns once, so that it idles again: the
        /// reading changed something, such as by laying a tree out, which can
        /// leave updates that wake nothing and that the next turn runs.
        case turn
        /// Not that yet: the loop rests until something wakes it.
        case rest
    }

    /// Returns once `read` returns `done` at an idle of the main run loop.
    /// Throws what `read` throws, what `wake` throws when `end` comes first,
    /// or `CancellationError`. `wake` is new, and serves these readings alone.
    static func until(
        wake: some IdleWake,
        before end: ContinuousClock.Instant,
        file: StaticString,
        line: UInt,
        _ read: @MainActor () throws -> Reading
    ) async throws {
        try await withoutActuallyEscaping(read) { read in
            let readings = Readings(read: read)
            // Ordered last, so every other observer of the same pass has run.
            let observer = CFRunLoopObserverCreateWithHandler(
                nil,
                CFRunLoopActivity.beforeWaiting.rawValue,
                true,
                CFIndex.max
            ) { observer, _ in
                let ended = MainActor.assumeIsolated { readings.readAtIdle() }
                guard ended else { return }
                CFRunLoopObserverInvalidate(observer)
                wake.fire()
            }
            CFRunLoopAddObserver(CFRunLoopGetMain(), observer, .commonModes)
            defer { CFRunLoopObserverInvalidate(observer) }
            try await wake.fired(before: end, file: file, line: line)
            try Task.checkCancellation()
            if let failure = readings.failure { throw failure }
        }
    }

    /// Reads once, has the loop turn when the reading asks for that, and
    /// returns whether the reading ends the wait.
    static func take(_ read: @MainActor () throws -> Reading) throws -> Bool {
        // The pool around the loop's turn drains only once the loop handles a
        // source, which a loop at rest does not: what the reading
        // autoreleases, such as the object it reads, goes with the reading.
        switch try autoreleasepool(invoking: { try read() }) {
        case .done: return true
        case .turn: turnLoop()
        case .rest: break
        }
        return false
    }

    /// Has the main run loop turn once, from any thread: it runs the work the
    /// main queue holds by then, and idles again.
    nonisolated static func turnLoop() {
        DispatchQueue.main.async {}
    }

    /// What the observer of one wait keeps between its readings.
    @MainActor
    private final class Readings {
        private let read: @MainActor () throws -> Reading
        /// What the reading that ended the wait threw.
        private(set) var failure: (any Error)?

        init(read: @escaping @MainActor () throws -> Reading) {
            self.read = read
        }

        /// Reads, and returns whether that ends the wait.
        func readAtIdle() -> Bool {
            do { return try IdleReadings.take(read) }
            catch {
                failure = error
                return true
            }
        }
    }
}

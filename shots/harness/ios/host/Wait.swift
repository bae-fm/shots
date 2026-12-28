import Foundation
import UIKit

/// Waiting in the shots host app for something that happens later: a value
/// landing in a store, a hosted view finishing its layout.
///
/// A wait ends on the event it waits for, never on a clock. A condition is
/// read under observation tracking, so the wait resumes when anything
/// observable the condition read changes: a store's value, or what a fake
/// records. A hosted view tree is read when the main run loop goes idle,
/// about to sleep, after something woke it ([`IdleReadings`]). The only timer
/// is the hang guard ([`HangGuard`]), which fails the wait loudly when the
/// event never comes.
enum Wait {
    /// What a wait was given did not happen in time.
    struct TimedOut: LocalizedError, CustomStringConvertible {
        let file: StaticString
        let line: UInt

        var description: String {
            "the wait at \(file):\(line) was still waiting after \(HangGuard.duration)"
        }

        var errorDescription: String? { description }
    }

    /// Return once `condition` holds. It is read under observation tracking,
    /// so it holds only what is observable. Observation starts tracking what
    /// a condition read only once the whole condition has run, so what
    /// changes off the main thread tells of each change on the main thread.
    @MainActor
    static func until(
        file: StaticString = #filePath,
        line: UInt = #line,
        _ condition: @MainActor () throws -> Bool
    ) async throws {
        let wake = Wake()
        let end = ContinuousClock.now.advanced(by: HangGuard.duration)
        while true {
            var holds = false
            var failure: (any Error)?
            withObservationTracking {
                do { holds = try condition() }
                catch { failure = error }
            } onChange: {
                wake.fire()
            }
            if let failure { throw failure }
            if holds { return }
            try await wake.fired(
                before: end,
                file: file,
                line: line
            )
        }
    }
}

// Waits read at the idles of the main run loop.
extension Wait {
    /// Return once `condition` holds of a hosted view tree, laid out before
    /// each reading, or fail at `deadline` when one is given and sooner than
    /// the hang guard. It is read at once and then when the main run loop
    /// next goes idle after something woke it: an event, main-actor work or a
    /// display link's frame. After a reading that found layout to do, the loop
    /// turns once and reads again. While nothing wakes the loop, the condition
    /// is not read and the wait uses no CPU. SwiftUI publishes a tree's
    /// changes over several main-actor turns, each ending when the run loop
    /// has nothing left to run, so the tree is read at those idles. Whatever
    /// a store or a recorder holds is waited for with [`until`].
    @MainActor
    static func untilLaidOut(
        _ host: UIView,
        by deadline: ContinuousClock.Instant? = nil,
        file: StaticString = #filePath,
        line: UInt = #line,
        _ condition: @MainActor () throws -> Bool
    ) async throws {
        let own = ContinuousClock.now.advanced(by: HangGuard.duration)
        let end = deadline.map { min($0, own) } ?? own
        func read() throws -> IdleReadings.Reading {
            let pending = needsLayout(host)
            host.layoutIfNeeded()
            if try condition() { return .done }
            return pending || needsLayout(host) ? .turn : .rest
        }
        // The task reads too, so that the condition holds as the wait
        // returns: main-actor work queued ahead of the task can change it
        // after the idle at which it held.
        while try autoreleasepool(invoking: { try read() }) != .done {
            try await IdleReadings.until(
                wake: Wake(),
                before: end,
                file: file,
                line: line,
                read
            )
        }
    }

    @MainActor
    private static func needsLayout(_ view: UIView) -> Bool {
        view.layer.needsLayout() || view.subviews.contains(where: needsLayout)
    }

    /// Return at the main run loop's next idle: once it has run SwiftUI's
    /// and Core Animation's updates and is about to sleep. Resuming the
    /// caller wakes the loop, so a loop over this keeps it from resting: a
    /// wait for a condition is [`untilLaidOut`].
    ///
    /// An idle is not the end of all main-actor work: one can come while
    /// main-actor work is still queued, and the run loop wakes again at once
    /// to run it: a view can ask for its list some idles after its window
    /// opens, its tree unchanged across them. Work running
    /// off the main thread is not waited for either: what it brings back
    /// wakes the run loop, and its own event is what a wait for it reads.
    @MainActor
    static func nextIdle(
        before end: ContinuousClock.Instant,
        file: StaticString,
        line: UInt
    ) async throws {
        try await IdleReadings.until(
            wake: Wake(),
            before: end,
            file: file,
            line: line
        ) { .done }
    }

    /// Return once `value` reads the same at two idles of the main run loop
    /// in a row: a hosted tree whose frames stopped moving. After each
    /// reading that differs from the last, the wait has the loop turn once,
    /// and reads again at the idle that follows.
    ///
    /// SwiftUI lays a hosted tree out over several main-actor turns, each
    /// ending at an idle of the run loop: a geometry reader publishes a
    /// width, the views under it measure again, work a view started on the
    /// main actor lands. A tree read the same across an idle has none of
    /// that left, unless what is left is a chain of main-actor steps that
    /// moves no frame, since an idle can come with main-actor work still
    /// queued. Such a chain, and work off the main thread such as a page a
    /// query answers, is waited for by its own event first. So is an
    /// animation: the run loop idles between its frames with the tree where
    /// the last frame left it, so a tree mid-animation reads the same at two
    /// idles in a row. A wait for it reads the value it carries landing on
    /// its end.
    @MainActor
    static func untilSteady<Value: Equatable>(
        file: StaticString = #filePath,
        line: UInt = #line,
        _ value: @MainActor () throws -> Value
    ) async throws {
        let end = ContinuousClock.now.advanced(by: HangGuard.duration)
        var last = try value()
        func read() throws -> IdleReadings.Reading {
            let now = try value()
            defer { last = now }
            return now == last ? .done : .turn
        }
        // The task reads again before the wait returns, as for a condition.
        repeat {
            try await IdleReadings.until(
                wake: Wake(),
                before: end,
                file: file,
                line: line,
                read
            )
        } while try read() != .done
    }
}

/// A wake-up that one waiter at a time waits for: a wait's, fired by the
/// observation of what its condition read or by a reading at an idle of the
/// main run loop, or the host's wait for the UI test's `ShotLaunch.next`. A fire
/// while nothing waits is kept for the next wait, which takes it.
final class Wake: IdleWake, @unchecked Sendable {
    private let lock = NSLock()
    private var isFired = false
    private var waiter: CheckedContinuation<Void, Never>?

    func fire() {
        let resume: CheckedContinuation<Void, Never>? = lock.withLock {
            guard let waiting = waiter else {
                isFired = true
                return nil
            }
            waiter = nil
            return waiting
        }
        resume?.resume()
    }

    /// Return when fired, however long that takes.
    func wait() async {
        await withCheckedContinuation { continuation in
            let resumeNow = lock.withLock {
                if isFired {
                    isFired = false
                    return true
                }
                waiter = continuation
                return false
            }
            if resumeNow { continuation.resume() }
        }
    }

    /// Return when fired; throw when `end` comes first, or when the task
    /// that waits is cancelled, so that a wait of a scene the UI test is
    /// done with ends.
    func fired(
        before end: ContinuousClock.Instant,
        file: StaticString,
        line: UInt
    ) async throws {
        try await withThrowingTaskGroup(of: Void.self) { group in
            group.addTask {
                await withTaskCancellationHandler {
                    await self.wait()
                } onCancel: {
                    self.fire()
                }
            }
            group.addTask {
                try await Task.sleep(until: end, clock: ContinuousClock())
                throw Wait.TimedOut(file: file, line: line)
            }
            defer { group.cancelAll() }
            try await group.next()
        }
        try Task.checkCancellation()
    }
}

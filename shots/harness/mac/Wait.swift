import AppKit
import Foundation

/// Waiting in a test for something that happens later: a value landing in a
/// store, a recorder receiving a call, a hosted view finishing its layout.
///
/// A wait ends on the event it waits for, never on a clock. A condition is
/// read under observation tracking, so the wait resumes when anything
/// observable the condition read changes: a store's value, or what a test's
/// recorder or fake records. What AppKit changes without observation is
/// named as notices. A hosted view tree is read when the main run loop goes
/// idle, about to sleep, after something woke it ([`IdleReadings`]). The only
/// timer is the hang guard ([`HangGuard`]), which fails the wait loudly when
/// the event never comes.
enum Wait {
    /// A fact that must stay true during a wait. Its notices wake the
    /// wait even when losing the fact stops the event it was waiting for.
    struct Requirement {
        let notices: [Notice]
        let check: @MainActor () throws -> Void
    }

    /// What a wait was given did not happen in time.
    struct TimedOut: LocalizedError, CustomStringConvertible {
        let file: StaticString
        let line: UInt

        var description: String {
            "the wait at \(file):\(line) was still waiting after \(HangGuard.duration)"
        }

        var errorDescription: String? { description }
    }

    /// Return once `condition` holds, or fail at `deadline` when one is given
    /// and sooner than the hang guard. It is read under observation tracking,
    /// so it holds only what is observable or what `notices` tell of.
    /// Observation starts tracking what a condition read only once the whole
    /// condition has run, so what changes off the main thread tells of each
    /// change on the main thread.
    ///
    /// What AppKit changes without observation, such as a clip view's bounds,
    /// is named in `notices`: each posting of one reads the condition again.
    @MainActor
    static func until(
        notices: [Notice] = [],
        requiring requirement: Requirement? = nil,
        by deadline: ContinuousClock.Instant? = nil,
        file: StaticString = #filePath,
        line: UInt = #line,
        _ condition: @MainActor () throws -> Bool
    ) async throws {
        let wake = Wake()
        let changes = notices + (requirement?.notices ?? [])
        let listeners = changes.map { $0.listen { wake.fire() } }
        defer { for listener in listeners { listener.stop() } }
        let end = HangGuard.end(by: deadline)
        while true {
            try requirement?.check()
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

    /// Stop waiting at the deadline even if a system call does not return
    /// on cancellation. The work gets values it can use apart from the UI.
    static func result<Value: Sendable>(
        by end: ContinuousClock.Instant,
        file: StaticString = #filePath,
        line: UInt = #line,
        of operation: @escaping @Sendable () async throws -> Value
    ) async throws -> Value {
        try Task.checkCancellation()
        let wake = Wake()
        let work = Task {
            defer { wake.fire() }
            return try await operation()
        }
        defer { work.cancel() }
        try await wake.fired(before: end, file: file, line: line)
        try Task.checkCancellation()
        return try await work.value
    }

    /// Something that changes without observation, which a wait reads its
    /// condition again on: a notification, or a key-value-observed property.
    struct Notice {
        let listen: (@escaping @Sendable () -> Void) -> Listener

        /// A notice that `listen` starts: it calls its argument at each
        /// change, and the listener it returns stops it. An app's tests build
        /// other kinds of notice with it, such as a key-value observation.
        init(listen: @escaping (@escaping @Sendable () -> Void) -> Listener) {
            self.listen = listen
        }

        init(_ name: Notification.Name, of object: AnyObject?) {
            self.init { fire in
                let observer = NotificationCenter.default.addObserver(
                    forName: name,
                    object: object,
                    queue: nil
                ) { _ in fire() }
                return Listener {
                    NotificationCenter.default.removeObserver(observer)
                }
            }
        }
    }

    final class Listener: @unchecked Sendable {
        private let stopping: () -> Void

        init(stopping: @escaping () -> Void) {
            self.stopping = stopping
        }

        func stop() { stopping() }
    }

    /// One wait's wake-up, fired by the observation of what its condition
    /// read and by its notices. A fire while nothing waits is kept for the
    /// next wait for it, which takes it.
    private final class Wake: IdleWake, @unchecked Sendable {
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

        private func wait() async {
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

        /// Return when fired; throw when `end` comes first.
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
                    throw TimedOut(file: file, line: line)
                }
                defer { group.cancelAll() }
                try await group.next()
            }
        }
    }
}

// Waits read at the idles of the main run loop.
extension Wait {
    /// Return once `condition` holds of a hosted view tree, laid out before
    /// each reading: read as [`untilIdle`] reads, and after a reading that
    /// found layout to do, the loop turns once and reads again. SwiftUI
    /// publishes a tree's changes over several main-actor turns, each ending
    /// when the run loop has nothing left to run, so the tree is read at
    /// those idles. Whatever a store or a recorder holds is waited for with
    /// [`until`].
    @MainActor
    static func untilLaidOut(
        _ host: NSView,
        notices: [Notice] = [],
        by deadline: ContinuousClock.Instant? = nil,
        file: StaticString = #filePath,
        line: UInt = #line,
        _ condition: @MainActor () throws -> Bool
    ) async throws {
        try await untilDone(
            notices: notices,
            by: deadline,
            file: file,
            line: line
        ) {
            let pending = needsLayout(host)
            host.layoutSubtreeIfNeeded()
            if try condition() { return .done }
            return pending || needsLayout(host) ? .turn : .rest
        }
    }

    /// Return once `condition` holds, read at once and then when the main run
    /// loop next goes idle after something woke it: an event, main-actor
    /// work, a display link's frame or one of `notices`. While nothing wakes
    /// the loop, the condition is not read and the wait uses no CPU. What
    /// changes off the main thread with nothing that wakes the loop, or is
    /// changed by another process that tells of nothing, is named in
    /// `notices` or waited for with [`until`].
    ///
    /// The wait also has the loop turn after each of its first `turns`
    /// readings that do not hold, for what only a turn of the loop brings
    /// about with nothing else to wake it: an object the loop autoreleased
    /// outside a turn's own pool goes once the loop handles a source.
    @MainActor
    static func untilIdle(
        notices: [Notice] = [],
        turns: Int = 0,
        by deadline: ContinuousClock.Instant? = nil,
        file: StaticString = #filePath,
        line: UInt = #line,
        _ condition: @MainActor () throws -> Bool
    ) async throws {
        var left = turns
        try await untilDone(
            notices: notices,
            by: deadline,
            file: file,
            line: line
        ) {
            if try condition() { return .done }
            guard left > 0 else { return .rest }
            left -= 1
            return .turn
        }
    }

    @MainActor
    private static func needsLayout(_ view: NSView) -> Bool {
        view.needsLayout || view.subviews.contains(where: needsLayout)
    }

    /// Return once `read` returns `done`: at once, or at an idle.
    @MainActor
    private static func untilDone(
        notices: [Notice],
        by deadline: ContinuousClock.Instant?,
        file: StaticString,
        line: UInt,
        _ read: @MainActor () throws -> IdleReadings.Reading
    ) async throws {
        let listeners = notices.map { $0.listen { IdleReadings.turnLoop() } }
        defer { for listener in listeners { listener.stop() } }
        let end = HangGuard.end(by: deadline)
        // The task reads too, so that what ends the wait holds as it returns:
        // main-actor work queued ahead of the task can change it after the
        // idle at which it held.
        while try !IdleReadings.take(read) {
            try await IdleReadings.until(
                wake: Wake(),
                before: end,
                file: file,
                line: line,
                read
            )
        }
    }

    /// Return at the main run loop's next idle: once it has run SwiftUI's
    /// and Core Animation's updates and is about to sleep. Resuming the
    /// caller wakes the loop, so a loop over this keeps it from resting: a
    /// wait for a condition is [`untilIdle`].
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
        by deadline: ContinuousClock.Instant? = nil,
        file: StaticString = #filePath,
        line: UInt = #line,
        _ value: @MainActor () throws -> Value
    ) async throws {
        let end = HangGuard.end(by: deadline)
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
        } while try !IdleReadings.take(read)
    }
}

// Waits for the display a window is on.
extension Wait {
    /// Return once `condition` holds, read at once and again at each frame
    /// `screen` shows, or fail at `deadline`: for what another process
    /// changes and tells nothing of, such as the window server's list of the
    /// windows on a screen.
    @MainActor
    static func until(
        atFramesOf screen: NSScreen,
        by deadline: ContinuousClock.Instant,
        file: StaticString = #filePath,
        line: UInt = #line,
        _ condition: @MainActor () -> Bool
    ) async throws {
        let frames = FrameTally()
        let link = screen.displayLink(
            target: frames,
            selector: #selector(FrameTally.frame)
        )
        link.add(to: .main, forMode: .common)
        defer { link.invalidate() }
        try await until(by: deadline, file: file, line: line) {
            // Read for the observation, so that each frame reads the
            // condition again.
            _ = frames.shown
            return condition()
        }
    }

    /// Return once the display `view` is on has shown `count` frames: what
    /// the app committed before the call is then on the screen, where the
    /// window server's capture reads it. The window server draws a commit
    /// at the display's next frame, not at the commit.
    @MainActor
    static func frames(
        _ count: Int,
        of view: NSView,
        requiring requirement: Requirement? = nil,
        by deadline: ContinuousClock.Instant? = nil,
        file: StaticString = #filePath,
        line: UInt = #line
    ) async throws {
        let counter = FrameCounter(count)
        let link = view.displayLink(
            target: counter,
            selector: #selector(FrameCounter.frame)
        )
        link.add(to: .main, forMode: .common)
        defer { link.invalidate() }
        try await until(
            requiring: requirement,
            by: deadline,
            file: file,
            line: line
        ) { counter.done }
    }

    /// The frames a display link has shown.
    @Observable
    @MainActor
    fileprivate final class FrameTally: NSObject {
        private(set) var shown = 0

        @objc
        func frame(_ link: CADisplayLink) {
            shown += 1
        }
    }

    /// Signal completion on the last frame without waking the wait on
    /// intermediate frames.
    @Observable
    @MainActor
    fileprivate final class FrameCounter: NSObject {
        @ObservationIgnored
        private var left: Int
        private(set) var done = false

        init(_ count: Int) {
            left = count
        }

        @objc
        func frame(_ link: CADisplayLink) {
            left -= 1
            if left == 0 { done = true }
        }
    }
}

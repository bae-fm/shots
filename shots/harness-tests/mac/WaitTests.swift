import AppKit
import SwiftUI
import Testing
import os

@testable import ShotHarness

/// What wakes a wait to read its condition again.
struct WaitTests {
    nonisolated private static let changed = Notification.Name(
        "WaitTests.changed"
    )

    /// A notice posted while the condition is read is kept for the wait that
    /// follows the reading, and each later one wakes the wait again.
    @Test
    @MainActor
    func eachNoticeReadsTheConditionAgain() async throws {
        let center = NotificationCenter.default
        let subject = NSObject()
        var readings = 0
        try await Wait.until(
            notices: [Wait.Notice(Self.changed, of: subject)]
        ) {
            readings += 1
            if readings < 3 {
                center.post(name: Self.changed, object: subject)
            }
            return readings == 3
        }
        #expect(readings == 3)
    }

    /// A change of what the condition read wakes the wait.
    @Test
    @MainActor
    func aChangeOfWhatTheConditionReadReadsItAgain() async throws {
        let record = Record()
        var readings = 0
        let wait = Task { @MainActor in
            try await Wait.until {
                readings += 1
                return record.isDone
            }
        }
        // The wait's first reading is queued ahead of this change.
        await Task { @MainActor in record.isDone = true }.value
        try await wait.value
        #expect(readings == 2)
    }

    /// A wait at the run loop's idles whose condition stays false reads it
    /// again only when something else wakes the loop, and its limit ends it
    /// while the loop sleeps.
    @Test
    @MainActor
    func aWaitAtIdlesRestsWhileItsConditionStaysFalse() async throws {
        var readings = 0
        await #expect(throws: Wait.TimedOut.self) {
            try await Wait.untilLaidOut(
                NSView(),
                by: .now.advanced(by: .milliseconds(200))
            ) {
                readings += 1
                return false
            }
        }
        // The other tests of the run wake the loop too, each time for two
        // readings at most. A wait that wakes the loop itself reads thousands
        // of times in this long.
        #expect(readings < 1000)
    }

    /// The second reading is the one after which the loop sleeps, so the wait
    /// sees a change that follows it only as the change wakes the loop.
    @Test
    @MainActor
    func aChangeOnTheMainActorIsReadAtTheNextIdle() async throws {
        var readings = 0
        var isDone = false
        try await Wait.untilLaidOut(NSView()) {
            readings += 1
            if readings == 2 {
                DispatchQueue.main.async { isDone = true }
            }
            return isDone
        }
    }

    /// A change off the main thread that wakes nothing is read once its
    /// notice tells of it.
    @Test
    @MainActor
    func aNoticeReadsTheConditionAtIdlesAgain() async throws {
        let subject = NSObject()
        let isDone = OSAllocatedUnfairLock(initialState: false)
        var readings = 0
        try await Wait.untilIdle(
            notices: [Wait.Notice(Self.changed, of: subject)]
        ) {
            readings += 1
            if readings == 2 {
                nonisolated(unsafe) let sender = subject
                DispatchQueue.global()
                    .async {
                        isDone.withLock { $0 = true }
                        NotificationCenter.default.post(
                            name: Self.changed,
                            object: sender
                        )
                    }
            }
            return isDone.withLock { $0 }
        }
    }

    /// A caller's turns bring about readings, with nothing else to wake the
    /// loop for them.
    @Test
    @MainActor
    func aWaitTurnsTheLoopAsItsCallerAsks() async throws {
        var readings = 0
        try await Wait.untilIdle(turns: 3) {
            readings += 1
            return readings >= 4
        }
        // The wait's own first, one after each turn, and the wait's own
        // before it returns.
        #expect(readings == 5)
    }

    /// Once a caller's turns are used, the loop rests.
    @Test
    @MainActor
    func aWaitRestsOnceItsCallersTurnsAreUsed() async throws {
        var readings = 0
        await #expect(throws: Wait.TimedOut.self) {
            try await Wait.untilIdle(
                turns: 3,
                by: .now.advanced(by: .milliseconds(200))
            ) {
                readings += 1
                return false
            }
        }
        #expect(readings < 1000)
    }

    /// An update that a layout leaves for a later turn of the loop, and that
    /// wakes nothing, runs in the turn the wait asks for after the layout.
    @Test
    @MainActor
    func aWaitTurnsTheLoopAfterEachLayoutItMakes() async throws {
        let view = StepsAfterLayout()
        try await Wait.untilLaidOut(view) { view.steps == 3 }
    }

    /// A shown window lays its tree out before the wait reads it, and each of
    /// those layouts that asks for the next wakes the loop itself.
    @Test
    @MainActor
    func aChainOfLayoutsThatAWindowMakesIsReadToItsEnd() async throws {
        let record = Record()
        let window = NSWindow(
            contentRect: NSRect(x: 0, y: 0, width: 400, height: 300),
            styleMask: [.titled],
            backing: .buffered,
            defer: false
        )
        window.isReleasedWhenClosed = false
        window.contentView = NSHostingView(
            rootView: LayoutChain(record: record)
        )
        window.orderFrontRegardless()
        defer { window.close() }
        var readings = 0
        try await Wait.untilIdle {
            readings += 1
            if readings == 2 {
                DispatchQueue.main.async { record.step = 1 }
            }
            return record.step == 8
        }
    }

    /// What a reading at an idle throws ends the wait.
    @Test
    @MainActor
    func anErrorOfAReadingAtAnIdleEndsTheWait() async {
        struct Refused: Error {}
        var readings = 0
        await #expect(throws: Refused.self) {
            try await Wait.untilIdle {
                readings += 1
                if readings == 2 { throw Refused() }
                return false
            }
        }
    }

    /// The wait has the loop turn after each value that differs from the
    /// last, so it sees two alike with nothing else to wake the loop.
    @Test
    @MainActor
    func aSteadyValueIsReadAtTwoIdles() async throws {
        var readings = 0
        try await Wait.untilSteady {
            readings += 1
            return min(readings, 3)
        }
        // Three that differ or first match, the one at the idle that matches,
        // and the wait's own before it returns.
        #expect(readings == 5)
    }
}

/// A view that takes a step in a later turn of the main run loop after each of
/// its first layouts, each step asking for the next layout, and that wakes the
/// loop for none of them.
private final class StepsAfterLayout: NSView {
    private(set) var steps = 0

    override func layout() {
        super.layout()
        CFRunLoopPerformBlock(
            CFRunLoopGetMain(),
            CFRunLoopMode.commonModes.rawValue
        ) {
            MainActor.assumeIsolated {
                self.steps += 1
                if self.steps < 3 { self.needsLayout = true }
            }
        }
    }
}

/// A view whose width grows by a step each time SwiftUI reports the last one,
/// up to eight steps.
private struct LayoutChain: View {
    let record: Record

    var body: some View {
        Color.red.frame(width: CGFloat(100 + record.step * 10), height: 20)
            .onGeometryChange(for: CGFloat.self) {
                $0.size.width
            } action: { _ in
                if record.step > 0 && record.step < 8 { record.step += 1 }
            }
    }
}

@MainActor
@Observable
private final class Record {
    var isDone = false
    var step = 0
}

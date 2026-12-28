import UIKit
import XCTest

@testable import ShotHarnessHost

/// The waits read at the idles of the main run loop.
@MainActor
final class WaitTests: XCTestCase {
    /// A wait whose condition stays false reads it again only when something
    /// else wakes the loop, and its limit ends it while the loop sleeps.
    func testAWaitRestsWhileItsConditionStaysFalse() async throws {
        var readings = 0
        do {
            try await Wait.untilLaidOut(
                UIView(),
                by: .now.advanced(by: .milliseconds(200))
            ) {
                readings += 1
                return false
            }
            XCTFail("the wait returned with its condition false")
        }
        catch is Wait.TimedOut {}
        // The host app wakes the loop too, each time for two readings at
        // most. A wait that wakes the loop itself reads thousands of times in
        // this long.
        XCTAssertLessThan(readings, 100)
    }

    /// The second reading is the one after which the loop sleeps, so the wait
    /// sees a change that follows it only as the change wakes the loop.
    func testAChangeOnTheMainActorIsReadAtTheNextIdle() async throws {
        var readings = 0
        var isDone = false
        try await Wait.untilLaidOut(UIView()) {
            readings += 1
            if readings == 2 {
                DispatchQueue.main.async { isDone = true }
            }
            return isDone
        }
    }

    /// The wait has the loop turn after each value that differs from the
    /// last, so it sees two alike with nothing else to wake the loop.
    func testASteadyValueIsReadAtTwoIdles() async throws {
        var readings = 0
        try await Wait.untilSteady {
            readings += 1
            return min(readings, 3)
        }
        // Three that differ or first match, the one at the idle that matches,
        // and the wait's own before it returns.
        XCTAssertEqual(readings, 5)
    }
}

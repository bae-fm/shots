import SwiftUI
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

    /// A shown window lays its tree out apart from the wait, which lays out
    /// another view, and each of those layouts that asks for the next wakes
    /// the loop itself.
    func testAChainOfLayoutsThatAWindowMakesIsReadToItsEnd() async throws {
        let record = Record()
        let scene = try XCTUnwrap(
            UIApplication.shared.connectedScenes.first as? UIWindowScene
        )
        let window = UIWindow(windowScene: scene)
        window.rootViewController = UIHostingController(
            rootView: LayoutChain(record: record)
        )
        window.isHidden = false
        defer { window.isHidden = true }
        var readings = 0
        try await Wait.untilLaidOut(UIView()) {
            readings += 1
            if readings == 2 {
                DispatchQueue.main.async { record.step = 1 }
            }
            return record.step == 8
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
    var step = 0
}

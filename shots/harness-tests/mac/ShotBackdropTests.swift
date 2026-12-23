import CoreGraphics
import Testing

@testable import ShotHarness

/// Where a picture shows the backdrop beside a scene's windows.
struct ShotBackdropTests {
    private let display = CGRect(x: 1_600, y: 0, width: 1_600, height: 1_200)

    @Test
    func aStripLiesOnePointOffEachEdge() {
        let window = CGRect(x: 2_000, y: 300, width: 400, height: 200)
        #expect(
            ShotBackdrop.strips(beside: window, on: display) == [
                CGRect(x: 1_998, y: 298, width: 404, height: 1),
                CGRect(x: 1_998, y: 501, width: 404, height: 1),
                CGRect(x: 1_998, y: 298, width: 1, height: 204),
                CGRect(x: 2_401, y: 298, width: 1, height: 204),
            ]
        )
    }

    @Test
    func anEdgeAtTheDisplaysOwnEdgeHasNoStrip() {
        let window = CGRect(x: 1_600, y: 0, width: 400, height: 200)
        #expect(
            ShotBackdrop.strips(beside: window, on: display) == [
                CGRect(x: 1_600, y: 201, width: 402, height: 1),
                CGRect(x: 2_001, y: 0, width: 1, height: 202),
            ]
        )
    }

    @Test
    func windowsOverTheWholeDisplayLeaveNoStrip() {
        #expect(ShotBackdrop.strips(beside: display, on: display).isEmpty)
    }
}

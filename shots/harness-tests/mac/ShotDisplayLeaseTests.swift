import CoreGraphics
import Testing

@testable import ShotHarness

/// Which display a capture takes from `BUILDS_DISPLAY`, with a stand-in for
/// AppKit's list of displays.
@MainActor
struct ShotDisplayLeaseTests {
    private static let shotListing = ShotDisplay.Listing(
        size: ShotDisplay.size,
        scale: CGFloat(ShotDisplay.scale)
    )

    private static let unset =
        "BUILDS_DISPLAY is unset: builds sets it to the number of the "
        + "display it leases to a test that asks for one"

    @Test
    func takesTheDisplayTheVariableNames() throws {
        let display = try ShotDisplay.leased(named: "42") {
            $0 == 42 ? Self.shotListing : nil
        }
        #expect(display.id == 42)
    }

    @Test
    func anUnsetVariableFailsNamingIt() {
        expectFailure(
            named: nil,
            listing: Self.shotListing,
            saying: Self.unset
        )
        expectFailure(
            named: "",
            listing: Self.shotListing,
            saying: Self.unset
        )
    }

    @Test
    func aValueThatIsNoNumberFails() {
        expectFailure(
            named: "builds-1",
            listing: Self.shotListing,
            saying:
                "BUILDS_DISPLAY holds \"builds-1\", which is no display number"
        )
    }

    @Test
    func aDisplayAppKitDoesNotListFails() {
        expectFailure(
            named: "42",
            listing: nil,
            saying: "AppKit lists no display 42, which BUILDS_DISPLAY names"
        )
    }

    @Test
    func aDisplayOfAnotherSizeOrScaleFails() {
        expectFailure(
            named: "42",
            listing: ShotDisplay.Listing(
                size: CGSize(width: 1_600, height: 1_200),
                scale: 1
            ),
            saying: "display 42, which BUILDS_DISPLAY names, is 1600 by 1200 "
                + "points at 1.0 pixels a point, not 1600 by 1200 at 2"
        )
        expectFailure(
            named: "42",
            listing: ShotDisplay.Listing(
                size: CGSize(width: 1_512, height: 982),
                scale: 2
            ),
            saying: "display 42, which BUILDS_DISPLAY names, is 1512 by 982 "
                + "points at 2.0 pixels a point, not 1600 by 1200 at 2"
        )
    }

    private func expectFailure(
        named: String?,
        listing: ShotDisplay.Listing?,
        saying reason: String
    ) {
        do {
            _ = try ShotDisplay.leased(named: named) { _ in listing }
            Issue.record("expected ShotDisplayError for \(named ?? "nil")")
        }
        catch let error as ShotDisplayError {
            #expect(error.reason == reason)
        }
        catch {
            Issue.record("expected ShotDisplayError: \(error)")
        }
    }
}

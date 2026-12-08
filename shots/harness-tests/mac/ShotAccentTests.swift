import Foundation
import Testing

@testable import ShotHarness

/// Which argument domains let a capture run: only one that sets the
/// multicolour accent, as `ShotAccent.launchArgument` writes it.
struct ShotAccentTests {
    /// UserDefaults reads a launch argument `-<key> <value>` as the key and
    /// the value parsed as a property list.
    @Test
    func theLaunchArgumentPasses() throws {
        let parts = ShotAccent.launchArgument.split(separator: " ")
        let value = try PropertyListSerialization.propertyList(
            from: Data(parts[1].utf8),
            format: nil
        )
        try ShotAccent.check([String(parts[0].dropFirst()): value])
    }

    @Test
    func noArgumentFails() {
        #expect(throws: ShotError.self) { try ShotAccent.check([:]) }
    }

    @Test
    func anotherAccentFails() {
        #expect(throws: ShotError.self) {
            try ShotAccent.check(["AppleAccentColor": 5])
        }
    }
}

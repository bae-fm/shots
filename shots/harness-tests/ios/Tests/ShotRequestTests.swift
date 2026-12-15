import XCTest

/// Which scenes a run's selection picks.
final class ShotRequestTests: XCTestCase {
    /// An entry with a trailing dot picks the scene of its own name as well
    /// as the scenes under it, and no scene that only starts the same way.
    func testADottedEntryPicksTheSceneOfItsOwnName() throws {
        let request = try ShotRequest([
            "TEST_UNDECLARED_OUTPUTS_DIR": "/tmp/out",
            "BUILDS_SHOTS_BOARD_SIZES_IOS": "",
            "BUILDS_SHOTS_SELECT_IOS": "ios.settings.playback.",
        ])
        let scenes = [
            "ios.settings.playback", "ios.settings.playback.speed",
            "ios.settings.playbackx", "ios.settings.library",
        ]
        XCTAssertEqual(
            try request.selection.selected(of: scenes, id: \.self),
            ["ios.settings.playback", "ios.settings.playback.speed"]
        )
    }
}

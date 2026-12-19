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

    /// The request of a run in part `index` of `count`, which selects
    /// `select`.
    private func request(
        part index: Int,
        of count: Int,
        selecting select: String = ""
    ) throws -> ShotRequest {
        try ShotRequest([
            "TEST_UNDECLARED_OUTPUTS_DIR": "/tmp/out",
            "BUILDS_SHOTS_BOARD_SIZES_IOS": "",
            "BUILDS_SHOTS_SELECT_IOS": select,
            "TEST_TOTAL_SHARDS": "\(count)",
            "TEST_SHARD_INDEX": "\(index)",
            "TEST_SHARD_STATUS_FILE": "/tmp/out/test.shard",
        ])
    }

    /// The parts of a capture take each selected scene once, every
    /// count-th scene in the selection's order.
    func testThePartsTakeEachSelectedSceneOnce() throws {
        let scenes = [
            "ios.album.main", "ios.album.menu", "ios.component.row.on",
            "ios.component.row.off", "ios.library.grid", "ios.settings.main",
            "ios.settings.playback",
        ]
        let parts = try (0..<3)
            .map {
                try request(
                    part: $0,
                    of: 3,
                    selecting: "ios.album.:ios.component.:ios.settings."
                )
                .selected(of: scenes, id: \.self)
            }
        XCTAssertEqual(
            parts,
            [
                ["ios.album.main", "ios.component.row.off"],
                ["ios.album.menu", "ios.settings.main"],
                ["ios.component.row.on", "ios.settings.playback"],
            ]
        )
    }

    /// A run of one shard takes the whole selection.
    func testARunOfOneShardTakesTheWholeSelection() throws {
        let scenes = ["ios.album.main", "ios.album.menu"]
        XCTAssertEqual(
            try request(part: 0, of: 1).selected(of: scenes, id: \.self),
            scenes
        )
    }

    /// A shard that Bazel numbers past its count names no part, and the
    /// request fails.
    func testAShardPastTheCountFails() {
        XCTAssertThrowsError(try request(part: 3, of: 3))
    }

    /// A launch again for the scenes a part has not shown asks for those
    /// scenes alone, which no part divides again.
    func testALaunchForTheUnshownScenesTakesThemAll() throws {
        let asked = ShotRequest.selecting(
            ["ios.album.main", "ios.settings.main"],
            in: [
                "TEST_UNDECLARED_OUTPUTS_DIR": "/tmp/out",
                "BUILDS_SHOTS_BOARD_SIZES_IOS": "",
                "TEST_TOTAL_SHARDS": "3",
                "TEST_SHARD_INDEX": "1",
                "TEST_SHARD_STATUS_FILE": "/tmp/out/test.shard",
            ]
        )
        let again = try ShotRequest(asked)
        XCTAssertNil(again.part)
        XCTAssertEqual(
            try again.selected(
                of: ["ios.album.main", "ios.album.menu", "ios.settings.main"],
                id: \.self
            ),
            ["ios.album.main", "ios.settings.main"]
        )
    }
}

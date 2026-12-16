import Foundation

/// What `builds shots take` asks a capture for, in the environment of the
/// app's shots test (`builds help`, SHOTS): the `BUILDS_SHOTS_*` variables,
/// and the folder Bazel keeps a test's own outputs in.
struct ShotRequest {
    /// The folder each shot is written to.
    let out: URL
    /// The scenes to take.
    let selection: ShotSelection
    /// Whether the run also takes the scenes that take the keyboard focus.
    let takesFocus: Bool
    /// The component scenes' board sizes (`ShotBoardSizes`).
    let boardSizes: String

    /// The request `environment` holds.
    init(_ environment: [String: String]) throws {
        func value(_ name: String) -> String? {
            environment[name].flatMap { $0.isEmpty ? nil : $0 }
        }
        guard let out = value("TEST_UNDECLARED_OUTPUTS_DIR") else {
            throw ShotError.unset("TEST_UNDECLARED_OUTPUTS_DIR")
        }
        guard let boardSizes = environment["BUILDS_SHOTS_BOARD_SIZES_MAC"]
        else {
            throw ShotError.unset("BUILDS_SHOTS_BOARD_SIZES_MAC")
        }
        self.out = URL(fileURLWithPath: out, isDirectory: true)
        self.boardSizes = boardSizes
        selection = ShotSelection(environment["BUILDS_SHOTS_SELECT_MAC"])
        takesFocus = value("BUILDS_SHOTS_WINDOWS_MAC") == "1"
    }

    /// The scenes of `scenes` the run takes: those the selection picks, or
    /// all of them, without the ones that take the focus unless the run takes
    /// those. An entry of the selection that picks none fails.
    @MainActor
    func selected(of scenes: [ShotScene]) throws -> [ShotScene] {
        try selection.selected(
            of: scenes.filter { takesFocus || !$0.takesFocus }
        ) { $0.id }
    }
}

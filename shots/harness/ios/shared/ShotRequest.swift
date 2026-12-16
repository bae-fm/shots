import Foundation

/// What `builds shots take` asks a capture for, in the environment of the
/// app's shots test (`builds help`, SHOTS): the `BUILDS_SHOTS_*` variables,
/// and the folder Bazel keeps a test's own outputs in. The UI test passes
/// them on to the shots host app.
struct ShotRequest {
    /// The variable that names the folder each shot is written to.
    static let outputsVariable = "TEST_UNDECLARED_OUTPUTS_DIR"

    /// The folder each shot is written to.
    let out: URL

    /// The file in `folder` that holds scene `id`'s picture.
    static func picture(of id: String, in folder: URL) -> URL {
        folder.appendingPathComponent("\(id)@ios.png")
    }
    /// The scenes to take.
    let selection: ShotSelection
    /// The component scenes' board sizes (`ShotBoardSizes`).
    let boardSizes: String
    /// The request `environment` holds.
    init(_ environment: [String: String]) throws {
        func value(_ name: String) -> String? {
            environment[name].flatMap { $0.isEmpty ? nil : $0 }
        }
        guard let out = value(Self.outputsVariable) else {
            throw ShotError.unset(Self.outputsVariable)
        }
        guard let boardSizes = environment["BUILDS_SHOTS_BOARD_SIZES_IOS"]
        else {
            throw ShotError.unset("BUILDS_SHOTS_BOARD_SIZES_IOS")
        }
        self.out = URL(fileURLWithPath: out, isDirectory: true)
        self.boardSizes = boardSizes
        selection = ShotSelection(environment["BUILDS_SHOTS_SELECT_IOS"])
    }

    /// `environment` asking for scenes `ids` alone: a selection of each
    /// whole id.
    static func selecting(
        _ ids: [String],
        in environment: [String: String]
    ) -> [String: String] {
        var asking = environment
        asking["BUILDS_SHOTS_SELECT_IOS"] = ids.map { "=\($0)" }
            .joined(separator: ":")
        return asking
    }
}

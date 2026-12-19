import Foundation

/// The part of a capture that one run of an app's shots test takes, when
/// Bazel runs the test in shards (its `shard_count`, or the sharding strategy
/// of the Bazel command). Bazel names the number of shards in
/// `TEST_TOTAL_SHARDS` and the run's shard, counted from 0, in
/// `TEST_SHARD_INDEX`. The run takes every `count`-th scene of the
/// selection, in the selection's order, from the scene at `index` on, so the
/// parts of one capture take each selected scene once, and each part takes
/// an even share of the screens and of the component rows. The mac and ios
/// harnesses both compile this file.
struct ShotPart: Equatable {
    /// The variable in which Bazel names the number of shards.
    static let countVariable = "TEST_TOTAL_SHARDS"
    /// The variable in which Bazel names the run's shard.
    static let indexVariable = "TEST_SHARD_INDEX"
    /// The variable in which Bazel names the file that a test touches to
    /// say that it runs only its shard's part.
    static let statusVariable = "TEST_SHARD_STATUS_FILE"
    /// The variables that name the part.
    static let variables = [countVariable, indexVariable, statusVariable]

    /// The run's shard, counted from 0.
    let index: Int
    /// The number of shards.
    let count: Int
    /// The file the test touches to say that it takes its part alone.
    let status: URL

    /// The part that `environment` names; nil when Bazel runs the test in
    /// one shard, and the run takes every selected scene.
    static func of(_ environment: [String: String]) throws -> ShotPart? {
        guard let counted = environment[countVariable], !counted.isEmpty
        else { return nil }
        let indexed = environment[indexVariable] ?? ""
        guard let count = Int(counted), count >= 1, let index = Int(indexed),
            (0..<count).contains(index)
        else {
            throw ShotError.unreadablePart(count: counted, index: indexed)
        }
        guard let status = environment[statusVariable], !status.isEmpty else {
            throw ShotError.unset(statusVariable)
        }
        return ShotPart(
            index: index,
            count: count,
            status: URL(fileURLWithPath: status)
        )
    }

    /// The scenes of `scenes` that the part takes, in their order.
    func share<Scene>(of scenes: [Scene]) -> [Scene] {
        scenes.enumerated()
            .filter { $0.offset % count == index }
            .map(\.element)
    }

    /// Tells Bazel that the test takes its part alone, by touching the
    /// status file. Bazel fails a shard whose test does not touch it.
    func claim() throws {
        try Data().write(to: status)
    }
}

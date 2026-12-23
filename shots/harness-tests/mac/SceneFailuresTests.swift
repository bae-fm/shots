import Foundation
import Testing

@testable import ShotHarness

/// What a capture says of the scenes it could not take.
struct SceneFailuresTests {
    @Test
    func aFailedSceneLeavesItsReasonBesideTheShots() throws {
        let out = FileManager.default.temporaryDirectory
            .appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(
            at: out,
            withIntermediateDirectories: true
        )
        defer { try? FileManager.default.removeItem(at: out) }
        var failures = SceneFailures()
        failures.add(
            "the scene did not settle",
            of: "mac.welcome",
            as: "macos",
            in: out
        )
        let file = out.appendingPathComponent("mac.welcome@macos.failed")
        #expect(
            try String(contentsOf: file, encoding: .utf8)
                == "the scene did not settle"
        )
        #expect(failures.failures == ["mac.welcome: the scene did not settle"])
    }

    @Test
    func aReasonThatCannotBeWrittenIsAFailureToo() throws {
        let out = URL(fileURLWithPath: "/dev/null/shots")
        var failures = SceneFailures()
        failures.add("it broke", of: "mac.welcome", as: "macos", in: out)
        #expect(failures.failures.count == 2)
        #expect(failures.failures.first == "mac.welcome: it broke")
    }
}

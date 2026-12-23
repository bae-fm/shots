import Foundation

/// The scenes a capture failed to take, each with why, which the capture
/// throws once it has attempted every scene. The mac and ios harnesses both
/// compile this file.
struct SceneFailures: Error, CustomStringConvertible {
    /// One line for each failure: a scene's id with why it failed, or what
    /// else went wrong.
    private(set) var failures: [String] = []

    var description: String {
        "scene capture failed:\n" + failures.joined(separator: "\n")
    }

    /// Adds scene `id`, which failed because of `why`, and writes `why` into
    /// the file `<id>@<platform>.failed` of `out`, the folder of the shots.
    /// The checker gives it as the reason the scene has no picture.
    mutating func add(
        _ why: String,
        of id: String,
        as platform: String,
        in out: URL
    ) {
        failures.append("\(id): \(why)")
        let file = out.appendingPathComponent("\(id)@\(platform).failed")
        do {
            try Data(why.utf8).write(to: file)
        }
        catch {
            add("writing \(file.path): \(error)")
        }
    }

    /// Adds `failure`, which is of no scene.
    mutating func add(_ failure: String) {
        failures.append(failure)
    }

    /// Throws the failures when there are any.
    func check() throws {
        guard failures.isEmpty else { throw self }
    }
}

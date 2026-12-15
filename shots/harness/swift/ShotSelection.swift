/// The scenes a capture's selection picks: the entries of
/// `BUILDS_SHOTS_SELECT_<PLATFORM>`, each a board-name prefix or `=` and a whole board
/// name. The mac and ios harnesses both compile this file.
struct ShotSelection {
    /// nil for every scene.
    private let entries: [String]?

    /// The selection that `value`, the variable's value, names; every scene
    /// for no value or an empty one.
    init(_ value: String?) {
        entries = value.flatMap {
            $0.isEmpty ? nil : $0.split(separator: ":").map(String.init)
        }
    }

    /// The scenes of `scenes`, each named by `id`, that the selection picks,
    /// in their order. An entry that picks none fails.
    func selected<Scene>(
        of scenes: [Scene],
        id: (Scene) -> String
    ) throws -> [Scene] {
        guard let entries else { return scenes }
        for entry in entries
        where !scenes.contains(where: { Self.picks(entry, id($0)) }) {
            throw ShotError.unknownSelection(entry)
        }
        return scenes.filter { scene in
            entries.contains { Self.picks($0, id(scene)) }
        }
    }

    /// Whether `entry` of a selection picks the scene named `id`: `=<name>`
    /// picks that name alone, and any other entry each name it starts, and
    /// the name it is with a trailing dot (`mac.welcome.` picks `mac.welcome`).
    private static func picks(_ entry: String, _ id: String) -> Bool {
        if entry.hasPrefix("=") { return id == entry.dropFirst() }
        return id.hasPrefix(entry)
            || (entry.hasSuffix(".") && id == entry.dropLast())
    }
}

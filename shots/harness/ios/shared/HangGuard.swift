/// How long a wait goes on for something it knows is coming before it calls
/// the hang a failure: one limit for every `Wait` in the shots host app, and a
/// longer one for a test's wait for the host's mark.
///
/// Every wait it bounds ends on its own event, as soon as the event comes,
/// so it paces nothing and sits far above what any step takes on a loaded
/// machine.
enum HangGuard {
    static let duration: Duration = .seconds(45)

    /// `duration` in seconds, as XCTest's waits take it.
    static var seconds: Double { Double(duration.components.seconds) }

    /// The limit of a test's wait for the host's mark. It is past the host's
    /// own, so that a wait of the host that hangs fails the scene with its
    /// message before the test gives up on the mark.
    static let markDuration: Duration = duration + .seconds(15)

    /// `markDuration` in seconds.
    static var markSeconds: Double {
        Double(markDuration.components.seconds)
    }
}

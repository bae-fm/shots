/// The Mac's key focus, which a scene takes for its window only when macOS
/// draws the scene's look in no other way: AppKit draws a default button's
/// accent, and the window server a system alert's glass, as in use only for
/// the window that holds the key focus, and macOS draws its AutoFill button
/// under a focused secure field only while the app is active.
/// The key window takes the keys typed at the Mac and the keys of a menu that
/// another app's test opens, so the app's test runner hands the focus out in
/// turns, and such a scene holds a turn from the moment its window becomes
/// key until its windows are gone. Every other scene draws its windows as key
/// and main (`KeyAppearance`) and takes no turn.
@MainActor
protocol ShotForeground {
    /// The bundle identifiers of the Mac apps that host the app's tests,
    /// which no turn hands the key focus back to. The app knows them.
    var testHostBundleIdentifiers: Set<String> { get }

    /// Runs `body` during a turn of this process in the Mac's foreground, and
    /// ends the turn when `body` returns or throws.
    func inTurn<Result>(
        _ body: @MainActor () async throws -> Result
    ) async throws -> Result
}

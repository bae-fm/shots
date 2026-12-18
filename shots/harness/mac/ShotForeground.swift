/// The Mac's key focus, which a scene takes for its window only when AppKit
/// draws the scene's look in no other way: AppKit draws a default button's
/// accent, such as an alert's, only in the window that holds the key focus.
/// The key window takes the keys typed at the Mac and the keys of a menu that
/// another app's test opens, so the app's test runner hands the focus out in
/// turns, and such a scene holds a turn from the moment its window becomes
/// key until its windows are gone. Every other scene draws its windows as key
/// and main (`KeyAppearance`) and takes no turn.
@MainActor
protocol ShotForeground {
    /// Runs `body` during a turn of this process in the Mac's foreground, and
    /// ends the turn when `body` returns or throws.
    func inTurn<Result>(
        _ body: @MainActor () async throws -> Result
    ) async throws -> Result
}

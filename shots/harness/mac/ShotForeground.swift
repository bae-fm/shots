/// The Mac's key focus, which a scene drawn in use takes for its window while
/// it is captured. The key window takes the keys typed at the Mac and the keys
/// of a menu that another app's test opens, so the app's test runner hands the
/// focus out in turns, and a scene holds a turn from the moment its window
/// becomes key until its capture ends.
@MainActor
protocol ShotForeground {
    /// Runs `body` during a turn of this process in the Mac's foreground, and
    /// ends the turn when `body` returns or throws.
    func inTurn<Result>(
        _ body: @MainActor () async throws -> Result
    ) async throws -> Result
}

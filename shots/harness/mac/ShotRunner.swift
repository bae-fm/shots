import Foundation

/// Takes an app's shots: each selected scene drawn once in the app's look and
/// written as `<board>@macos.png`, with the elements its view lists beside it
/// as `<board>@macos.json`. An app's shots test calls `capture` with its
/// scenes and its look.
@MainActor
enum ShotRunner {
    /// The scenes that failed to render, encode or write, each with why.
    struct Failed: Error, CustomStringConvertible {
        let failures: [String]

        var description: String {
            "scene capture failed:\n" + failures.joined(separator: "\n")
        }
    }

    /// Captures the scenes of `scenes` that `environment` asks for, in
    /// `look`: of those, the run's part when Bazel runs the capture in parts
    /// (`ShotPart`). Every selected scene is attempted, and any failure fails the
    /// capture with the full list, so a broken scene is never a silent skip.
    /// A capture with scenes shown in their windows draws them on the shot
    /// display that builds leases to the test (`ShotDisplay`), which no other
    /// test draws on while the lease lasts.
    /// Nothing the person does at the Mac reaches a scene while it runs.
    /// A scene that needs the Mac's key focus takes it only during a turn of
    /// `foreground`, the app's test runner's turns in the Mac's foreground.
    /// The process's launch arguments set the multicolour accent
    /// (`ShotAccent`), or no scene is captured.
    static func capture(
        _ scenes: [ShotScene],
        in look: some ShotLook,
        foreground: some ShotForeground,
        environment: [String: String] = ProcessInfo.processInfo.environment
    ) async throws {
        try ShotAccent.check(
            UserDefaults.standard.volatileDomain(
                forName: UserDefaults.argumentDomain
            )
        )
        try KeyAppearance.require()
        try await ShotRenderer.leaveKeyFocus(
            after: nil,
            failure: nil,
            returningTo: ShotRenderer.finder,
            by: ContinuousClock.now.advanced(by: HangGuard.duration)
        )
        let request = try ShotRequest(environment)
        try request.part?.claim()
        try FileManager.default.createDirectory(
            at: request.out,
            withIntermediateDirectories: true
        )
        let selected = try request.selected(of: scenes)
        // The person's clicks and scrolls would reach a scene's window.
        let personInput = try PersonInputDrop()
        defer { personInput.stop() }
        // The window server would take the key look of a window the harness
        // draws as key.
        let keyLoss = try KeyLossDrop()
        defer { keyLoss.stop() }
        let boardSizes = try ShotBoardSizes(request.boardSizes)
        var display: ShotDisplay?
        if selected.contains(where: { $0.frame.isWindow }) {
            display = try ShotDisplay.leased(environment)
        }

        var failures: [String] = []
        for scene in selected {
            do {
                let capture = try await ShotRenderer.render(
                    scene,
                    in: look,
                    boardSizes: boardSizes,
                    on: display,
                    foreground: foreground
                )
                let url = request.out
                    .appendingPathComponent("\(scene.id)@macos.png")
                try capture.png.write(to: url)
                try capture.elements.json()
                    .write(
                        to: url.deletingPathExtension()
                            .appendingPathExtension("json")
                    )
            }
            catch {
                failures.append("\(scene.id): \(error)")
            }
        }

        guard failures.isEmpty else { throw Failed(failures: failures) }
    }
}

extension ShotFrame {
    fileprivate var isWindow: Bool {
        if case .window = self {
            true
        }
        else {
            false
        }
    }
}

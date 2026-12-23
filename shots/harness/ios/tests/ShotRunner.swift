import XCTest

/// Takes an app's shots from its UI-testing bundle: each selected scene
/// shown by the shots host app (`ShotHost`), written as `<board>@ios.png`,
/// the screenshot cut to the scene's frame, or the host's own picture of a
/// screen taller than the screen, with the elements the app's
/// accessibility tree lists beside it as `<board>@ios.json`. A scene that
/// fails to show, read or write has why in `<board>@ios.failed`. An app's
/// shots test calls `capture` with its host app.
@MainActor
enum ShotRunner {
    /// Captures the scenes of the shots host app `host` that `environment`
    /// asks for: of those, the run's part when Bazel runs the capture in
    /// parts (`ShotPart`). One launch of the host lists the scenes the
    /// request selects, then shows each in turn, and the capture tells the host to go
    /// on once it has written a scene's shot or recorded its failure. When
    /// the host ends or shows no mark for a scene, as after a crash or a hang,
    /// the capture launches the host again for the scenes it has not shown.
    /// Every selected scene is attempted, and any failure fails the
    /// capture with the full list, so a broken scene is never a silent skip.
    ///
    /// The capture names the scene it shoots in `progressFile`, in the
    /// request's folder, and removes the file when it ends. xcodebuild starts
    /// a test again when its process ends, as after a crash or a kill, and
    /// the capture that then finds the file fails at once, with that scene as
    /// its failure.
    static func capture(
        _ host: XCUIApplication,
        environment: [String: String] = ProcessInfo.processInfo.environment
    ) throws {
        let request = try ShotRequest(environment)
        try request.part?.claim()
        try FileManager.default.createDirectory(
            at: request.out,
            withIntermediateDirectories: true
        )
        let progress = request.out.appendingPathComponent(progressFile)
        if FileManager.default.fileExists(atPath: progress.path) {
            let scene = try String(contentsOf: progress, encoding: .utf8)
            guard !scene.isEmpty else { throw ShotError.restarted(nil) }
            var failures = SceneFailures()
            failures.add(
                "\(ShotError.restarted(scene))",
                of: scene,
                as: "ios",
                in: request.out
            )
            throw failures
        }
        try Data().write(to: progress)
        let shot = Result {
            try shootEach(of: host, asked: environment, request, progress)
        }
        let removed = Result {
            try FileManager.default.removeItem(at: progress)
        }
        switch (shot, removed) {
        case (.success, .success):
            return
        case (.failure(let error), .success), (.success, .failure(let error)):
            throw error
        case (.failure(let shooting), .failure(let removing)):
            // Both failures reach the caller, the scenes' first.
            var failures = SceneFailures()
            if let scenes = shooting as? SceneFailures {
                failures = scenes
            }
            else {
                failures.add("\(shooting)")
            }
            failures.add("removing \(progress.path): \(removing)")
            throw failures
        }
    }

    /// Shoots each scene `asked`, the environment, selects, as `capture`
    /// says, naming each in `progress` before it shoots it.
    private static func shootEach(
        of host: XCUIApplication,
        asked environment: [String: String],
        _ request: ShotRequest,
        _ progress: URL
    ) throws {
        var launching = environment.filter {
            $0.key.hasPrefix(ShotLaunch.variablePrefix)
                || $0.key == ShotRequest.outputsVariable
                || ShotPart.variables.contains($0.key)
        }
        var failures = SceneFailures()
        func fail(_ id: String, _ why: String) {
            failures.add(why, of: id, as: "ios", in: request.out)
        }
        // The scenes a launch after the first is for: those the host had
        // not shown when it stopped answering.
        var unshown: [String]?
        while true {
            host.launchEnvironment = launching
            host.launch()
            let listing: XCUIElement
            do {
                listing = try mark(
                    ShotLaunch.listed,
                    failed: ShotLaunch.listingFailed,
                    of: host,
                    for: "the list of scenes"
                )
            }
            catch {
                guard let unshown else { throw error }
                for id in unshown {
                    fail(
                        id,
                        "the shots host app, launched again for it, "
                            + "listed no scenes: \(error)"
                    )
                }
                break
            }
            let ids = listing.label.split(separator: "\n").map(String.init)
            next()
            unshown = []
            scenes: for (index, id) in ids.enumerated() {
                do {
                    try Data(id.utf8).write(to: progress)
                    try shoot(id, of: host, into: request.out)
                }
                catch let error as ShotError {
                    fail(id, "\(error)")
                    switch error {
                    case .noMark, .hostEnded:
                        unshown = Array(ids[(index + 1)...])
                        break scenes
                    default:
                        break
                    }
                }
                catch {
                    fail(id, "\(error)")
                }
                next()
            }
            guard let rest = unshown, !rest.isEmpty else { break }
            launching = ShotRequest.selecting(rest, in: launching)
        }
        host.terminate()
        try failures.check()
    }

    /// The file in the request's folder that names the scene the capture
    /// shoots, while it runs. The checker removes it before each capture
    /// (`IOS_PROGRESS_FILE` in the shots program), so one a stopped capture
    /// left never reads as a restart.
    static let progressFile = "ios-capture-progress"

    /// Writes the shot of scene `id`, which `host` shows, into `out`:
    /// waits for the scene to settle, touches what it touches, and writes
    /// `<id>@ios.png` and its element list beside it.
    private static func shoot(
        _ id: String,
        of host: XCUIApplication,
        into out: URL
    ) throws {
        var mark = try self.mark(
            ShotLaunch.ready(id),
            failed: ShotLaunch.failed(id),
            of: host,
            for: "scene \(id)"
        )
        // Each mark names the touch that follows it, and the host shows the
        // next mark once what the touch opens has settled.
        var number = 0
        while let value = mark.value as? String, !value.isEmpty {
            number += 1
            let touch = ShotTouchTurn(
                scene: id,
                number: number,
                touch: try ShotTouch(markValue: value)
            )
            try self.touch(touch, in: host, mark: mark)
            mark = try self.mark(
                ShotLaunch.opened(id, after: number),
                failed: ShotLaunch.failed(id),
                of: host,
                for: "what \(touch) opens"
            )
        }
        let url = ShotRequest.picture(of: id, in: out)
        let screenshot = XCUIScreen.main.screenshot().image
        let elements = try ShotElementList.read(
            board: id,
            host: host.snapshot(),
            frame: mark.frame,
            marked: try ShotLaunch.frames(from: mark.label),
            scale: Int(screenshot.scale)
        )
        // The host draws the picture of a frame taller than the screen, which
        // a screenshot would cut short.
        if mark.frame.height > screenshot.size.height {
            guard FileManager.default.fileExists(atPath: url.path) else {
                throw ShotError.noHostPicture(id)
            }
        }
        else {
            try png(of: screenshot, cutTo: mark.frame, scene: id).write(to: url)
        }
        try elements.json()
            .write(
                to: url.deletingPathExtension().appendingPathExtension("json")
            )
    }

    /// Tells the host, through `ShotLaunch.next`, that the capture, or a
    /// test that drives the host itself, is done with what it shows.
    static func next() {
        CFNotificationCenterPostNotification(
            CFNotificationCenterGetDarwinNotifyCenter(),
            CFNotificationName(ShotLaunch.next as CFString),
            nil,
            nil,
            true
        )
    }

    /// The mark `identifier` of `host`, once it shows; throws what the host
    /// says when it shows the mark `failed` instead, when the host ends, or
    /// when it shows neither within the hang guard. `what` names what the
    /// mark answers.
    static func mark(
        _ identifier: String,
        failed: String,
        of host: XCUIApplication,
        for what: String
    ) throws -> XCUIElement {
        let mark = host.descendants(matching: .any)
            .matching(
                NSPredicate(
                    format: "identifier IN %@",
                    [identifier, failed]
                )
            )
            .firstMatch
        // One wait for either: XCTest polls a block predicate as often as
        // it polls an element's existence.
        let answered = NSPredicate { _, _ in
            mark.exists || host.state == .notRunning
        }
        _ = XCTWaiter()
            .wait(
                for: [
                    XCTNSPredicateExpectation(predicate: answered, object: nil)
                ],
                timeout: HangGuard.markSeconds
            )
        guard mark.exists else {
            if host.state == .notRunning { throw ShotError.hostEnded(what) }
            throw ShotError.noMark(what)
        }
        guard mark.identifier == identifier else {
            throw ShotError.hostFailed(what, mark.label)
        }
        return mark
    }

    /// Touches the middle of the one element of the scene's element list in
    /// `host`, read at the `mark` the host showed before `turn`, whose label
    /// is the touch's, as a person touches what VoiceOver reads as one
    /// element. Fails when the list holds no such element or several.
    private static func touch(
        _ turn: ShotTouchTurn,
        in host: XCUIApplication,
        mark: XCUIElement
    ) throws {
        let frame = mark.frame
        let targets =
            try ShotElementList.elements(
                board: turn.scene,
                host: host.snapshot(),
                frame: frame,
                reached: try ShotLaunch.frames(from: mark.label).reached
            )
            .filter { $0.label == turn.touch.label }
        guard targets.count == 1, let target = targets.first?.bounds else {
            throw ShotError.touchTarget(turn, targets.count)
        }
        let middle = host.coordinate(withNormalizedOffset: .zero)
            .withOffset(
                CGVector(
                    dx: frame.minX + target.x + target.width / 2,
                    dy: frame.minY + target.y + target.height / 2
                )
            )
        switch turn.touch.gesture {
        case .tap: middle.tap()
        case .hold: middle.press(forDuration: 1)
        }
    }

    /// The pixels of `screenshot` inside `frame`, in points, as PNG bytes.
    private static func png(
        of screenshot: UIImage,
        cutTo frame: CGRect,
        scene: String
    ) throws -> Data {
        let scale = screenshot.scale
        guard let cut = crop(screenshot, to: frame, scale: scale),
            let data = UIImage(cgImage: cut, scale: scale, orientation: .up)
                .pngData()
        else {
            throw ShotError.pngEncodingFailed(scene)
        }
        return data
    }

    /// The image pixels inside `frame`, in points at `scale`.
    static func crop(
        _ picture: UIImage,
        to frame: CGRect,
        scale: CGFloat
    ) -> CGImage? {
        let pixels = CGRect(
            x: frame.minX * scale,
            y: frame.minY * scale,
            width: frame.width * scale,
            height: frame.height * scale
        )
        .integral
        return picture.cgImage?.cropping(to: pixels)
    }
}

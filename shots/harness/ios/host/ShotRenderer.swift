import SwiftUI
import UIKit

/// Shows the scenes of a launch for the UI test to shoot, one after another.
/// Each scene's dressed view is hosted in a `UIHostingController` in a
/// window of its own on the app's window scene, filling the screen or, for
/// a component, at its board's size in the middle of it; a component whose
/// board the screen cannot hold fails. A screen whose board is taller than
/// the screen gets a window as tall as the board, and the renderer draws its
/// picture from that window, since a screenshot shows only the screen. Once
/// the view has settled, the renderer shows the mark whose frame is the
/// scene's frame on the screen.
@MainActor
enum ShotRenderer {
    /// Answers the launch on `windowScene`, as `environment` asks for it
    /// (`ShotLaunch`): lists the scenes of `scenes` the request selects,
    /// then shows each of them in turn, drawn in `look` and settled.
    /// After each answer it waits for the UI test's `next`, then takes down
    /// the windows of the answer, which `shown` keeps meanwhile, and goes
    /// on. A scene starts from nothing the scene before it left: a window
    /// and view state of its own, a dressing of its own, and the stores its
    /// stage builds.
    static func run(
        on windowScene: UIWindowScene,
        scenes: [ShotScene],
        look: any ShotLook,
        environment: [String: String],
        keeping shown: ShotWindows
    ) async {
        // UIKit's own transitions, such as an alert's presentation, land at
        // once, as `shotStill` makes SwiftUI's: the screenshot shows what
        // the screen draws, partway through an animation or not.
        UIView.setAnimationsEnabled(false)
        ShotNext.listen()
        let center = NotificationCenter.default
        let keyboard = ShotKeyboard(
            center: center,
            awaitsKeyboardProcess: ShotKeyboard.uikitAwaitsKeyboardProcess
        )
        let editing = ShotCaret.watchEditing(in: windowScene, from: center)
        defer {
            for observer in editing { center.removeObserver(observer) }
        }
        let selected: [ShotScene]
        let boardSizes: ShotBoardSizes
        let out: URL
        do {
            let request = try ShotRequest(environment)
            selected = try request.selected(of: scenes, id: \.id)
            boardSizes = try ShotBoardSizes(request.boardSizes)
            out = request.out
        }
        catch {
            shown.keep(
                ShotMark.show(
                    ShotLaunch.listingFailed,
                    saying: { "\(error)" },
                    value: nil,
                    at: nil,
                    on: windowScene
                )
            )
            return
        }
        shown.keep(
            ShotMark.show(
                ShotLaunch.listed,
                saying: { selected.map(\.id).joined(separator: "\n") },
                value: nil,
                at: nil,
                on: windowScene
            )
        )
        await ShotNext.heard()
        shown.takeDown()
        for scene in selected {
            let answer = Task {
                await self.answer(
                    scene,
                    in: look,
                    boardSizes: boardSizes,
                    out: out,
                    keyboard: keyboard,
                    on: windowScene,
                    keeping: shown
                )
            }
            await ShotNext.heard()
            // The UI test may be done before the answer is, such as when a
            // touch found nothing to touch.
            answer.cancel()
            await answer.value
            shown.takeDown()
        }
    }

    /// Shows `scene` drawn in `look` and settled, with a mark each time the
    /// scene settles: once it shows, and after each touch. Each mark gives
    /// the touch that follows it, and the last gives none. When
    /// the scene cannot be shown, shows the mark that says why instead.
    /// `shown` keeps each window the scene shows. Returns once the last
    /// mark shows, or when the task is cancelled.
    private static func answer(
        _ scene: ShotScene,
        in look: any ShotLook,
        boardSizes: ShotBoardSizes,
        out: URL,
        keyboard: ShotKeyboard,
        on windowScene: UIWindowScene,
        keeping shown: ShotWindows
    ) async {
        do {
            try await keyboard.down()
            let settled = try await show(
                scene,
                in: look,
                boardSizes: boardSizes,
                keyboard: keyboard,
                on: windowScene,
                keeping: shown
            )
            let touches = scene.touches.touches
            let mark = { (identifier: String, next: Int) in
                shown.keep(
                    ShotMark.show(
                        identifier,
                        saying: {
                            do {
                                return ShotLaunch.label(
                                    reaching: try ShotVoiceOver.frames(
                                        in: settled.window
                                    ),
                                    materials: ShotMaterial.frames(
                                        in: settled.window
                                    )
                                )
                            }
                            catch {
                                return ShotLaunch.label(failing: "\(error)")
                            }
                        },
                        value: touches.indices.contains(next)
                            ? touches[next].markValue : nil,
                        at: settled.frame,
                        on: windowScene
                    )
                )
            }
            if touches.isEmpty {
                try picture(of: settled, as: scene.id, into: out)
            }
            mark(ShotLaunch.ready(scene.id), 0)
            for touch in touches.indices.map({ $0 + 1 }) {
                try await settleAfterTouch(settled, keyboard: keyboard)
                if touch == touches.count {
                    try picture(of: settled, as: scene.id, into: out)
                }
                mark(ShotLaunch.opened(scene.id, after: touch), touch)
            }
        }
        catch {
            if Task.isCancelled { return }
            shown.keep(
                ShotMark.show(
                    ShotLaunch.failed(scene.id),
                    saying: { "\(error)" },
                    value: nil,
                    at: nil,
                    on: windowScene
                )
            )
        }
    }

    /// A scene the renderer shows, settled.
    private struct Shown {
        /// The window that shows the scene.
        let window: UIWindow
        /// The scene's frame on the screen.
        let frame: CGRect
        /// The hosting controller's view, which `stage` reads.
        let host: UIView
        let stage: ShotStage
        /// Whether the window is taller than the screen, so that the
        /// renderer draws the picture from it.
        let tall: Bool
    }

    /// Writes the pixels of `shown`'s frame, drawn from its window, as
    /// `<id>@ios.png` in `folder`, when the window is taller than the
    /// screen; the UI test cuts every other picture from a screenshot.
    private static func picture(
        of shown: Shown,
        as id: String,
        into folder: URL
    ) throws {
        guard shown.tall else { return }
        var drawn = false
        let format = UIGraphicsImageRendererFormat()
        format.preferredRange = .standard
        let picture = UIGraphicsImageRenderer(
            size: shown.frame.size,
            format: format
        )
        .image {
            context in
            drawn = shown.window.drawHierarchy(
                in: shown.window.bounds,
                afterScreenUpdates: true
            )
        }
        guard drawn else { throw ShotError.incompleteDraw(id) }
        guard let data = picture.pngData() else {
            throw ShotError.pngEncodingFailed(id)
        }
        try data.write(to: ShotRequest.picture(of: id, in: folder))
    }

    /// Returns once the UI test's next touch of what `shown` touches
    /// (`ShotScene.touches`) has changed a frame in its window, such as by
    /// opening a menu or a sheet, and the scene has settled again. A touch
    /// that opens a menu or a sheet adds views to the window, and one that
    /// shows more of a SwiftUI view adds elements that VoiceOver reaches,
    /// which are no views.
    private static func settleAfterTouch(
        _ shown: Shown,
        keyboard: ShotKeyboard
    ) async throws {
        func shownFrames() throws -> [CGRect] {
            frames(below: shown.window)
                + (try ShotVoiceOver.frames(in: shown.window))
        }
        let closed = try shownFrames()
        try await Wait.untilLaidOut(shown.window) {
            try shownFrames() != closed
        }
        try await settle(
            shown.window,
            host: shown.host,
            keyboard: keyboard,
            until: shown.stage.isReady,
            drawn: shown.stage.isDrawn
        )
    }

    /// `scene` drawn in `look` in a window of its own on `windowScene`, once
    /// it has settled, with the scene's frame on the screen. `shown` keeps
    /// the window from when it shows. A component is drawn at its size in
    /// `boardSizes`, which must fit on the screen: a frame past the screen's
    /// edge would give a picture that the screenshot cuts short and an
    /// element list of the whole frame.
    private static func show(
        _ scene: ShotScene,
        in look: any ShotLook,
        boardSizes: ShotBoardSizes,
        keyboard: ShotKeyboard,
        on windowScene: UIWindowScene,
        keeping shown: ShotWindows
    ) async throws -> Shown {
        let stage = try scene.stage()
        let dressing = try look.dress(stage.view, framedAs: scene.frame)
        let window = UIWindow(windowScene: windowScene)
        window.accessibilityIdentifier = ShotLaunch.screen
        let hosting = UIHostingController(
            rootView: dressing.rootView.shotStill()
        )
        let frame: CGRect
        var tall = false
        switch scene.frame {
        case .screen:
            // A board taller than the screen gets a window as tall as the
            // board, so the view draws the page below the screen's edge.
            if let board = boardSizes.listed(scene.id),
                board.height > window.bounds.height
            {
                window.frame.size.height = board.height
                tall = true
            }
            window.rootViewController = hosting
            frame = window.bounds
        case .component:
            let size = try boardSizes.size(of: scene.id)
            let screen = window.bounds.size
            guard size.width <= screen.width, size.height <= screen.height
            else {
                throw ShotError.offScreen(scene.id, size, screen)
            }
            // On whole points, so the shot's crop of the screenshot falls
            // on whole pixels.
            let origin = CGPoint(
                x: ((window.bounds.width - size.width) / 2).rounded(.down),
                y: ((window.bounds.height - size.height) / 2).rounded(.down)
            )
            frame = CGRect(origin: origin, size: size)
            // A component drawn in the middle of the screen is under no bar.
            hosting.safeAreaRegions = []
            let holder = UIViewController()
            holder.addChild(hosting)
            holder.view.addSubview(hosting.view)
            hosting.view.frame = frame
            hosting.didMove(toParent: holder)
            window.rootViewController = holder
        }
        dressing.dress(window)
        window.makeKeyAndVisible()
        shown.keep(window)
        try await settle(
            window,
            host: hosting.view,
            keyboard: keyboard,
            until: stage.isReady,
            drawn: stage.isDrawn
        )
        return Shown(
            window: window,
            frame: frame,
            host: hosting.view,
            stage: stage,
            tall: tall
        )
    }

    /// Wait until the scene says what it shows has arrived, then until the
    /// keyboard a focused field brings up is up at its full height, then until
    /// no frame in `window` moves across an idle of the main run loop, and
    /// again if coming to rest asked for more. The window holds what the
    /// view presents over itself, such as an alert or a sheet. The awaits
    /// are what let the scene's main-actor work run; blocking the main
    /// thread would starve it.
    ///
    /// An idle can come while main-actor work is still queued, so a tree
    /// can read the same across one before a chain of main-actor steps that
    /// moves no frame has done anything; a scene whose reads start that way
    /// names in `isReady` what they bring, such as a store's list. What a
    /// view builds from a read it makes itself, which no store publishes, is
    /// named in `isDrawn`, read from the laid-out tree of `host`.
    static func settle(
        _ window: UIWindow,
        host: UIView,
        keyboard: ShotKeyboard,
        until isReady: @MainActor () -> Bool,
        drawn isDrawn: @MainActor (UIView) -> Bool
    ) async throws {
        while true {
            try await Wait.until { isReady() }
            try await Wait.untilLaidOut(host) { isDrawn(host) }
            try await keyboard.settled(over: window)
            try await Wait.untilSteady {
                window.layoutIfNeeded()
                ShotCaret.hide(below: window)
                return frames(below: window)
            }
            if isReady(), isDrawn(host), try keyboard.isSettled(over: window) {
                return
            }
        }
    }

    /// The frames of every view below `view`, depth first.
    private static func frames(below view: UIView) -> [CGRect] {
        view.subviews.flatMap { [$0.frame] + frames(below: $0) }
    }
}

/// The windows the host shows for what it answers now: the listing's mark,
/// or a scene's window and marks. The host keeps them until the UI test is
/// done with them, then takes them down before it shows the next scene.
@MainActor
final class ShotWindows {
    private var windows: [UIWindow] = []

    func keep(_ window: UIWindow) {
        windows.append(window)
    }

    /// Takes down each window kept: ends its editing, so that the keyboard
    /// a field of it brought up goes down, hides it, and lets go of its
    /// content, what it presents over the content with it.
    func takeDown() {
        for window in windows {
            window.endEditing(true)
            window.isHidden = true
            window.rootViewController = nil
        }
        windows = []
    }
}

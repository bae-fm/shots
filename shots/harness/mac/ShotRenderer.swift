import AppKit
import SwiftUI

/// Renders a `ShotScene` into a deterministic 2x PNG. The view is hosted in a
/// window on the `ShotDisplay` dressed by the app's look, laid out, settled,
/// then captured through the window server, which draws it as a screen shows
/// it: the window of a scene shown in its window, or a borderless panel for a
/// scene's view alone. AppKit's own drawing of a view into a bitmap
/// (`cacheDisplay`) draws SwiftUI's shadows otherwise than the screen does. A
/// scene drawn in use draws its windows as key and main (`KeyAppearance`)
/// without making them key, unless its key window needs the Mac's key focus
/// (`ShotForeground`): such a scene settles, then takes a turn, activates the
/// app, makes its key window key, settles again, is captured, again whenever
/// its key window lost the focus meanwhile, and takes its windows down during
/// the turn.
@MainActor
enum ShotRenderer {
    /// Backing-store scale for every capture. Fixed rather than read from the
    /// screen so a headless or non-Retina host produces the same pixels.
    nonisolated static let scale = ShotDisplay.scale

    /// What one capture of a scene yields: its pixels, and the elements its
    /// hosted view's accessibility tree lists, read in the same settled state.
    struct Capture {
        let png: Data
        let elements: ShotElementList
    }

    /// `scene` captured in `look` on `display`; a component scene is drawn at
    /// its size in `boardSizes`, whatever its own `size` says. A scene
    /// whose key window needs the Mac's key focus is captured during a turn
    /// of `foreground`. A scene that leaves a window up fails, whether or not
    /// it was captured. `windowServer` gives the scene's pictures, and has
    /// `windowsLeaveWithin` to drop the windows the scene took down. `pointer`
    /// leaves `display` before the scene is built, so a scene shows hover only
    /// when it stages it.
    static func render(
        _ scene: ShotScene,
        in look: some ShotLook,
        boardSizes: ShotBoardSizes,
        on display: ShotDisplay,
        foreground: some ShotForeground,
        pointer: some MacPointer = SystemPointer(),
        windowServer: some MacWindowServer = SystemWindowServer(),
        windowsLeaveWithin: Duration = HangGuard.duration,
        clock: ContinuousClock = ContinuousClock()
    ) async throws -> Capture {
        var scene = scene
        if case .component = scene.frame {
            scene.size = try boardSizes.size(of: scene.id)
        }
        try display.moveAway(pointer)
        var takenDown: [CGWindowID: NSWindow] = [:]
        let outcome: Result<Capture, any Error>
        do {
            outcome = .success(
                try await draw(
                    scene,
                    in: look,
                    on: display,
                    foreground: foreground,
                    server: windowServer,
                    clock: clock,
                    takingDownInto: &takenDown
                )
            )
        }
        catch {
            outcome = .failure(error)
        }
        let left = await closeWindowsLeftUp(
            takenDown: takenDown,
            on: display,
            server: windowServer,
            within: windowsLeaveWithin,
            clock: clock
        )
        guard left.isEmpty else {
            let failure: (any Error)? =
                if case .failure(let error) = outcome { error }
                else { nil }
            throw ShotError.windowsLeftUp(scene.id, left, after: failure)
        }
        return try outcome.get()
    }

    /// `scene` captured in `look` from a window of its own, which is closed
    /// before this returns or throws. Each window taken down goes into
    /// `takenDown`.
    private static func draw(
        _ scene: ShotScene,
        in look: some ShotLook,
        on display: ShotDisplay,
        foreground: some ShotForeground,
        server: some MacWindowServer,
        clock: ContinuousClock,
        takingDownInto takenDown: inout [CGWindowID: NSWindow]
    ) async throws -> Capture {
        // The window server would take the key or main look of a window that
        // the capture draws as key or main.
        let keyLoss = try KeyLossDrop()
        defer { keyLoss.stop() }
        let stage = try scene.stage()
        let dressing = try look.dress(stage.view, framedAs: scene.frame)
        defer { dressing.undress() }
        let (window, captured) = try hostWindow(
            dressing.rootView.shotStill(),
            for: scene,
            on: display
        )
        dressing.dress(window)
        window.isReleasedWhenClosed = false
        // Close the window however the render ends, a failure to place it
        // among them: the scene's view raises its alerts once it is in the
        // window, shown or not, and an alert left up is listed and captured
        // with every scene after it.
        defer {
            takeDown(
                window,
                overlays: dressing.overlays.map(\.panel),
                into: &takenDown
            )
        }
        // Before the scene's view is up: the app that the key focus goes back
        // to when the scene's own code takes it outside a turn. That app can
        // be another test host in the middle of its turn.
        let frontBeforeScene = keyFocusReturnApp(
            front: NSWorkspace.shared.frontmostApplication,
            excluding: []
        )
        try place(window, on: display, scene: scene)
        try show(window, inactive: scene.frame.isInactive, scene: scene)

        func settleScene(by end: ContinuousClock.Instant) async throws {
            try await settle(
                scene: scene,
                host: captured,
                clock: clock,
                by: end,
                until: stage.isReady
            ) { host in
                let drawn = stage.isDrawn(host)
                try checkPlacement(window, on: display, scene: scene)
                return drawn
            }
        }

        func captureScene(by end: ContinuousClock.Instant) async throws
            -> Capture
        {
            let result = try await capture(
                window,
                host: captured,
                scene: scene,
                on: display,
                server: server,
                dressing: dressing,
                by: end
            )
            guard clock.now < end else {
                throw ShotError.sceneNeverSettled(
                    scene.id,
                    waitingFor: "the scene's picture and accessibility data"
                )
            }
            return result
        }

        /// Places the window again after a change of displays moved or
        /// resized it, keeping the scene's state, so that its layout settles
        /// at the new place by `end`.
        func placeAgain(
            after change: WindowCapturePlacementChanged,
            by end: ContinuousClock.Instant
        ) async throws {
            guard clock.now < end else { throw change }
            try Task.checkCancellation()
            try place(window, on: display, scene: scene, after: change)
            try await Wait.nextIdle(before: end, file: #filePath, line: #line)
        }

        func captureInTurn(by turnEnd: ContinuousClock.Instant) async throws
            -> Capture
        {
            while true {
                do {
                    try await takeKeyFocus(
                        window,
                        dressing: dressing,
                        scene: scene,
                        by: turnEnd
                    )
                    let kept = try await whileKeyFocusHolds(
                        window,
                        dressing: dressing,
                        scene: scene
                    ) {
                        // The key window draws its default button's accent
                        // and its alert's glass as in use, which can change
                        // what the scene shows.
                        try await settleScene(by: turnEnd)
                        return try await captureScene(by: turnEnd)
                    }
                    if let kept { return kept }
                }
                catch let change as WindowCapturePlacementChanged {
                    try await placeAgain(after: change, by: turnEnd)
                }
            }
        }

        func needsTurn() -> Bool {
            !scene.frame.isInactive && needsKeyFocus(window, dressing: dressing)
        }

        let end = clock.now.advanced(by: HangGuard.sceneDuration)
        settling: while true {
            do {
                try await settleScene(by: end)
                if needsTurn() { break settling }
                // The scene's own code can make one of its windows key, which
                // makes the app active and takes the Mac's key focus from
                // the app that held it. An active app's windows lose their
                // key and main looks whenever another app takes a turn.
                try await leaveKeyFocus(
                    .capture(of: scene.id),
                    returningTo: frontBeforeScene,
                    by: end
                )
                let taken = try await captureScene(by: end)
                // A window that needs the key focus, such as an alert, can
                // come up during the capture, which draws it inactive.
                if needsTurn() { break settling }
                return taken
            }
            catch let change as WindowCapturePlacementChanged {
                try await placeAgain(after: change, by: end)
            }
        }
        return try await foreground.inTurn {
            // Before the app activates: the app the turn gives the key focus
            // back to.
            let returnApp = keyFocusReturnApp(
                front: NSWorkspace.shared.frontmostApplication,
                excluding: foreground.testHostBundleIdentifiers
            )
            // The turn's work has a limit of its own, from the start of the
            // turn, which leaves out the wait for the turn.
            let turnEnd = clock.now.advanced(by: HangGuard.duration)
            let result: Result<Capture, any Error>
            do {
                result = .success(
                    try await captureInTurn(by: turnEnd)
                )
            }
            catch {
                result = .failure(error)
            }
            // The scene's windows and the app's activation go before the turn
            // ends, so the key focus goes with them, however the capture
            // ended.
            takeDown(
                window,
                overlays: dressing.overlays.map(\.panel),
                into: &takenDown
            )
            let failure: (any Error)? =
                if case .failure(let error) = result { error }
                else { nil }
            try await leaveKeyFocus(
                .turn(of: scene.id, failure: failure),
                returningTo: returnApp,
                by: clock.now.advanced(by: HangGuard.duration)
            )
            return try result.get()
        }
    }

    /// Takes down a scene's `window` and its `overlays` (`tearDown`), and adds
    /// each window they showed to `takenDown`, which the check for windows
    /// left up waits for the window server to drop.
    private static func takeDown(
        _ window: NSWindow,
        overlays: [NSPanel],
        into takenDown: inout [CGWindowID: NSWindow]
    ) {
        for shown in ([window] + overlays).flatMap(\.withWindowsOverIt)
        where shown.windowNumber > 0 {
            takenDown[CGWindowID(shown.windowNumber)] = shown
        }
        tearDown(window, overlays: overlays)
        // The window server takes the windows off the screen once the
        // transaction commits.
        CATransaction.flush()
    }

    /// Takes down `window`, the sheets over it and the sheets of the
    /// `overlays` over it, such as a layer panel's, the top one first. Each
    /// lets go of its content, so work the content queued, such as a pop-up
    /// it raises over its own window, finds its view in no window.
    private static func tearDown(
        _ window: NSWindow,
        overlays: [NSPanel]
    ) {
        for panel in overlays.reversed() {
            takeDownSheet(of: panel)
        }
        takeDownSheet(of: window)
        window.contentViewController = nil
        window.contentView = nil
        window.close()
    }

    /// Ends `window`'s sheet, if it has one, and takes it down.
    private static func takeDownSheet(of window: NSWindow) {
        guard let sheet = window.attachedSheet else { return }
        // Ordering a window out plays its animation, during which the
        // window server still shows it.
        sheet.animationBehavior = .none
        window.endSheet(sheet)
        sheet.orderOut(nil)
        tearDown(sheet, overlays: [])
    }

    /// The pixels of `window` and the elements below `host`, once settled.
    private static func capture(
        _ window: NSWindow,
        host: NSView,
        scene: ShotScene,
        on display: ShotDisplay,
        server: some MacWindowServer,
        dressing: any ShotDressing,
        by end: ContinuousClock.Instant
    ) async throws -> Capture {
        // The app shows the alerts a few run loop passes after AppKit orders
        // the window in, so the renderer waits for them before it makes the
        // top one key.
        let placement = placementRequirement(
            of: window,
            on: display,
            scene: scene
        )
        let panels = try await shownPanels(
            of: dressing,
            over: window,
            requiring: placement,
            by: end
        )
        // A scene shown in its window takes the whole window, its title bar
        // and toolbar included.
        let size = scene.frame.isWindow ? host.bounds.size : scene.size
        let pixels = try await windowPNG(
            of: window,
            size: size,
            panels: panels,
            dressing: dressing,
            active: !scene.frame.isInactive,
            on: display,
            server: server,
            scene: scene,
            requiring: placement,
            by: end
        )
        // Nothing awaits between the pixels and the tree, so both read the
        // same settled state.
        return Capture(
            png: pixels,
            elements: try ShotElementList.read(
                board: scene.id,
                window: window,
                overlays: dressing.overlays,
                size: size,
                scale: scale
            )
        )
    }

    /// The window on `display` that `rootView` is shown in for `scene`, and
    /// the view the capture settles: the view alone in a borderless panel, or
    /// for a scene shown in its window, the whole frame, title bar and toolbar
    /// included, the way the app's window controller hosts it.
    private static func hostWindow(
        _ rootView: some View,
        for scene: ShotScene,
        on display: ShotDisplay
    ) throws -> (NSWindow, NSView) {
        let window: NSWindow
        let host: NSView
        switch scene.frame {
        case .window(let title, let titleBar, _):
            let hosting = NSHostingController(rootView: rootView)
            // A window with a hidden title bar has no toolbar either: its
            // content holds what a toolbar would.
            hosting.sceneBridgingOptions =
                titleBar == .hidden ? [] : .toolbars
            // The window's size is the scene's, whatever the content asks for.
            hosting.sizingOptions = []
            window = try shownWindow(
                for: scene,
                style: [.titled, .closable, .miniaturizable, .resizable],
                on: display
            )
            if titleBar == .hidden {
                // SwiftUI's hidden-title-bar window lets its content reach
                // the top edge; the hosting view otherwise keeps the title
                // bar's height as a safe area and shifts the content down.
                hosting.safeAreaRegions = []
                window.showOnlyWindowButtonsInShot()
            }
            // Ordering a window in plays its zoom-in, which the window
            // server's capture can catch partway.
            window.animationBehavior = .none
            window.contentViewController = hosting
            sizeWindow(window, for: scene)
            window.title = title
            guard let frame = window.contentView?.superview else {
                window.close()
                throw ShotError.noFrameView(scene.id)
            }
            host = frame
        case .content, .component:
            // A board can be a fraction of a point off the whole points a
            // window takes, so the view keeps the board's size at the top left
            // of its panel.
            let hosting = NSHostingView(
                rootView:
                    rootView
                    .frame(width: scene.size.width, height: scene.size.height)
                    .frame(
                        maxWidth: .infinity,
                        maxHeight: .infinity,
                        alignment: .topLeading
                    )
            )
            // The size is the board's, whatever the content asks for: a scene
            // taller than its board would otherwise grow the host's window on
            // some runs and not on others.
            hosting.sizingOptions = []
            window = try shownWindow(
                for: scene,
                style: .borderless,
                on: display
            )
            window.animationBehavior = .none
            window.contentView = hosting
            sizeWindow(window, for: scene)
            host = hosting
        }
        // Above the normal level, where other apps' windows are, since macOS
        // marks a window that one covers whole as occluded and AppKit stops
        // its frames. Above the menu bar too, so that a view as tall as the
        // display shows whole.
        window.level = .statusBar
        // Whole on the shot display before the run loop turns, which can
        // begin a sheet that AppKit moves the window to the Mac's own display
        // for, and back from when the sheet ends.
        do { try place(window, on: display, scene: scene) }
        catch {
            window.close()
            throw error
        }
        return (window, host)
    }

    /// The empty window of a scene in `style`: a panel that does not activate
    /// the app.
    ///
    /// A titled window made with no screen moves onto the display with the
    /// menu bar whatever origin it is given, so it is made on `display`'s
    /// screen, at the origin of that screen's free area. AppKit then sizes it
    /// against that display rather than the Mac's own.
    private static func shownWindow(
        for scene: ShotScene,
        style: NSWindow.StyleMask,
        on display: ShotDisplay
    ) throws -> NSWindow {
        let screen = try display.screen()
        let origin = NSPoint(
            x: screen.visibleFrame.minX - screen.frame.minX,
            y: screen.visibleFrame.minY - screen.frame.minY
        )
        return ShotPanel(
            contentRect: NSRect(origin: origin, size: scene.contentSize),
            style: style,
            screen: screen
        )
    }

    /// Wait until the scene says what it shows has arrived, then until no
    /// frame in `host` moves across an idle of the main run loop, and again
    /// if coming to rest asked for more. The awaits are what let the
    /// scene's main-actor work run; blocking the main thread would starve
    /// it.
    ///
    /// An idle can come while main-actor work is still queued, so a tree
    /// can read the same across one before a chain of main-actor steps that
    /// moves no frame has done anything; a scene whose reads start that way
    /// names in `isReady` what they bring, such as a store's list. What a view
    /// builds from a read it makes itself, which no store publishes, is
    /// named in `isDrawn`, read from the laid-out tree.
    ///
    /// Layout and capture share the scene's end, including a new layout
    /// when the Mac's displays change.
    private static func settle(
        scene: ShotScene,
        host: NSView,
        clock: ContinuousClock,
        by end: ContinuousClock.Instant,
        until isReady: @MainActor () -> Bool,
        drawn isDrawn: @MainActor (NSView) throws -> Bool
    ) async throws {
        var waitingFor = ""
        do {
            while true {
                waitingFor = "the scene to say what it shows has arrived"
                try await Wait.until(by: end) { isReady() }
                waitingFor =
                    "the scene's view to draw what it builds from a read"
                try await Wait.untilLaidOut(host, by: end) { try isDrawn(host) }
                waitingFor = "the frames of the scene's view to stop moving"
                try await Wait.untilSteady(by: end) {
                    host.layoutSubtreeIfNeeded()
                    return settledFrames(of: host)
                }
                if isReady(), try isDrawn(host) { return }
                if clock.now >= end {
                    throw Wait.TimedOut(file: #filePath, line: #line)
                }
                // Coming to rest asked for more, which the next pass waits for
                // within the same end.
                waitingFor =
                    "the scene to stay ready and drawn once its frames stopped moving"
            }
        }
        catch is Wait.TimedOut {
            throw ShotError.sceneNeverSettled(scene.id, waitingFor: waitingFor)
        }
    }

    /// The frames of every view below `view`, depth first.
    private static func frames(below view: NSView) -> [CGRect] {
        view.subviews.flatMap { [$0.frame] + frames(below: $0) }
    }

    /// The frames `settle` waits on: the host's own, which the window can
    /// still resize, and every view below it.
    private static func settledFrames(of host: NSView) -> [CGRect] {
        [host.frame] + frames(below: host)
    }
}

/// The window of every scene. It activates the app like any window, so a
/// sheet hung from it, which AppKit makes key as it begins, takes no key
/// focus while the app is not active, as it is only during a scene's turn
/// (`ShotForeground`). It says it can be key and main, as the app's own
/// windows do.
final class ShotPanel: NSPanel {
    override var canBecomeKey: Bool { true }
    override var canBecomeMain: Bool { true }

    /// A panel of `style` that stays up while the app is not active.
    convenience init(
        contentRect: NSRect,
        style: NSWindow.StyleMask,
        screen: NSScreen
    ) {
        self.init(
            contentRect: contentRect,
            styleMask: style,
            backing: .buffered,
            defer: false,
            screen: screen
        )
        // A panel hides when its app is not active, as this app is but for
        // the turns of the scenes that need the key focus.
        hidesOnDeactivate = false
    }

    /// The panel keeps the size the scene gives it. AppKit fits a window to
    /// a display as it sizes it and orders it in, and can fit it to the Mac's
    /// own display rather than the shot display the window is on; `place`
    /// refuses a window that does not fit the shot display instead.
    override func constrainFrameRect(
        _ frameRect: NSRect,
        to screen: NSScreen?
    ) -> NSRect { frameRect }
}

extension NSWindow {
    /// Lets the content reach the top of the window, under its buttons.
    fileprivate func showOnlyWindowButtonsInShot() {
        styleMask.insert(.fullSizeContentView)
        titlebarAppearsTransparent = true
        titleVisibility = .hidden
    }
}

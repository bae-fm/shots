import AppKit
import ScreenCaptureKit
import SwiftUI

/// Renders a `ShotScene` into a deterministic 2x PNG. The view is hosted in a
/// window dressed by the app's look, laid out, settled, then captured at
/// a fixed pixel scale regardless of the host machine's display: a scene's
/// view alone from a window past the edge of every display into a manually
/// sized bitmap; a scene shown in its window through the window server,
/// which draws the toolbar's glass, from a window on the `ShotDisplay`. Each
/// window is a non-activating panel, and an alert a scene shows is a
/// non-activating panel too. A scene drawn in use settles first, then takes
/// a turn in the Mac's foreground (`ShotForeground`), makes its window key
/// without the app taking the focus, and settles and is captured during the
/// turn.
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

    /// `scene` captured in `look`; a component scene is drawn at its size in
    /// `boardSizes`, and a scene shown in its window on `display`. A scene
    /// drawn in use is captured during a turn of `foreground`. A scene that
    /// leaves a window up fails, whether or not it was captured.
    static func render(
        _ scene: ShotScene,
        in look: some ShotLook,
        boardSizes: ShotBoardSizes,
        on display: ShotDisplay?,
        foreground: some ShotForeground,
        clock: ContinuousClock = ContinuousClock()
    ) async throws -> Capture {
        let windowScene = try WindowScene(scene: scene, display: display)
        let outcome: Result<Capture, any Error>
        do {
            outcome = .success(
                try await draw(
                    scene,
                    in: look,
                    boardSizes: boardSizes,
                    windowScene: windowScene,
                    foreground: foreground,
                    clock: clock
                )
            )
        }
        catch {
            outcome = .failure(error)
        }
        let left = closeWindowsLeftUp()
        guard left.isEmpty else {
            let failure: (any Error)? =
                if case .failure(let error) = outcome { error }
                else { nil }
            throw ShotError.windowsLeftUp(scene.id, left, after: failure)
        }
        return try outcome.get()
    }

    /// `scene` captured in `look` from a window of its own, which is closed
    /// before this returns or throws.
    private static func draw(
        _ scene: ShotScene,
        in look: some ShotLook,
        boardSizes: ShotBoardSizes,
        windowScene: WindowScene?,
        foreground: some ShotForeground,
        clock: ContinuousClock
    ) async throws -> Capture {
        let stage = try scene.stage()
        let dressing = try look.dress(stage.view, framedAs: scene.frame)
        defer { dressing.undress() }
        let (window, captured) = try hostWindow(
            dressing.rootView.shotStill(),
            for: scene,
            size: try frameSize(of: scene, boardSizes: boardSizes),
            windowScene: windowScene
        )
        dressing.dress(window)
        window.isReleasedWhenClosed = false
        // Close the window however the render ends, a failure to place it
        // among them: the scene's view raises its alerts once it is in the
        // window, shown or not, and an alert left up is listed and captured
        // with every scene after it.
        defer {
            tearDown(window, overlays: dressing.overlays.map(\.panel))
            // The window server takes the windows off the screen as the
            // transaction commits, which the check for windows left up reads.
            CATransaction.flush()
        }
        if let windowScene {
            try place(window, on: windowScene.display, scene: scene)
        }
        // The window becomes key only during the scene's turn, and is gone
        // before the turn ends.
        window.orderFront(nil)

        func settleScene(by end: ContinuousClock.Instant) async throws {
            try await settle(
                scene: scene,
                host: captured,
                clock: clock,
                by: end,
                until: stage.isReady
            ) { host in
                let drawn = stage.isDrawn(host)
                if let windowScene {
                    try checkPlacement(
                        window,
                        on: windowScene.display,
                        scene: scene
                    )
                }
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
                windowScene: windowScene,
                dressing: dressing,
                by: end
            )
            guard windowScene == nil || clock.now < end else {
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
            guard let windowScene, clock.now < end else { throw change }
            try Task.checkCancellation()
            try place(
                window,
                on: windowScene.display,
                scene: scene,
                after: change
            )
            try await Wait.nextIdle(before: end, file: #filePath, line: #line)
        }

        let end = clock.now.advanced(by: HangGuard.sceneDuration)
        while true {
            do {
                try await settleScene(by: end)
                guard windowScene?.inactive != true else {
                    return try await captureScene(by: end)
                }
                return try await foreground.inTurn {
                    // The scene's windows go before the turn ends, so the
                    // key goes with them.
                    defer {
                        tearDown(
                            window,
                            overlays: dressing.overlays.map(\.panel)
                        )
                        CATransaction.flush()
                    }
                    // The turn's work has a limit of its own, from the start
                    // of the turn, which leaves out the wait for the turn.
                    let turnEnd = clock.now.advanced(by: HangGuard.duration)
                    while true {
                        do {
                            try await becomeKey(
                                window,
                                dressing: dressing,
                                scene: scene,
                                by: turnEnd
                            )
                            // The key window draws its controls, title bar
                            // and toolbar as active, which can move what
                            // they show.
                            try await settleScene(by: turnEnd)
                            return try await captureScene(by: turnEnd)
                        }
                        catch let change as WindowCapturePlacementChanged {
                            try await placeAgain(after: change, by: turnEnd)
                        }
                    }
                }
            }
            catch let change as WindowCapturePlacementChanged {
                try await placeAgain(after: change, by: end)
            }
        }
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

    /// The pixels of `host` and the elements below it, once settled.
    private static func capture(
        _ window: NSWindow,
        host: NSView,
        scene: ShotScene,
        windowScene: WindowScene?,
        dressing: any ShotDressing,
        by end: ContinuousClock.Instant
    ) async throws -> Capture {
        let pixels: Data
        if let windowScene {
            // The app shows the alerts a few run loop passes after AppKit
            // orders the window in, so the renderer waits for them before it
            // makes the top one key.
            let placement = placementRequirement(
                of: window,
                on: windowScene.display,
                scene: scene
            )
            let panels = try await shownPanels(
                of: dressing,
                requiring: placement,
                by: end
            )
            pixels = try await windowPNG(
                of: window,
                panels: panels,
                dressing: dressing,
                active: !windowScene.inactive,
                on: windowScene.display,
                scene: scene,
                requiring: placement,
                by: end
            )
        }
        else {
            // An AppKit control draws its key look, such as a focused field's
            // ring and its selection in the accent colour, only in a key
            // window.
            try await becomeKey(window, dressing: dressing, scene: scene)
            logFocus(of: window, scene: scene)
            ShotCaret.hide(in: [window])
            pixels = try png(of: host, size: host.bounds.size, scene: scene)
        }
        // Nothing awaits between the pixels and the tree, so both read the
        // same settled state.
        return Capture(
            png: pixels,
            elements: try ShotElementList.read(
                board: scene.id,
                window: window,
                overlays: dressing.overlays,
                size: host.bounds.size,
                scale: scale
            )
        )
    }

    /// The window `rootView` is shown in for `scene`, and the view the
    /// capture settles: the view alone in a borderless window, or for a
    /// scene shown in its window, the whole frame, title bar and toolbar
    /// included, the way the app's window controller hosts it.
    private static func hostWindow(
        _ rootView: some View,
        for scene: ShotScene,
        size: CGSize,
        windowScene: WindowScene?
    ) throws -> (NSWindow, NSView) {
        let bounds = NSRect(origin: .zero, size: size)
        if let windowScene {
            let hosting = NSHostingController(rootView: rootView)
            // A window with a hidden title bar has no toolbar either: its
            // content holds what a toolbar would.
            hosting.sceneBridgingOptions =
                windowScene.titleBar == .hidden ? [] : .toolbars
            // The window's size is the scene's, whatever the content asks for.
            hosting.sizingOptions = []
            // Made on the shot display, so AppKit sizes it against that
            // display rather than the Mac's own.
            let origin = try windowScene.display.visibleFrame().origin
            let window = shownWindow(for: scene, at: origin)
            if windowScene.titleBar == .hidden {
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
            window.title = windowScene.title
            guard let frame = window.contentView?.superview else {
                window.close()
                throw ShotError.noFrameView(scene.id)
            }
            return (window, frame)
        }
        let host = NSHostingView(rootView: rootView)
        // The size is the board's, whatever the content asks for: a scene
        // taller than its board would otherwise grow the host's window on
        // some runs and not on others.
        host.sizingOptions = []
        host.frame = bounds
        // The borderless panel sits past the edge of every display.
        let window = ShotPanel(
            contentRect: NSRect(origin: offscreenOrigin, size: size),
            style: .borderless
        )
        // Ordering a window in plays its zoom-in on a thread of its own,
        // paced by the display it is on; past every display there is
        // none, and the animation would never end.
        window.animationBehavior = .none
        window.contentView = host
        return (window, host)
    }

    /// The empty window of a scene shown in its window: a panel that does
    /// not activate the app.
    private static func shownWindow(
        for scene: ShotScene,
        at origin: NSPoint
    ) -> NSWindow {
        ShotPanel(
            contentRect: NSRect(origin: origin, size: scene.size),
            style: [.titled, .closable, .miniaturizable, .resizable]
        )
    }

    /// The size a scene is drawn at: a component's is its board's, which
    /// the view is proposed and the shot is cut to; any other scene's is its
    /// own.
    private static func frameSize(
        of scene: ShotScene,
        boardSizes: ShotBoardSizes
    ) throws -> CGSize {
        switch scene.frame {
        case .component: try boardSizes.size(of: scene.id)
        case .content, .window: scene.size
        }
    }

    /// A point past the right edge of every display, where a window shows
    /// on none of them.
    private static var offscreenOrigin: NSPoint {
        let right = NSScreen.screens.map(\.frame.maxX).max() ?? 0
        return NSPoint(x: right + 1_000, y: 0)
    }

    /// `host`'s pixels at `size` points and `scale`, over the window
    /// background, as PNG bytes.
    private static func png(
        of host: NSView,
        size: CGSize,
        scene: ShotScene
    ) throws -> Data {
        let bounds = NSRect(origin: .zero, size: size)
        guard
            let rep = NSBitmapImageRep(
                bitmapDataPlanes: nil,
                pixelsWide: Int(size.width) * scale,
                pixelsHigh: Int(size.height) * scale,
                bitsPerSample: 8,
                samplesPerPixel: 4,
                hasAlpha: true,
                isPlanar: false,
                colorSpaceName: .deviceRGB,
                bytesPerRow: 0,
                bitsPerPixel: 0
            )?
            .retagging(with: .sRGB)
        else {
            throw ShotError.bitmapAllocationFailed(scene.id)
        }
        // Point size on a 2x-pixel backing → cacheDisplay renders at 2x.
        rep.size = size
        host.cacheDisplay(in: bounds, to: rep)
        // The app draws the window's background under what the view leaves
        // unpainted; the capture alone would leave it transparent.
        let composed = try WindowBackdrop.composite(rep, of: host, size: size)

        guard let data = composed.representation(using: .png, properties: [:])
        else {
            throw ShotError.pngEncodingFailed(scene.id)
        }
        return data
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

@MainActor
private struct WindowScene {
    let display: ShotDisplay
    let title: String
    let titleBar: ShotFrame.TitleBar
    let inactive: Bool

    init?(scene: ShotScene, display: ShotDisplay?) throws {
        guard case .window(let title, let titleBar, let inactive) = scene.frame
        else {
            return nil
        }
        guard let display else {
            throw ShotDisplayError("No display lease exists for \(scene.id).")
        }
        self.display = display
        self.title = title
        self.titleBar = titleBar
        self.inactive = inactive
    }
}

/// The window of every scene. A panel that does not activate the app is key,
/// and draws its controls, title bar and toolbar as active, while another app
/// holds the focus: a window of an app that is not active is never key. A
/// borderless panel is never key unless it says it can be.
final class ShotPanel: NSPanel {
    override var canBecomeKey: Bool { true }
    override var canBecomeMain: Bool { true }

    /// Marks each sheet already hung from `sheetWindow` non-activating, as
    /// AppKit marks a sheet hung from a non-activating parent, so it can be
    /// key while another app holds the focus. A sheet whose content raises an
    /// alert as it appears hangs the alert before this panel begins the
    /// sheet, while the sheet is not yet non-activating. The mark has no
    /// effect once AppKit has begun the sheet over this panel.
    override func beginSheet(
        _ sheetWindow: NSWindow,
        completionHandler handler: (
            (NSApplication.ModalResponse) -> Void
        )? = nil
    ) {
        for hung in sheetWindow.hungSheets {
            hung.styleMask.insert(.nonactivatingPanel)
        }
        super.beginSheet(sheetWindow, completionHandler: handler)
    }

    /// A panel of `style` that does not activate the app and stays up while
    /// the app is not active.
    convenience init(contentRect: NSRect, style: NSWindow.StyleMask) {
        self.init(
            contentRect: contentRect,
            styleMask: style.union(.nonactivatingPanel),
            backing: .buffered,
            defer: false
        )
        // A panel hides when its app is not active, which this app never is.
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

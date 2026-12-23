import AppKit
import os

private let logger = ShotLog("ShotRenderer")

/// A scene's window the window server does not show. `capture` turns it into
/// `ShotError.windowNotDrawn` with the state the window server and the
/// displays hold, which only the main actor reads.
struct WindowNotDrawn: Error {
    let sceneId: String
    /// The frame of the window that is not shown; nil when the wait for the
    /// windows ran out and each one then read as shown.
    let frame: CGRect?
}

extension ShotRenderer {
    static func sizeWindow(_ window: NSWindow, for scene: ShotScene) {
        if case .window(_, .hidden, _) = scene.frame {
            // The content reaches under the title bar. Sizing the content
            // would add the title bar's height below it.
            window.setFrame(
                NSRect(origin: window.frame.origin, size: scene.contentSize),
                display: false
            )
        }
        else {
            window.setContentSize(scene.contentSize)
        }
    }

    private static func origin(in room: CGRect, height: CGFloat) -> NSPoint {
        NSPoint(x: room.minX, y: room.maxY - height)
    }

    /// The part of `screen` that `scene`'s window goes in: a window with a
    /// title bar stays below the menu bar, and a view's panel, which is above
    /// the menu bar, can take the whole screen.
    private static func room(for scene: ShotScene, on screen: NSScreen)
        -> CGRect
    {
        scene.frame.isWindow ? screen.visibleFrame : screen.frame
    }

    /// Put `window` wholly on `display`, at the top left of its room there:
    /// the screen capture takes only what is on a display, and would cut off
    /// or refuse a window past a display's edge, or a title bar under the
    /// menu bar.
    ///
    /// AppKit can shrink the window against another display during a
    /// display change. Restore the scene's size before checking the fit.
    static func place(
        _ window: NSWindow,
        on display: ShotDisplay,
        scene: ShotScene,
        after change: WindowCapturePlacementChanged? = nil
    ) throws {
        if let change { logger.info(change.description) }
        let screen = try display.screen()
        let room = room(for: scene, on: screen)
        if window.contentView?.frame.size != scene.contentSize {
            window.setFrameOrigin(room.origin)
            sizeWindow(window, for: scene)
        }
        logger.info(
            "The renderer is placing scene \(scene.id), window \(window.windowNumber) with frame \(window.frame), "
                + "on display \(display.id) with frame \(screen.frame) at \(screen.backingScaleFactor)x "
                + "in \(room)."
        )
        guard let shown = window.contentView?.frame.size else {
            throw ShotError.noContentView(scene.id)
        }
        guard
            shown == scene.contentSize,
            window.frame.width <= room.width,
            window.frame.height <= room.height
        else {
            throw ShotError.windowTooLarge(
                scene.id,
                content: scene.size,
                window: window.frame.size,
                shown: shown,
                room: room.size
            )
        }
        let target = origin(in: room, height: window.frame.height)
        if window.frame.origin != target { window.setFrameOrigin(target) }
    }

    private static func windowChanges(_ window: NSWindow) -> [Wait.Notice] {
        [
            Wait.Notice(NSWindow.didMoveNotification, of: window),
            Wait.Notice(NSWindow.didResizeNotification, of: window),
            Wait.Notice(NSWindow.didChangeScreenNotification, of: window),
        ]
    }

    /// Offscreen windows can lose their display link. A move must wake
    /// the wait independently of the frames the link would send.
    static func placementRequirement(
        of window: NSWindow,
        on display: ShotDisplay,
        scene: ShotScene
    ) -> Wait.Requirement {
        Wait.Requirement(
            notices: windowChanges(window) + [ShotDisplay.screenChanges]
        ) {
            try checkPlacement(window, on: display, scene: scene)
        }
    }

    /// A window can move between layout, the focus wait and the read of
    /// the accessibility tree. The pixels and the tree need the same frame.
    static func checkPlacement(
        _ window: NSWindow,
        on display: ShotDisplay,
        scene: ShotScene,
        capturedSize: CGSize? = nil,
        changedDuringCapture: Bool = false
    ) throws {
        let room = room(for: scene, on: try display.screen())
        let frame = window.frame
        guard
            !changedDuringCapture,
            window.contentView?.frame.size == scene.contentSize,
            capturedSize == nil || frame.size == capturedSize,
            frame.origin == origin(in: room, height: frame.height),
            room.contains(frame)
        else {
            throw WindowCapturePlacementChanged(
                sceneId: scene.id,
                placement: WindowCapturePlacement(window: frame, display: room)
            )
        }
    }

    /// Orders `scene`'s `window` in, with the key appearance
    /// (`KeyAppearance`) unless it is drawn `inactive`. The window becomes
    /// key only during a turn (`takeKeyFocus`).
    static func show(
        _ window: NSWindow,
        inactive: Bool,
        scene: ShotScene
    ) throws {
        window.orderFront(nil)
        guard !inactive else { return }
        try KeyAppearance.give(.key, to: window, from: [], scene: scene.id)
    }

    /// Closes each window still up once a scene's own window is closed, and
    /// returns what each was and which side shows it: the scene that left
    /// them fails. An alert raised before its view is in its window hangs from
    /// the key window, which a sheet left up would be, and every capture after
    /// it would draw the alert over that sheet.
    ///
    /// The window server takes a window off the screen on its own time, so
    /// this first waits, for `limit` at most, until it lists none of
    /// `takenDown`, the windows the scene took down, and no sheet's window.
    /// A window that AppKit calls visible is left up, and gets no wait. A
    /// wait that fails, such as at `limit` or when AppKit no longer lists
    /// `display`, leaves up the windows the server then lists, each with why
    /// the wait failed.
    static func closeWindowsLeftUp(
        takenDown: [CGWindowID: NSWindow],
        on display: ShotDisplay,
        server: some MacWindowServer,
        within limit: Duration,
        clock: ContinuousClock
    ) async -> [String] {
        // Read before the wait: the run loop turns during it, and a window
        // visible now is left up whatever a later turn does with it.
        let visibleAtOnce = NSApplication.shared.windows.filter(\.isVisible)
        // A sheet's presentation window can be gone from AppKit's view while
        // the window server still shows it. SwiftUI keeps the window once it
        // is down, so it counts only while one of the two shows it.
        var leaving = takenDown
        for sheet in NSApplication.shared.windows
        where sheet.isSheetPresentation && sheet.windowNumber > 0 {
            leaving[CGWindowID(sheet.windowNumber)] = sheet
        }
        leaving = leaving.filter { !visibleAtOnce.contains($0.value) }
        func isListed() -> Bool {
            leaving.keys.contains { server.mayShow($0) }
        }
        var failure: (any Error)?
        if isListed() {
            do {
                try await Wait.until(
                    atFramesOf: try display.screen(),
                    by: clock.now.advanced(by: limit)
                ) { !isListed() }
            }
            catch {
                failure = error
            }
        }
        let visible =
            visibleAtOnce
            + NSApplication.shared.windows.filter {
                $0.isVisible && !visibleAtOnce.contains($0)
            }
        var left = visible.map { ($0, "which AppKit calls visible") }
        // A wait that did not fail found the server's list clear: another read
        // that got no list from the server would deny that.
        if let failure {
            let seen =
                failure is Wait.TimedOut
                ? "which the window server still shows after \(limit)"
                : "which the window server still shows, and the wait for it "
                    + "to drop the window failed: \(failure)"
            left +=
                leaving
                .filter {
                    !visible.contains($0.value) && server.mayShow($0.key)
                }
                .sorted { $0.key < $1.key }
                .map { ($0.value, seen) }
        }
        return left.map { stray, seen in
            let described =
                "\(stray.className) \"\(stray.title)\" with frame "
                + "\(stray.frame), sheet of "
                + "\(stray.sheetParent?.title ?? "none"), \(seen)"
            if let parent = stray.sheetParent {
                parent.endSheet(stray)
            }
            stray.orderOut(nil)
            stray.close()
            return described
        }
    }

    /// Which view holds the keyboard in `window` when the scene is taken, and
    /// which windows are key and main then, so a field that draws focused
    /// and a frame that draws active or inactive are explained by the log.
    static func logFocus(of window: NSWindow, scene: ShotScene) {
        func named(_ window: NSWindow?) -> String {
            window.map { "\($0.className) \($0.windowNumber)" } ?? "none"
        }
        let app = NSApplication.shared
        logger.info(
            "scene \(scene.id) first responder \(String(describing: window.firstResponder)) key \(window.isKeyWindow) "
                + "main \(window.isMainWindow) drawn key \(KeyAppearance.shows(.key, window)) "
                + "drawn main \(KeyAppearance.shows(.main, window)); window \(named(window)), key window \(named(app.keyWindow)), "
                + "main window \(named(app.mainWindow)), app active \(app.isActive)"
        )
    }

    /// Wait for the window's top alert or layer, or the last sheet hung from
    /// that one, to draw as key and the window under it as main
    /// (`KeyAppearance`), giving each again whenever AppKit takes it away: AppKit and the
    /// window server draw controls, a title bar and a toolbar as inactive
    /// otherwise, which the app never shows in use. No window is
    /// made key or main here, so window tests on the same Mac keep the
    /// keyboard and their menus. Fails when the windows never draw so by
    /// `deadline`.
    static func drawInUse(
        _ window: NSWindow,
        dressing: any ShotDressing,
        scene: ShotScene,
        requiring placement: Wait.Requirement,
        by deadline: ContinuousClock.Instant
    ) async throws {
        let changes = KeyAppearance.changes.map { Wait.Notice($0, of: nil) }
        do {
            try await Wait.until(
                notices: changes,
                requiring: placement,
                by: deadline
            ) {
                let keyed = keyHolder(of: window, dressing: dressing)
                let windows = drawnInUse(window, dressing: dressing)
                try KeyAppearance.give(
                    .key,
                    to: keyed,
                    from: windows,
                    scene: scene.id
                )
                // AppKit keeps no main appearance on a window that draws as
                // key.
                try KeyAppearance.give(
                    .main,
                    to: keyed === window ? nil : window,
                    from: windows,
                    scene: scene.id
                )
                return isInUse(window, dressing: dressing)
            }
        }
        catch is Wait.TimedOut {
            logFocus(of: window, scene: scene)
            throw ShotError.windowNotInUse(scene.id)
        }
        // Draw the frame as active and hand it to the window server.
        window.displayIfNeeded()
        CATransaction.flush()
    }

    /// Whether a window of the scene draws in use only while it holds the
    /// Mac's key focus: AppKit draws a default button's accent only in the
    /// window that holds it, the window server draws a system alert's glass
    /// as inactive over a window that does not hold it, and macOS draws its
    /// AutoFill button under a focused secure field only while the app is
    /// active. The check reads `window`, the panels over it and every window
    /// hung from or over each, since an alert can hang from a panel before
    /// the dressing lists the panel.
    static func needsKeyFocus(
        _ window: NSWindow,
        dressing: any ShotDressing
    ) -> Bool {
        ([window] + dressing.overlays.map(\.panel))
            .flatMap(\.withWindowsOverIt)
            .contains { shown in
                shown.defaultButtonCell != nil
                    || (shown.firstResponder as? NSTextView)?.delegate
                        is NSSecureTextField
                    || shown.drawnWindows.first !== shown
            }
    }

    /// The app that gets the key focus back from this app once `front` was
    /// in front: `front`, unless there is none or it is this app or one of
    /// `refused`, and then Finder. A turn refuses the apps that host the
    /// app's tests, since a test host in front as a turn begins is left over
    /// from a turn that ended; outside a turn, a test host in front is in its
    /// own turn and gets the key focus back.
    static func keyFocusReturnApp(
        front: NSRunningApplication?,
        excluding refused: Set<String>
    ) -> NSRunningApplication? {
        if let front,
            front != NSRunningApplication.current,
            !refused.contains(front.bundleIdentifier ?? "")
        {
            return front
        }
        return finder
    }

    /// Finder, or nil when it does not run.
    static var finder: NSRunningApplication? {
        NSRunningApplication.runningApplications(
            withBundleIdentifier: "com.apple.finder"
        )
        .first
    }

    /// Makes the app inactive and returns once AppKit says it is: an active
    /// app holds the Mac's key focus, and AppKit makes a window it orders in
    /// key. macOS activates the app as it launches, a scene that needs the
    /// key focus activates it during its turn, and a scene's own code can
    /// activate it as it makes one of its windows key. The app hands the key
    /// focus to `returnApp`, so that macOS does not pick another app, which
    /// can be another test host. A nonactivating panel of the app that is
    /// key makes the app active while the app in front stays in front, and
    /// activating an app in front changes nothing, so the app then gives the
    /// key focus back to the app in front. Fails when the app is in front
    /// and `returnApp` is nil or cannot be activated, and when the app is
    /// still active by `deadline`, saying that it failed `handback`.
    static func leaveKeyFocus(
        _ handback: FocusHandback,
        returningTo returnApp: NSRunningApplication?,
        by deadline: ContinuousClock.Instant
    ) async throws {
        let app = NSApplication.shared
        do {
            try await Wait.until(
                notices: [
                    Wait.Notice(
                        NSApplication.didResignActiveNotification,
                        of: nil
                    )
                ],
                by: deadline
            ) {
                if app.isActive {
                    if NSWorkspace.shared.frontmostApplication != .current {
                        app.deactivate()
                    }
                    else {
                        guard let returnApp,
                            returnApp.activate(from: .current, options: [])
                        else {
                            throw ShotError.keyFocusNowhere(handback)
                        }
                    }
                }
                return !app.isActive
            }
        }
        catch is Wait.TimedOut {
            throw ShotError.keyFocusKept(handback)
        }
    }

    /// Activates the app and makes `window`'s key holder key, during a turn
    /// in the Mac's foreground, asking again whenever either is lost. Fails,
    /// naming the front app, when the key holder never becomes key by
    /// `deadline`.
    static func takeKeyFocus(
        _ window: NSWindow,
        dressing: any ShotDressing,
        scene: ShotScene,
        by deadline: ContinuousClock.Instant
    ) async throws {
        let changes = [
            NSWindow.didBecomeKeyNotification,
            NSWindow.didResignKeyNotification,
            NSApplication.didBecomeActiveNotification,
            NSApplication.didResignActiveNotification,
        ]
        .map { Wait.Notice($0, of: nil) }
        do {
            try await Wait.until(notices: changes, by: deadline) {
                let app = NSApplication.shared
                let keyed = keyHolder(of: window, dressing: dressing)
                if !app.isActive {
                    app.activate(ignoringOtherApps: true)
                }
                else if !keyed.isKeyWindow {
                    keyed.makeKeyAndOrderFront(nil)
                }
                return app.isActive && keyed.isKeyWindow
            }
        }
        catch is Wait.TimedOut {
            logFocus(of: window, scene: scene)
            throw ShotError.windowNotKey(scene.id, focus: .now())
        }
    }

    /// The window that draws as key while `window` is shown in use. An alert
    /// over the window draws as key, and the window as main under it: the
    /// buttons of an alert whose panel does not draw as key draw as
    /// inactive. A panel that takes no keyboard, such as a menu's, leaves the
    /// key with the window under it. A panel with a sheet hands the key to
    /// its sheet, and a sheet with a sheet to that one.
    private static func keyHolder(
        of window: NSWindow,
        dressing: any ShotDressing
    ) -> NSWindow {
        let top =
            dressing.overlays.last(where: \.takesKeyboard)?.panel ?? window
        return top.hungSheets.last ?? top
    }

    /// `window`, the panels over it and the sheets hung from each: the
    /// windows of a scene, which the key and main appearances move between.
    private static func drawnInUse(
        _ window: NSWindow,
        dressing: any ShotDressing
    ) -> [NSWindow] {
        ([window] + dressing.overlays.map(\.panel))
            .flatMap { [$0] + $0.hungSheets }
    }

    /// Whether the key holder alone draws as key and, under an alert, layer
    /// or sheet, `window` alone as main, as the app's front window in use.
    /// A window that holds the key itself may also be main, as it is when
    /// it holds the Mac's key focus during a turn, and no other window is.
    private static func isInUse(
        _ window: NSWindow,
        dressing: any ShotDressing
    ) -> Bool {
        let keyed = keyHolder(of: window, dressing: dressing)
        return drawnInUse(window, dressing: dressing)
            .allSatisfy {
                KeyAppearance.shows(.key, $0) == ($0 === keyed)
                    && ($0 === keyed && $0 === window
                        || KeyAppearance.shows(.main, $0) == ($0 === window))
            }
    }

    /// Hides the carets of `shown` and, for a scene drawn `active`, draws
    /// its key holder as key and `window` as main under it (`drawInUse`),
    /// and returns once the display has drawn that with neither lost
    /// meanwhile: AppKit can take an appearance away after it was given,
    /// such as while a sheet begins, and the window then draws inactive.
    static func drawFocus(
        of window: NSWindow,
        shown: [NSWindow],
        dressing: any ShotDressing,
        active: Bool,
        scene: ShotScene,
        requiring placement: Wait.Requirement,
        by end: ContinuousClock.Instant
    ) async throws {
        guard let view = window.contentView else {
            throw ShotError.noContentView(scene.id)
        }
        while true {
            if active {
                try await drawInUse(
                    window,
                    dressing: dressing,
                    scene: scene,
                    requiring: placement,
                    by: end
                )
            }
            try await hideCarets(
                in: shown,
                scene: scene,
                requiring: placement,
                by: end
            )
            // The window server shows what AppKit drew at the display's next
            // frame, which the second frame follows.
            try await Wait.frames(2, of: view, requiring: placement, by: end)
            if !active || isInUse(window, dressing: dressing) { return }
        }
    }

    /// The panels the app puts over `window`, once each is shown, as the
    /// app puts an alert up: a clear panel of its own over the window, which
    /// the window server holds apart from the window it sits on.
    static func shownPanels(
        of dressing: any ShotDressing,
        over window: NSWindow,
        requiring placement: Wait.Requirement,
        by end: ContinuousClock.Instant
    ) async throws -> [NSPanel] {
        // The app shows an alert when the alert's view appears, a few run
        // loop passes after AppKit orders the window in.
        // An alert is a panel, which hides while its app is not active, as
        // this app is but for the turns of the scenes that need the key
        // focus, so each is kept up.
        try await Wait.until(requiring: placement, by: end) {
            let panels = dressing.overlays.map(\.panel)
            for panel in panels {
                panel.hidesOnDeactivate = false
                // The app's level for its panel is below a view's panel.
                if panel.level.rawValue < window.level.rawValue {
                    panel.level = window.level
                }
                if !panel.isVisible { panel.orderFront(nil) }
            }
            return panels.allSatisfy { $0.isVisible }
        }
        return dressing.overlays.map(\.panel)
    }

    /// Wait for the window server to show each of `windows` on the screen,
    /// which it tells AppKit through each window's occlusion state: the
    /// window server lists a window it has not shown yet with an empty frame,
    /// and a capture sized from that frame is no picture of it.
    /// A window that a shown window drawn over it covers whole (`over`, the
    /// windows drawn over each window) is occluded by that window, as macOS
    /// marks it, and counts as shown.
    static func shownOnScreen(
        _ windows: [NSWindow],
        over: [ObjectIdentifier: [NSWindow]],
        scene: ShotScene,
        requiring placement: Wait.Requirement,
        by deadline: ContinuousClock.Instant
    ) async throws {
        let changes = windows.map {
            Wait.Notice(NSWindow.didChangeOcclusionStateNotification, of: $0)
        }
        func shown(_ window: NSWindow) -> Bool {
            window.occlusionState.contains(.visible)
                || (over[ObjectIdentifier(window)] ?? [])
                    .contains {
                        $0.occlusionState.contains(.visible)
                            && $0.frame.contains(window.frame)
                    }
        }
        do {
            try await Wait.until(
                notices: changes,
                requiring: placement,
                by: deadline
            ) {
                windows.allSatisfy(shown)
            }
        }
        catch is Wait.TimedOut {
            throw WindowNotDrawn(
                sceneId: scene.id,
                frame: windows.first { !shown($0) }?.frame
            )
        }
    }

    /// Returns once no overlay scroll bar of `windows` shows. AppKit shows one
    /// as a view scrolls, as a scene that scrolls itself does, and fades it
    /// once the scroll ends. A scroll bar of the legacy style never fades, so
    /// the wait leaves it out.
    static func scrollBarsFaded(
        in windows: [NSWindow],
        scene: ShotScene,
        requiring placement: Wait.Requirement,
        by end: ContinuousClock.Instant
    ) async throws {
        let layers = try windows.flatMap(\.overlayScrollBars)
            .flatMap { bar in
                guard let layer = bar.layer else {
                    throw ShotError.scrollBarWithoutLayer(scene.id)
                }
                return layer.sublayers ?? []
            }
        // The layers draw each bar's knob and the knob's track, and AppKit sets
        // their own opacity at each step of the fade. The scroll bar's view
        // stays opaque.
        let changes = layers.map { layer in
            Wait.Notice { fire in
                let observations = [
                    layer.observe(\.opacity) { _, _ in fire() },
                    layer.observe(\.isHidden) { _, _ in fire() },
                ]
                return Wait.Listener {
                    for observation in observations { observation.invalidate() }
                }
            }
        }
        do {
            try await Wait.until(
                notices: changes,
                requiring: placement,
                by: end
            ) {
                layers.allSatisfy { $0.isHidden || $0.opacity == 0 }
            }
        }
        catch is Wait.TimedOut {
            throw ShotError.sceneNeverSettled(
                scene.id,
                waitingFor: "its scroll bars to fade"
            )
        }
    }

    /// Hides the text carets of `windows` (`ShotCaret`), and returns once
    /// the display has drawn them hidden and at rest: the window server
    /// draws a commit at the display's next frame, and the second frame
    /// follows that drawing. AppKit slides a caret to its place as its field
    /// takes the focus, and shows it again as it moves, so the wait ends
    /// only when two frames left every caret hidden where it was.
    static func hideCarets(
        in windows: [NSWindow],
        scene: ShotScene,
        requiring placement: Wait.Requirement,
        by end: ContinuousClock.Instant
    ) async throws {
        guard let view = windows.first?.contentView else {
            throw ShotError.noContentView(scene.id)
        }
        var last = ShotCaret.hide(in: windows)
        while !last.frames.isEmpty {
            try await Wait.frames(2, of: view, requiring: placement, by: end)
            let now = ShotCaret.hide(in: windows)
            if !now.showed, now.frames == last.frames { return }
            last = now
        }
    }

    /// The pixels of `window` and its overlays once the window server shows
    /// them, `size` points from the window's top left. A window it does not
    /// show fails with what the window server and the displays hold then.
    static func windowPNG(
        of window: NSWindow,
        size pictured: CGSize,
        panels: [NSPanel],
        dressing: any ShotDressing,
        active: Bool,
        on display: ShotDisplay,
        scene: ShotScene,
        requiring placement: Wait.Requirement,
        by deadline: ContinuousClock.Instant
    ) async throws -> Data {
        try placement.check()
        let shown = drawnInUse(window, dressing: dressing)
        // What the window server draws the scene through, bottom to top: the
        // window, its sheets, and then each panel with its sheets.
        let layers = ([window] + panels)
            .flatMap { parent in
                [[parent]] + parent.hungSheets.map(\.drawnWindows)
            }
        let drawn = layers.flatMap { $0 }
        let end = HangGuard.end(by: deadline)
        func id(_ window: NSWindow) -> CGWindowID {
            CGWindowID(window.windowNumber)
        }
        do {
            // macOS marks a window that an opaque window drawn over it covers
            // whole as occluded.
            let over = Dictionary(
                layers.enumerated()
                    .flatMap {
                        index,
                        layer -> [(ObjectIdentifier, [NSWindow])] in
                        let higher = layers.dropFirst(index + 1).flatMap { $0 }
                        return layer.map { (ObjectIdentifier($0), higher) }
                    },
                uniquingKeysWith: { _, _ in
                    fatalError("a window is drawn at two places of a scene")
                }
            )
            try await shownOnScreen(
                drawn,
                over: over,
                scene: scene,
                requiring: placement,
                by: end
            )
            try await scrollBarsFaded(
                in: shown,
                scene: scene,
                requiring: placement,
                by: end
            )
            try await drawFocus(
                of: window,
                shown: shown,
                dressing: dressing,
                active: active,
                scene: scene,
                requiring: placement,
                by: end
            )
            logFocus(of: window, scene: scene)
            try placement.check()
            let above = drawn.dropFirst().map(id)
            let sceneID = scene.id
            return try await captureWhilePlaced(
                window,
                on: display,
                scene: scene
            ) { size in
                let backdrop = try ShotBackdrop(under: window, on: display)
                defer { backdrop.close() }
                let image = try await stillPicture(
                    sceneId: sceneID,
                    by: end
                ) { shade in
                    try await picture(
                        of: window,
                        above: above,
                        on: display,
                        over: shade,
                        of: backdrop,
                        scene: scene,
                        requiring: placement,
                        by: end
                    )
                }
                return try await Wait.result(by: deadline) {
                    try png(image, size: pictured, sceneId: sceneID)
                }
            }
        }
        catch let missing as WindowNotDrawn {
            throw ShotError.windowNotDrawn(
                missing.sceneId,
                missing.frame,
                .read(
                    windowIDs: shown.map { CGWindowID($0.windowNumber) },
                    on: display
                )
            )
        }
    }

    /// The crop stays fixed while the server draws. Keep a move even if
    /// the window comes back before the server returns a picture or tells
    /// us that it could not see the window.
    static func captureWhilePlaced(
        _ window: NSWindow,
        on display: ShotDisplay,
        scene: ShotScene,
        capture: @MainActor (CGSize) async throws -> Data
    ) async throws -> Data {
        let size = window.frame.size
        let moved = OSAllocatedUnfairLock(initialState: false)
        let listeners = windowChanges(window)
            .map { notice in
                notice.listen { moved.withLock { $0 = true } }
            }
        defer { for listener in listeners { listener.stop() } }
        let result: Result<Data, any Error>
        do {
            result = .success(try await capture(size))
        }
        catch is Wait.TimedOut {
            throw ShotError.sceneNeverSettled(
                scene.id,
                waitingFor: "the window server to show the scene over its "
                    + "backdrop and capture it"
            )
        }
        catch {
            // A move can leave the server without the window or its frame,
            // spread the windows over the whole backdrop, or make the pictures
            // differ. Other failures stand even if the window moved.
            switch error {
            case is WindowNotDrawn, ShotError.windowNotListed,
                ShotError.backdropCovered, ShotError.changedDuringCapture,
                ShotError.refusedTwice, ShotError.refusedOnce:
                result = .failure(error)
            default:
                throw error
            }
        }
        try checkPlacement(
            window,
            on: display,
            scene: scene,
            capturedSize: size,
            changedDuringCapture: moved.withLock { $0 }
        )
        return try result.get()
    }

    /// The picture of a scene that stands still, with the backdrop taken out
    /// (`ShotImage.cutOut`): `take` takes it over the black backdrop and over
    /// the white one, the one over white between two over black that are
    /// alike. macOS goes on changing an alert's glass and the top edge of the
    /// window under it for a second or more after both are up, can change
    /// them back, and tells the app of no end. So while the pictures over
    /// black differ, the scene is taken again, and so it is when `cutOut`
    /// refuses a pair, which a change under the picture over white makes it
    /// do. The refusal stands when the next picture over white is alike and
    /// the pictures over black still are: the window followed the backdrop
    /// there and back twice. When the time for `take` runs out at `end`,
    /// fails with what last sent the scene back: the pictures over one shade
    /// that differ, or the refused pair that no second pair confirmed.
    static func stillPicture(
        sceneId: String,
        by end: ContinuousClock.Instant,
        take: (ShotBackdrop.Shade) async throws -> CGImage
    ) async throws -> CGImage {
        func difference(
            _ first: CGImage,
            _ second: CGImage
        ) async throws -> ShotImage.Difference? {
            try await Wait.result(by: end) {
                try ShotImage.difference(first, second, sceneId: sceneId)
            }
        }
        var black = try await take(.black)
        /// Why the scene was last taken again: what it fails with if the
        /// time runs out.
        var failure: ShotError?
        /// The last pair that `cutOut` refused, while the pictures over
        /// black stay alike.
        var refused: ShotImage.Pair?
        do {
            while true {
                let before = black
                let white = try await take(.white)
                let after = try await take(.black)
                if let differing = try await difference(before, after) {
                    failure = .changedDuringCapture(sceneId, differing)
                    refused = nil
                }
                else {
                    let pair = ShotImage.Pair(
                        overBlack: after,
                        overWhite: white
                    )
                    do {
                        return try await Wait.result(by: end) {
                            try ShotImage.cutOut(
                                pair,
                                corner: ShotImage.cornerPoints * scale,
                                sceneId: sceneId
                            )
                        }
                    }
                    catch let refusal as ShotImage.Refusal {
                        if let refused {
                            guard
                                let differing = try await difference(
                                    refused.overWhite,
                                    white
                                )
                            else {
                                throw ShotError.refusedTwice(
                                    sceneId,
                                    refusal,
                                    first: refused,
                                    second: pair
                                )
                            }
                            failure = .changedDuringCapture(sceneId, differing)
                        }
                        else {
                            failure = .refusedOnce(sceneId, refusal, pair)
                        }
                        refused = pair
                    }
                }
                black = after
            }
        }
        catch let timedOut as Wait.TimedOut {
            guard let failure else { throw timedOut }
            throw failure
        }
    }

    /// `window` and the windows `above` it, over `backdrop` in `shade`. The
    /// window server can draw the backdrop later than the frame it is due at,
    /// so the picture is taken again at a later frame until it shows the
    /// shade beside the windows itself.
    private static func picture(
        of window: NSWindow,
        above: [CGWindowID],
        on display: ShotDisplay,
        over shade: ShotBackdrop.Shade,
        of backdrop: ShotBackdrop,
        scene: ShotScene,
        requiring placement: Wait.Requirement,
        by end: ContinuousClock.Instant
    ) async throws -> CGImage {
        guard let view = window.contentView else {
            throw ShotError.noContentView(scene.id)
        }
        let windowID = CGWindowID(window.windowNumber)
        let size = window.frame.size
        let displayID = display.id
        let sceneID = scene.id
        backdrop.draw(shade)
        while true {
            // The window server shows what AppKit drew at the display's next
            // frame, which the second frame follows.
            try await Wait.frames(2, of: view, requiring: placement, by: end)
            let image = try await Wait.result(by: end) {
                try await windowPicture(
                    windowID,
                    size: size,
                    above: above,
                    on: displayID,
                    over: shade.shown,
                    sceneId: sceneID
                )
            }
            if let image { return image }
            logger.info(
                "a picture of scene \(sceneID) did not show the \(shade) backdrop beside its windows"
            )
        }
    }

    /// The part of the screen under the window's frame, toolbar and title bar
    /// included, as the window server shows it: the window, its sheets and
    /// its overlays with their native shadows and rims, over what lies under
    /// the window; nil when the same capture does not show a backdrop with
    /// colours in `shades` beside the windows. The scene can paint each pixel
    /// of its own windows, so only the pixels beside all of them tell. The
    /// window server must already show every one of the windows on the screen.
    @concurrent
    nonisolated private static func windowPicture(
        _ windowID: CGWindowID,
        size: CGSize,
        above: [CGWindowID],
        on displayID: CGDirectDisplayID,
        over shades: ClosedRange<UInt8>,
        sceneId: String
    ) async throws -> CGImage? {
        func placement() throws -> WindowCapturePlacement {
            WindowCapturePlacement(
                window: try shownFrame(of: windowID, sceneId: sceneId),
                display: CGDisplayBounds(displayID)
            )
        }
        let over = try above.map { try shownFrame(of: $0, sceneId: sceneId) }
        let placed = try placement()
        guard placed.window.size == size, placed.display.contains(placed.window)
        else {
            throw WindowCapturePlacementChanged(
                sceneId: sceneId,
                placement: placed
            )
        }
        let windows = over.reduce(placed.window) { $0.union($1) }
        let strips = ShotBackdrop.strips(beside: windows, on: placed.display)
        guard !strips.isEmpty else {
            throw ShotError.backdropCovered(sceneId, windows)
        }
        let area = strips.reduce(placed.window) { $0.union($1) }
        let image = try await screenArea(area, sceneId: sceneId)
        try Task.checkCancellation()
        let current = try placement()
        guard current == placed else {
            throw WindowCapturePlacementChanged(
                sceneId: sceneId,
                placement: current
            )
        }
        let pixels = CGFloat(image.width) / area.width
        func part(_ frame: CGRect) throws -> CGImage {
            let part = frame.offsetBy(dx: -area.minX, dy: -area.minY)
                .applying(CGAffineTransform(scaleX: pixels, y: pixels))
            guard let cropped = image.cropping(to: part) else {
                throw ShotError.bitmapAllocationFailed(sceneId)
            }
            return cropped
        }
        for strip in strips {
            guard
                try ShotImage.isWhole(
                    part(strip),
                    in: shades,
                    sceneId: sceneId
                )
            else { return nil }
        }
        return try ShotImage.scaled(
            part(placed.window),
            width: Int(size.width) * scale,
            height: Int(size.height) * scale,
            sceneId: sceneId
        )
    }

    /// This app's windows in the part of the screen under `area`, in the
    /// window server's coordinates, as the server shows them, with their
    /// shadows and rims.
    ///
    /// macOS shows the person no prompt for a picture of windows that the app
    /// names and that are its own, and asks tccd, its permission service,
    /// about the app at the process's first picture alone. A capture of an
    /// area of the screen requests the screen recording permission, and macOS
    /// then prompts the person again for each new build of an app signed ad
    /// hoc. A ScreenCaptureKit capture through a content filter prompts
    /// nobody, but leaves out the windows' shadows and rims and asks tccd at
    /// each picture. tccd opens files for each question: the questions of a
    /// few test processes that take pictures side by side use up its file
    /// limit, and tccd then denies every process on the Mac what it asks for.
    @concurrent
    nonisolated private static func screenArea(
        _ area: CGRect,
        sceneId: String
    ) async throws -> CGImage {
        guard let windowListImage else { throw ShotError.noWindowListImage }
        guard
            let listed = CGWindowListCopyWindowInfo(
                [.optionOnScreenOnly],
                kCGNullWindowID
            ) as? [[String: Any]]
        else { throw ShotError.noPicture(sceneId) }
        // The function draws the windows in the order of its array, the front
        // one first, as the window server lists them. The array's values are
        // the window numbers themselves, not objects.
        var windows = ShotWindowState.ownWindowIDs(in: listed)
            .map { UnsafeRawPointer(bitPattern: UInt($0)) }
        guard
            let array = CFArrayCreate(nil, &windows, windows.count, nil),
            let image = windowListImage(area, array, [])
        else { throw ShotError.noPicture(sceneId) }
        return image.takeRetainedValue()
    }

    /// CoreGraphics' `CGWindowListCreateImageFromArray`, or nil when it
    /// exports none. The SDK marks the function obsolete as of macOS 15, so
    /// Swift code can reach it by its symbol but not by its name.
    nonisolated private static let windowListImage = LoadedFunction.named(
        "CGWindowListCreateImageFromArray",
        as: WindowListImage.self
    )

    private typealias WindowListImage =
        @convention(c) (CGRect, CFArray, CGWindowImageOption) ->
        Unmanaged<CGImage>?

    /// The top left `size` points of `image`, to the nearest pixel, as the
    /// bytes of a PNG.
    nonisolated static func png(
        _ image: CGImage,
        size: CGSize,
        sceneId: String
    ) throws -> Data {
        let pixels = CGRect(
            x: 0,
            y: 0,
            width: (size.width * CGFloat(scale)).rounded(),
            height: (size.height * CGFloat(scale)).rounded()
        )
        guard let cropped = image.cropping(to: pixels) else {
            throw ShotError.bitmapAllocationFailed(sceneId)
        }
        let rep = NSBitmapImageRep(cgImage: cropped)
        rep.size = size
        guard let data = rep.representation(using: .png, properties: [:])
        else {
            throw ShotError.pngEncodingFailed(sceneId)
        }
        return data
    }
}

private struct WindowCapturePlacement: Equatable {
    let window: CGRect
    let display: CGRect
}

struct WindowCapturePlacementChanged: Error, CustomStringConvertible {
    let sceneId: String
    fileprivate let placement: WindowCapturePlacement

    var description: String {
        "The window or display changed during capture of scene \(sceneId). "
            + "The window frame is \(placement.window) and the display area is \(placement.display)."
    }
}

/// The frame the window server shows window `id` at, in its coordinates.
/// Fails for a window that it does not list, or lists off the screen or with
/// an empty frame.
private func shownFrame(of id: CGWindowID, sceneId: String) throws -> CGRect {
    let listed =
        CGWindowListCopyWindowInfo([.optionIncludingWindow], id)
        as? [[String: Any]]
    guard let entry = listed?.first.flatMap(ShotWindowState.entry(from:))
    else { throw ShotError.windowNotListed(sceneId) }
    guard entry.onScreen, !entry.frame.isEmpty else {
        throw WindowNotDrawn(sceneId: sceneId, frame: entry.frame)
    }
    return entry.frame
}

extension NSWindow {
    /// The sheet hung from this window, the sheet hung from that one, and so
    /// on, the top one last.
    var hungSheets: [NSWindow] {
        guard let sheet = attachedSheet else { return [] }
        return [sheet] + sheet.hungSheets
    }

    /// This window, its child windows and its sheet, and those over each.
    var withWindowsOverIt: [NSWindow] {
        [self]
            + ((childWindows ?? []) + [attachedSheet].compactMap { $0 })
            .flatMap(\.withWindowsOverIt)
    }

    /// The windows the window server shows this one through: a system
    /// alert's sheet only through its glass windows, which draw its face and
    /// its shadow, and any other window itself.
    fileprivate var drawnWindows: [NSWindow] {
        let glass = (childWindows ?? [])
            .filter {
                $0.className.contains("GlassEffectWindow")
            }
        return glass.isEmpty ? [self] : glass
    }

    /// The window's scroll bars of the overlay style that are not hidden.
    fileprivate var overlayScrollBars: [NSScroller] {
        views(of: NSScroller.self)
            .filter {
                $0.scrollerStyle == .overlay && !$0.isHiddenOrHasHiddenAncestor
            }
    }

    /// SwiftUI's window for a sheet it presents.
    fileprivate var isSheetPresentation: Bool {
        className.contains("SheetPresentationWindow")
    }
}

import AppKit
import ScreenCaptureKit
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

/// A sheet whose shadow the capture lays, and the windows above the sheet,
/// which cover its shadow.
struct SheetShadow: Sendable {
    let sheet: CGWindowID
    let under: [CGWindowID]
}

extension ShotRenderer {
    static func sizeWindow(_ window: NSWindow, for scene: ShotScene) {
        if case .window(_, .hidden, _) = scene.frame {
            // The content reaches under the title bar. Sizing the content
            // would add the title bar's height below it.
            window.setFrame(
                NSRect(origin: window.frame.origin, size: scene.size),
                display: false
            )
        }
        else {
            window.setContentSize(scene.size)
        }
    }

    private static func origin(in room: CGRect, height: CGFloat) -> NSPoint {
        NSPoint(x: room.minX, y: room.maxY - height)
    }

    /// Put `window` wholly on `display`, at the top left of its free area:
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
        let room = screen.visibleFrame
        if window.contentView?.frame.size != scene.size {
            window.setFrameOrigin(room.origin)
            sizeWindow(window, for: scene)
        }
        logger.info(
            "The renderer is placing scene \(scene.id), window \(window.windowNumber) with frame \(window.frame), "
                + "on display \(display.id) with frame \(screen.frame) at \(screen.backingScaleFactor)x "
                + "and free area \(room)."
        )
        guard let shown = window.contentView?.frame.size else {
            throw ShotError.noContentView(scene.id)
        }
        guard
            shown == scene.size,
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
        let room = try display.visibleFrame()
        let frame = window.frame
        guard
            !changedDuringCapture,
            window.contentView?.frame.size == scene.size,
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

    /// Orders `window` in. The window is a non-activating panel, key and
    /// main without the app taking the focus from the app that holds it,
    /// unless it is drawn `inactive`, which leaves it neither.
    static func show(_ window: NSWindow, inactive: Bool) {
        if inactive {
            window.orderFront(nil)
        }
        else {
            window.makeKeyAndOrderFront(nil)
            window.makeMain()
        }
    }

    /// Closes each window still up once a scene's own window is closed, and
    /// returns what each was: the scene that left them fails. An alert raised
    /// before its view is in its window hangs from the key window, which a
    /// sheet left up would be, and every capture after it would draw the
    /// alert over that sheet.
    static func closeWindowsLeftUp() -> [String] {
        // A sheet's presentation window can be gone from AppKit's view while
        // the window server still shows it. SwiftUI keeps the window once it
        // is down, so it counts only while one of the two shows it.
        NSApplication.shared.windows
            .filter {
                $0.isVisible
                    || $0.isSheetPresentation && $0.mayBeOnScreen
            }
            .map { stray in
                let described =
                    "\(stray.className) \"\(stray.title)\" with frame "
                    + "\(stray.frame), sheet of "
                    + "\(stray.sheetParent?.title ?? "none")"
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
                + "main \(window.isMainWindow); window \(named(window)), key window \(named(app.keyWindow)), "
                + "main window \(named(app.mainWindow))"
        )
    }

    /// Wait for the window to be main, and for it, its top alert or layer,
    /// or the last sheet hung from that one, to be key, asking for each
    /// again whenever it is lost: AppKit and the window server draw
    /// controls, a title bar and a toolbar as inactive otherwise, which the
    /// app never shows in use. The window and the alert panels over it are
    /// non-activating panels, key while another app holds the focus.
    /// Fails, naming the front app, when the window never becomes key and
    /// main by `deadline`.
    static func becomeKey(
        _ window: NSWindow,
        dressing: any ShotDressing,
        scene: ShotScene,
        requiring placement: Wait.Requirement? = nil,
        by deadline: ContinuousClock.Instant? = nil
    ) async throws {
        let changes = [
            NSWindow.didBecomeKeyNotification,
            NSWindow.didResignKeyNotification,
            NSWindow.didBecomeMainNotification,
            NSWindow.didResignMainNotification,
            NSApplication.didBecomeActiveNotification,
            NSApplication.didResignActiveNotification,
        ]
        .map { Wait.Notice($0, of: nil) }
        do {
            try await Wait.until(
                notices: changes,
                requiring: placement,
                by: deadline
            ) {
                if isInUse(window, dressing: dressing) { return true }
                let keyed = keyHolder(of: window, dressing: dressing)
                // The key holder is keyed itself, never through the window:
                // keying a window with a sheet keys the sheet, and an alert
                // hung from the sheet takes the key back as the sheet
                // becomes key.
                if !keyed.isKeyWindow {
                    keyed.makeKeyAndOrderFront(nil)
                }
                else if !window.isMainWindow {
                    giveMain(to: window)
                }
                return false
            }
        }
        catch is Wait.TimedOut {
            logFocus(of: window, scene: scene)
            throw ShotError.windowNotKey(scene.id, focus: .now())
        }
        // Draw the frame as active and hand it to the window server.
        window.displayIfNeeded()
        CATransaction.flush()
    }

    /// Makes `window` main once its key holder is key. When another app
    /// takes the focus, AppKit takes main from the window. When the focus
    /// comes back to a sheet or a panel over the window, AppKit names the
    /// window the app's main window again but leaves it not main, and
    /// `makeMain` then changes nothing. A panel like the scene's window,
    /// which takes main for a moment and never shows, moves main off the
    /// window, so that `makeMain` moves it back.
    private static func giveMain(to window: NSWindow) {
        if NSApplication.shared.mainWindow === window {
            let standIn = ShotPanel(
                contentRect: NSRect(x: 0, y: 0, width: 1, height: 1),
                style: .borderless
            )
            standIn.isReleasedWhenClosed = false
            standIn.makeMain()
            window.makeMain()
            standIn.close()
        }
        else {
            window.makeMain()
        }
    }

    /// The window that holds the key while `window` is shown in use. An
    /// alert over the window holds the key, and the window draws as active
    /// under it: the buttons of an alert whose panel is not key draw as
    /// inactive. A panel with a sheet hands the key to its sheet, and a sheet
    /// with a sheet to that one.
    private static func keyHolder(
        of window: NSWindow,
        dressing: any ShotDressing
    ) -> NSWindow {
        let top = dressing.overlays.last?.panel ?? window
        return top.hungSheets.last ?? top
    }

    /// Whether `window` is main and its key holder is key, as the app's
    /// front window is in use.
    private static func isInUse(
        _ window: NSWindow,
        dressing: any ShotDressing
    ) -> Bool {
        keyHolder(of: window, dressing: dressing).isKeyWindow
            && window.isMainWindow
    }

    /// Hides the carets of `shown` and, for a scene drawn `active`, makes
    /// `window` main and its key holder key (`becomeKey`), and returns once
    /// the display has drawn that with neither lost meanwhile: AppKit can
    /// take main from the window after giving it, such as while the key moves
    /// to a panel over it, and the window then draws its frame inactive.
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
                try await becomeKey(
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

    /// The panels the app puts over the window, once each is shown, as the
    /// app puts an alert up: a clear panel of its own over the window, which
    /// the window server holds apart from the window it sits on.
    static func shownPanels(
        of dressing: any ShotDressing,
        requiring placement: Wait.Requirement,
        by end: ContinuousClock.Instant
    ) async throws -> [NSPanel] {
        // The app shows an alert when the alert's view appears, a few run
        // loop passes after AppKit orders the window in.
        // An alert is a panel, which hides while its app is not active, as
        // this app never is, so each is kept up.
        try await Wait.until(requiring: placement, by: end) {
            let panels = dressing.overlays.map(\.panel)
            for panel in panels {
                panel.hidesOnDeactivate = false
                if !panel.isVisible { panel.orderFront(nil) }
            }
            return panels.allSatisfy { $0.isVisible }
        }
        return dressing.overlays.map(\.panel)
    }

    /// Wait for the window server to show each of `windows` on the screen,
    /// which it tells AppKit through each window's occlusion state: the
    /// window server lists a window it has not shown yet with an empty frame,
    /// and ScreenCaptureKit refuses a capture sized from that frame.
    /// A sheet that a shown window drawn over it covers whole (`over`, the
    /// windows drawn over each sheet) is occluded by that window, as macOS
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
    /// them. A window it does not show fails with what the window server and
    /// the displays hold then.
    static func windowPNG(
        of window: NSWindow,
        panels: [NSPanel],
        dressing: any ShotDressing,
        active: Bool,
        on display: ShotDisplay,
        scene: ShotScene,
        requiring placement: Wait.Requirement,
        by deadline: ContinuousClock.Instant
    ) async throws -> Data {
        try placement.check()
        let overlays = dressing.overlays.map(\.panel)
        // Each sheet lies under the sheets hung from it and the overlays above
        // the window or overlay it hangs from: the window's sheets under every
        // overlay, an overlay's under the overlays above that one.
        let hung =
            sheets(hungFrom: window, under: overlays)
            + overlays.enumerated()
            .flatMap { index, panel in
                sheets(
                    hungFrom: panel,
                    under: Array(overlays.dropFirst(index + 1))
                )
            }
        let sheets = hung.map(\.sheet)
        let shown = [window] + sheets + overlays
        let drawn = sheets.flatMap(\.drawnWindows)
        let end = HangGuard.end(by: deadline)
        func id(_ window: NSWindow) -> CGWindowID {
            CGWindowID(window.windowNumber)
        }
        do {
            // macOS marks a sheet that a window drawn over it covers whole
            // as occluded.
            let over = Dictionary(
                hung.flatMap { entry in
                    entry.sheet.drawnWindows.map {
                        (ObjectIdentifier($0), entry.under)
                    }
                },
                uniquingKeysWith: { _, _ in
                    fatalError("a window is drawn under two sheets")
                }
            )
            let shadows =
                hung.filter {
                    $0.sheet.hasShadow && $0.sheet.glassWindows.isEmpty
                }
                .map {
                    SheetShadow(sheet: id($0.sheet), under: $0.under.map(id))
                }
            try await shownOnScreen(
                [window] + drawn + overlays,
                over: over,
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
            let windowID = id(window)
            let sheetIDs = drawn.map(id)
            let overlayIDs = panels.map(id)
            let displayID = display.id
            let sceneID = scene.id
            return try await captureWhilePlaced(
                window,
                on: display,
                scene: scene
            ) { size in
                try await Wait.result(by: deadline) {
                    try await windowPNG(
                        windowID,
                        size: size,
                        sheets: sheetIDs,
                        shadows: shadows,
                        overlays: overlayIDs,
                        on: displayID,
                        sceneId: sceneID
                    )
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
                waitingFor: "the window server to capture the scene"
            )
        }
        catch {
            // A move can leave the server without the window, its frame
            // or a valid crop. Other failures stand even if the window moved.
            switch error {
            case is WindowNotDrawn, ShotError.windowNotListed,
                ShotError.windowNotShared:
                result = .failure(error)
            case let stream as SCStreamError
            where stream.code == .invalidParameter:
                result = .failure(stream)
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

    /// The sheets hung from `parent`, each sheet hung from the one before it,
    /// each with the windows the window server draws over it: the sheets hung
    /// after it, as they are drawn, and `overlays`.
    private static func sheets(
        hungFrom parent: NSWindow,
        under overlays: [NSWindow]
    ) -> [(sheet: NSWindow, under: [NSWindow])] {
        let chain = parent.hungSheets
        return chain.enumerated()
            .map { index, sheet in
                (
                    sheet,
                    chain.dropFirst(index + 1).flatMap(\.drawnWindows)
                        + overlays
                )
            }
    }

    /// The window, its sheets, its overlays and theirs as the window server
    /// composes them on the screen, with the shadows of the sheets that cast
    /// one (`shadows`, laid by `ShotSheetShadow`), as PNG bytes: a window's
    /// toolbar draws its controls on glass,
    /// and sheets and alerts are windows of their own. The capture takes what
    /// the screen shows over the parent window's frame.
    /// The window server must already show every one of the windows
    /// on the screen, so it lists each with its frame. A process may capture
    /// its own windows without the screen recording permission.
    /// ScreenCaptureKit's results aren't `Sendable`, so the capture runs and
    /// encodes off the main actor and hands back only the PNG bytes.
    @concurrent
    nonisolated static func windowPNG(
        _ windowID: CGWindowID,
        size: CGSize,
        sheets: [CGWindowID],
        shadows: [SheetShadow],
        overlays: [CGWindowID],
        on displayID: CGDirectDisplayID,
        sceneId: String
    ) async throws -> Data {
        let content = try await SCShareableContent.currentProcess
        try Task.checkCancellation()
        let over = sheets + overlays
        let held = ([windowID] + over)
            .compactMap { id in
                content.windows.first { $0.windowID == id }
            }
        guard
            let parent = held.first(where: { $0.windowID == windowID }),
            held.count == over.count + 1
        else {
            throw ShotError.windowNotShared(sceneId)
        }
        guard held.allSatisfy({ !$0.frame.isEmpty && $0.isOnScreen }) else {
            throw WindowNotDrawn(sceneId: sceneId, frame: parent.frame)
        }
        guard
            let display = content.displays.first(where: {
                $0.displayID == displayID
            })
        else { throw ShotError.noScreen(sceneId) }
        // The filter identifies the display by ID. The crop uses the window
        // server's current geometry in that display's local coordinates.
        func placement() throws -> WindowCapturePlacement {
            guard let frame = serverFrame(of: windowID) else {
                throw ShotError.windowNotListed(sceneId)
            }
            guard !frame.isEmpty else {
                throw WindowNotDrawn(sceneId: sceneId, frame: frame)
            }
            return WindowCapturePlacement(
                window: frame,
                display: CGDisplayBounds(displayID)
            )
        }
        let placed = try placement()
        func checkUnchanged() throws {
            let current = try placement()
            guard current == placed else {
                throw WindowCapturePlacementChanged(
                    sceneId: sceneId,
                    placement: current
                )
            }
        }
        guard placed.window.size == size, placed.display.contains(placed.window)
        else {
            throw WindowCapturePlacementChanged(
                sceneId: sceneId,
                placement: placed
            )
        }
        let filter = SCContentFilter(display: display, including: held)
        let configuration = SCStreamConfiguration()
        configuration.sourceRect = placed.window.offsetBy(
            dx: -placed.display.minX,
            dy: -placed.display.minY
        )
        configuration.width = Int(placed.window.width) * scale
        configuration.height = Int(placed.window.height) * scale
        configuration.showsCursor = false
        let image: CGImage
        do {
            image = try await SCScreenshotManager.captureImage(
                contentFilter: filter,
                configuration: configuration
            )
        }
        catch let error as SCStreamError where error.code == .invalidParameter {
            // A move while ScreenCaptureKit reads the crop can invalidate
            // its source rectangle. A capture error at a stable frame stands.
            try checkUnchanged()
            throw error
        }
        try Task.checkCancellation()
        let scaled = try ShotImage.scaled(
            image,
            width: configuration.width,
            height: configuration.height,
            sceneId: sceneId
        )
        var shaded = scaled
        for shadow in shadows {
            guard
                let sheet = held.first(where: { $0.windowID == shadow.sheet })
            else { throw ShotError.windowNotShared(sceneId) }
            shaded = try await ShotSheetShadow.cast(
                by: sheet,
                under: held.filter { shadow.under.contains($0.windowID) },
                on: shaded,
                of: parent,
                sceneId: sceneId
            )
            try Task.checkCancellation()
        }
        let rep = NSBitmapImageRep(cgImage: shaded)
        rep.size = placed.window.size
        guard let data = rep.representation(using: .png, properties: [:])
        else {
            throw ShotError.pngEncodingFailed(sceneId)
        }
        try checkUnchanged()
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

/// The frame the window server shows window `id` at, in its coordinates,
/// which ScreenCaptureKit's are too; nil for a window it does not list.
private func serverFrame(of id: CGWindowID) -> CGRect? {
    let listed =
        CGWindowListCopyWindowInfo([.optionIncludingWindow], id)
        as? [[String: Any]]
    return listed?.first.flatMap(ShotWindowState.entry(from:))?.frame
}

extension NSWindow {
    /// The sheet hung from this window, the sheet hung from that one, and so
    /// on, the top one last.
    var hungSheets: [NSWindow] {
        guard let sheet = attachedSheet else { return [] }
        return [sheet] + sheet.hungSheets
    }

    /// The windows the window server shows this one through: a system
    /// alert's sheet only through its glass windows, which draw its face and
    /// its shadow, and any other window itself.
    fileprivate var drawnWindows: [NSWindow] {
        glassWindows.isEmpty ? [self] : glassWindows
    }

    /// The glass windows AppKit draws a system alert's sheet in. The window
    /// server lists the alert's own window as off the screen, and these as
    /// on it. Other windows have none.
    fileprivate var glassWindows: [NSWindow] {
        (childWindows ?? [])
            .filter {
                $0.className.contains("GlassEffectWindow")
            }
    }

    /// SwiftUI's window for a sheet it presents.
    fileprivate var isSheetPresentation: Bool {
        className.contains("SheetPresentationWindow")
    }

    /// Whether the window server shows the window on the screen, or gives no
    /// list that says it does not.
    fileprivate var mayBeOnScreen: Bool {
        // A window with no number was never given to the window server.
        guard windowNumber > 0 else { return false }
        guard
            let listed = CGWindowListCopyWindowInfo(
                [.optionIncludingWindow],
                CGWindowID(windowNumber)
            ) as? [[String: Any]]
        else { return true }
        // The window server leaves the key out for a window that is not on
        // the screen.
        return listed.contains {
            $0[kCGWindowIsOnscreen as String] as? Bool == true
        }
    }
}

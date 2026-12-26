import AppKit
import OSLog
import SwiftUI
import Testing

@testable import ShotHarness

/// A picture of one pixel in `gray`.
func flatPicture(gray: CGFloat) throws -> CGImage {
    let space = try #require(CGColorSpace(name: CGColorSpace.sRGB))
    let context = try #require(
        CGContext(
            data: nil,
            width: 1,
            height: 1,
            bitsPerComponent: 8,
            bytesPerRow: 0,
            space: space,
            bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
        )
    )
    context.setFillColor(CGColor(gray: gray, alpha: 1))
    context.fill(CGRect(x: 0, y: 0, width: 1, height: 1))
    return try #require(context.makeImage())
}

/// A picture of one pixel over each backdrop, in the grays `black` and `white`.
func flatPair(black: CGFloat, white: CGFloat) throws -> ShotImage.Pair {
    ShotImage.Pair(
        overBlack: try flatPicture(gray: black),
        overWhite: try flatPicture(gray: white)
    )
}

/// The picture of a scene whose pictures are `grays` in turn, and the
/// backdrops they were taken over. The capture's time runs out after the
/// last of them.
@MainActor
func stillPicture(
    grays: [CGFloat]
) async throws -> (CGImage, [ShotBackdrop.Shade]) {
    var taken: [ShotBackdrop.Shade] = []
    let image = try await ShotRenderer.stillPicture(
        sceneId: "a scene of flat pictures",
        by: ContinuousClock.now.advanced(by: HangGuard.duration)
    ) { shade in
        guard taken.count < grays.count else {
            throw Wait.TimedOut(file: #filePath, line: #line)
        }
        let gray = grays[taken.count]
        taken.append(shade)
        return try flatPicture(gray: gray)
    }
    return (image, taken)
}

/// A look that adds nothing to a scene's view or window.
struct PlainLook: ShotLook {
    func dress(_ view: AnyView, framedAs frame: ShotFrame) -> any ShotDressing {
        PlainDressing(rootView: view)
    }
}

struct PlainDressing: ShotDressing {
    let rootView: AnyView
    let overlays: [ShotOverlay] = []

    func dress(_ window: NSWindow) {}

    func undress() {}
}

/// A look whose windows let half of what lies under them through.
private struct SeeThroughLook: ShotLook {
    func dress(_ view: AnyView, framedAs frame: ShotFrame) -> any ShotDressing {
        SeeThroughDressing(rootView: view)
    }
}

private struct SeeThroughDressing: ShotDressing {
    let rootView: AnyView
    let overlays: [ShotOverlay] = []

    func dress(_ window: NSWindow) {
        window.isOpaque = false
        window.backgroundColor = NSColor(white: 1, alpha: 0.5)
    }

    func undress() {}
}

/// The words a test's field holds, which the test reads after its scene.
@MainActor
private final class FieldText {
    var text = ""
}

/// A plain field with no placeholder that takes the focus as it shows and
/// keeps its words in `words`. With no words, it draws only its text caret.
private struct FocusedField: View {
    let words: FieldText

    @FocusState
    private var focused: Bool

    var body: some View {
        TextField(
            "",
            text: Binding(get: { words.text }, set: { words.text = $0 })
        )
        .textFieldStyle(.plain)
        .focused($focused)
        .frame(width: 200)
        .onAppear { focused = true }
    }
}

/// A secure field that takes the focus as it shows.
private struct FocusedSecureField: View {
    @FocusState
    private var focused: Bool

    var body: some View {
        SecureField("", text: .constant(""))
            .focused($focused)
            .frame(width: 200)
            .onAppear { focused = true }
    }
}

/// The person's key press at a test's field, then F19 from a source of the
/// test's own: once F19 arrives, the window server has handed the app the
/// person's key before it. The test keeps F19 from the field.
@MainActor
private final class Typing {
    static let marker: CGKeyCode = 80
    private var sent = false
    var markerArrived = false
    var failure: (any Error)?

    func sendOnce() {
        guard !sent else { return }
        sent = true
        guard CGPreflightPostEventAccess() else {
            failure = PostingEventsDenied()
            return
        }
        do {
            try press(7, from: CGEventSource(stateID: .hidSystemState))
            try press(Self.marker, from: CGEventSource(stateID: .privateState))
        }
        catch { failure = error }
    }
}

/// macOS lets the process that runs the tests post no keyboard event: the
/// program that starts it needs Accessibility in Privacy & Security.
private struct PostingEventsDenied: Error, CustomStringConvertible {
    var description: String {
        "macOS lets this process post no keyboard event: give the program that runs the tests Accessibility in System Settings, Privacy & Security"
    }
}

/// Sends a press and release of `key` to this process through the window
/// server, as a keyboard's reach the app, stamped by `source`.
private func press(_ key: CGKeyCode, from source: CGEventSource?) throws {
    for down in [true, false] {
        try #require(
            CGEvent(keyboardEventSource: source, virtualKey: key, keyDown: down)
        )
        .postToPid(getpid())
    }
}

/// Whether a text view below `view` edits, as a focused field's editor does.
@MainActor
private func isEditing(in view: NSView) -> Bool {
    view is NSTextView && view.window?.firstResponder === view
        || view.subviews.contains { isEditing(in: $0) }
}

/// A view that raises a system alert as a sheet on its window once it is in
/// one.
private struct AlertRaising: NSViewRepresentable {
    let title: String

    final class Raiser: NSView {
        var title = ""
        override func viewDidMoveToWindow() {
            guard let window, window.attachedSheet == nil else { return }
            let alert = NSAlert()
            alert.messageText = title
            alert.addButton(withTitle: "OK")
            alert.window.animationBehavior = .none
            alert.beginSheetModal(for: window)
        }
    }

    func makeNSView(context: Context) -> Raiser {
        let view = Raiser()
        view.title = title
        return view
    }

    func updateNSView(_ view: Raiser, context: Context) {}
}

/// A panel an app hangs from a sheet over its window: a borderless child of
/// the sheet. One that takes the keyboard, such as an alert, takes the key
/// without making the app active, and takes it back whenever the sheet
/// becomes key, as an app keeps the keyboard on its alert. One that takes
/// none, such as a menu, shows and leaves the key alone.
@MainActor
private final class PanelOverSheet {
    private final class Panel: NSPanel {
        override var canBecomeKey: Bool { true }
    }

    /// The panel and, for one that takes the keyboard, what makes it key as
    /// the sheet becomes key, while the panel is up.
    private struct Raised {
        let panel: NSPanel
        let keepingKey: NSObjectProtocol?
    }

    private let words: String
    let takesKeyboard: Bool
    private var raised: Raised?

    var panel: NSPanel? { raised?.panel }

    init(words: String, takesKeyboard: Bool) {
        self.words = words
        self.takesKeyboard = takesKeyboard
    }

    /// Hangs the panel from `sheet`, and makes it key when it takes the
    /// keyboard.
    func raise(over sheet: NSWindow) {
        let panel = Panel(
            contentRect: NSRect(x: 0, y: 0, width: 200, height: 100),
            styleMask: [.borderless, .nonactivatingPanel],
            backing: .buffered,
            defer: false
        )
        panel.isReleasedWhenClosed = false
        panel.animationBehavior = .none
        panel.contentView = NSHostingView(rootView: Text(words))
        let keepingKey =
            takesKeyboard
            ? NotificationCenter.default.addObserver(
                forName: NSWindow.didBecomeKeyNotification,
                object: sheet,
                queue: .main
            ) { [weak panel] _ in
                MainActor.assumeIsolated {
                    if let panel, panel.isVisible { panel.makeKey() }
                }
            }
            : nil
        panel.setFrameOrigin(
            NSPoint(
                x: sheet.frame.midX - panel.frame.width / 2,
                y: sheet.frame.maxY - panel.frame.height
            )
        )
        sheet.addChildWindow(panel, ordered: .above)
        if takesKeyboard {
            panel.makeKeyAndOrderFront(nil)
        }
        else {
            panel.orderFront(nil)
        }
        raised = Raised(panel: panel, keepingKey: keepingKey)
    }

    /// Takes the panel down.
    func takeDown() {
        guard let raised else { return }
        if let keepingKey = raised.keepingKey {
            NotificationCenter.default.removeObserver(keepingKey)
        }
        raised.panel.parent?.removeChildWindow(raised.panel)
        raised.panel.orderOut(nil)
        raised.panel.close()
        self.raised = nil
    }
}

/// A look whose one overlay is a panel hung from a sheet.
private struct PanelOverSheetLook: ShotLook {
    let hung: PanelOverSheet

    func dress(_ view: AnyView, framedAs frame: ShotFrame) -> any ShotDressing {
        PanelOverSheetDressing(rootView: view, hung: hung)
    }
}

private struct PanelOverSheetDressing: ShotDressing {
    let rootView: AnyView
    let hung: PanelOverSheet

    var overlays: [ShotOverlay] {
        hung.panel.map {
            [
                ShotOverlay(
                    panel: $0,
                    reading: .last,
                    takesKeyboard: hung.takesKeyboard
                )
            ]
        } ?? []
    }

    func dress(_ window: NSWindow) {}

    func undress() { hung.takeDown() }
}

/// A look that puts one flat panel over a scene's window.
private struct CoverLook: ShotLook {
    let cover: Cover

    func dress(_ view: AnyView, framedAs frame: ShotFrame) -> any ShotDressing {
        CoverDressing(rootView: view, cover: cover)
    }
}

/// A flat panel over a scene's window, `inset` points in from each edge of
/// the window; a negative inset reaches past the edges.
@MainActor
private final class Cover {
    let panel: NSPanel
    private let inset: CGFloat

    init(_ color: NSColor, inset: CGFloat) {
        self.inset = inset
        panel = NSPanel(
            contentRect: .zero,
            styleMask: [.borderless, .nonactivatingPanel],
            backing: .buffered,
            defer: false
        )
        panel.isReleasedWhenClosed = false
        panel.animationBehavior = .none
        panel.hasShadow = false
        panel.isOpaque = false
        panel.backgroundColor = color
    }

    func raise(over window: NSWindow) {
        panel.setFrame(
            window.frame.insetBy(dx: inset, dy: inset),
            display: false
        )
        window.addChildWindow(panel, ordered: .above)
    }

    func takeDown() {
        panel.parent?.removeChildWindow(panel)
        panel.close()
    }
}

private struct CoverDressing: ShotDressing {
    let rootView: AnyView
    let cover: Cover

    var overlays: [ShotOverlay] {
        [ShotOverlay(panel: cover.panel, reading: .unlisted)]
    }

    func dress(_ window: NSWindow) { cover.raise(over: window) }

    func undress() { cover.takeDown() }
}

/// A JXA script that opens a window in the AppKit frame its arguments give,
/// at the normal level, and runs until it is killed.
private let otherAppsWindow = """
    ObjC.import("Cocoa");
    function run(argv) {
      var app = $.NSApplication.sharedApplication;
      app.setActivationPolicy($.NSApplicationActivationPolicyAccessory);
      var frame = argv.map(Number);
      var window = $.NSWindow.alloc.initWithContentRectStyleMaskBackingDefer(
        $.NSMakeRect(frame[0], frame[1], frame[2], frame[3]),
        0, $.NSBackingStoreBuffered, false);
      window.animationBehavior = $.NSWindowAnimationBehaviorNone;
      window.orderFrontRegardless;
      app.run;
    }
    """

/// A window of another process that opens where a scene's window is. A small
/// window of this process beside the scene's, at the normal level, is under it
/// too: the window server lists the other process's window before macOS marks
/// what that window covers, and the mark on the small one says it has.
@MainActor
private final class OtherApp {
    private let witness = NSWindow(
        contentRect: .zero,
        styleMask: [.borderless],
        backing: .buffered,
        defer: false
    )
    private let process = Process()
    private var covered = false

    init() {
        witness.isReleasedWhenClosed = false
        witness.animationBehavior = .none
    }

    /// Takes the next step towards covering `window`, and returns whether
    /// macOS has marked the small window beside it as occluded, which closes
    /// that window.
    func covers(_ window: NSWindow) -> Bool {
        if covered { return true }
        let beside = CGRect(
            x: window.frame.maxX + 40,
            y: window.frame.minY,
            width: 40,
            height: 40
        )
        if !witness.isVisible {
            witness.setFrame(beside, display: false)
            witness.orderFrontRegardless()
        }
        else if process.processIdentifier == 0 {
            guard witness.occlusionState.contains(.visible) else {
                return false
            }
            let frame = window.frame.union(beside).insetBy(dx: -20, dy: -20)
            process.executableURL = URL(fileURLWithPath: "/usr/bin/osascript")
            process.arguments =
                ["-l", "JavaScript", "-e", otherAppsWindow]
                + [frame.minX, frame.minY, frame.width, frame.height]
                .map { "\($0)" }
            do { try process.run() }
            catch {
                Issue.record(error, "osascript did not start")
                covered = true
            }
        }
        else if !witness.occlusionState.contains(.visible) {
            witness.close()
            covered = true
        }
        return covered
    }

    func end() {
        witness.close()
        guard process.isRunning else { return }
        process.terminate()
        process.waitUntilExit()
    }
}

/// Whether a sheet's window drew as the key window the last time the view
/// drew in it.
@MainActor
private final class DrawnKey {
    var last: Bool?
}

/// A view that records in `drawn` how its window looks each time it draws.
private struct KeyRecordingView: NSViewRepresentable {
    let drawn: DrawnKey

    final class Recorder: NSView {
        var drawn: DrawnKey?

        override func draw(_ dirtyRect: NSRect) {
            guard let window else { return }
            drawn?.last = KeyAppearance.shows(.key, window)
        }
    }

    func makeNSView(context: Context) -> Recorder {
        let view = Recorder()
        view.drawn = drawn
        return view
    }

    func updateNSView(_ view: Recorder, context: Context) {}
}

/// Whether the event a test posts after others has reached the app, which
/// handles the events it is posted in order.
@MainActor
@Observable
private final class EventArrival {
    var arrived = false
}

/// Posts an event of `type` and `subtype` for window `windowNumber` after the
/// events the app has yet to handle.
@MainActor
private func post(
    _ type: NSEvent.EventType,
    subtype: Int16,
    to windowNumber: Int
) throws {
    NSApplication.shared.postEvent(
        try #require(
            NSEvent.otherEvent(
                with: type,
                location: .zero,
                modifierFlags: [],
                timestamp: ProcessInfo.processInfo.systemUptime,
                windowNumber: windowNumber,
                context: nil,
                subtype: subtype,
                data1: 0,
                data2: 0
            )
        ),
        atStart: false
    )
}

/// A scene's activation of the app, which it asks for once.
@MainActor
private final class Activation {
    private var asked = false
    private var done = false

    /// Asks once for the app to activate, and returns whether it has
    /// activated since.
    func activateOnce() -> Bool {
        let app = NSApplication.shared
        if !asked {
            asked = true
            app.activate(ignoringOtherApps: true)
        }
        done = done || app.isActive
        return done
    }
}

/// Another app's taking of the Mac's key focus from a scene's alert, once,
/// after the alert is key in the scene's turn and before the capture.
@MainActor
private final class FocusTheft {
    private enum Progress {
        case waiting, asked, done
    }

    private var progress = Progress.waiting

    /// Whether `host`'s window shows its alert, and the theft is over when the
    /// alert was key.
    func isDrawn(in host: NSView) -> Bool {
        guard let alert = host.window?.attachedSheet else { return false }
        switch progress {
        case .waiting:
            guard alert.isKeyWindow else { return true }
            progress = .asked
            #expect(
                ShotRenderer.finder?.activate(from: .current, options: [])
                    == true
            )
            return false
        case .asked:
            guard !NSApplication.shared.isActive else { return false }
            progress = .done
            return true
        case .done:
            return true
        }
    }
}

/// The view a test's sheet holds, which the test keeps past the scene.
@MainActor
private final class HeldView {
    var view: NSView?
}

private struct HoldingView: NSViewRepresentable {
    let held: HeldView

    func makeNSView(context: Context) -> NSView {
        let view = NSView()
        held.view = view
        return view
    }

    func updateNSView(_ view: NSView, context: Context) {}
}

/// A square in the middle of a white field with a shadow below it, which
/// SwiftUI draws by itself, or rasterizes with its square first.
private struct ShadowedSquare: View {
    let rasterized: Bool

    var body: some View {
        ZStack {
            Color.white
            if rasterized {
                square.padding(80).drawingGroup()
            }
            else {
                square
            }
        }
    }

    private var square: some View {
        Color(.sRGB, white: 128.0 / 255)
            .frame(width: 80, height: 80)
            .shadow(color: .black, radius: 12, y: 30)
    }
}

/// What the harness does with a real window and a real display. The tests run
/// one at a time, since each reads the process's windows.
@MainActor
@Suite(.serialized)
struct ShotDisplayTests {
    /// An app that macOS keeps running.
    private var dock: NSRunningApplication {
        get throws {
            try #require(
                NSRunningApplication.runningApplications(
                    withBundleIdentifier: "com.apple.dock"
                )
                .first
            )
        }
    }

    @Test
    func aTurnsKeyFocusGoesBackToTheAppThatWasInFront() throws {
        let front = try dock
        #expect(
            ShotRenderer.keyFocusReturnApp(front: front, excluding: []) == front
        )
    }

    /// A front app that gets no key focus back.
    enum RefusedFront: CaseIterable {
        /// The Dock, which the test names as a test host.
        case testHost
        case thisApp
        case noApp
    }

    @Test(arguments: RefusedFront.allCases)
    func aTurnsKeyFocusNeverGoesBackToATestHostOrThisApp(
        refused: RefusedFront
    ) throws {
        let front: NSRunningApplication? =
            switch refused {
            case .testHost: try dock
            case .thisApp: .current
            case .noApp: nil
            }
        let finder = try #require(ShotRenderer.finder)
        #expect(
            ShotRenderer.keyFocusReturnApp(
                front: front,
                excluding: ["com.apple.dock"]
            ) == finder
        )
    }

    @Test(MacTurn())
    func handingTheKeyFocusBackLeavesTheAppInactive() async throws {
        let earlier = try #require(
            ShotRenderer.keyFocusReturnApp(
                front: NSWorkspace.shared.frontmostApplication,
                excluding: MacTurn.testHosts
            )
        )
        NSApplication.shared.activate(ignoringOtherApps: true)
        try await Wait.until(
            notices: [
                Wait.Notice(
                    NSApplication.didBecomeActiveNotification,
                    of: nil
                )
            ]
        ) {
            NSApplication.shared.isActive
        }
        try await ShotRenderer.leaveKeyFocus(
            .launch,
            returningTo: earlier,
            by: ContinuousClock.now.advanced(by: HangGuard.duration)
        )
        #expect(!NSApplication.shared.isActive)
    }

    init() async throws {
        try await TestApp.launch()
    }

    /// The window server lists a window of this process with its frame and
    /// layer, and `read` finds it by its number.
    @Test
    func readFindsTheWindowServersEntryForAWindowOfThisProcess() async throws {
        let display = try ShotDisplay.leased()
        let window = NSWindow(
            contentRect: NSRect(x: 0, y: 0, width: 120, height: 80),
            styleMask: [.borderless],
            backing: .buffered,
            defer: false
        )
        window.animationBehavior = .none
        window.isReleasedWhenClosed = false
        window.orderFront(nil)
        defer { window.close() }
        // The window server lists a window it has not shown yet with an empty
        // frame, which is the failure this state names.
        try await Wait.until(
            notices: [
                Wait.Notice(
                    NSWindow.didChangeOcclusionStateNotification,
                    of: window
                )
            ]
        ) {
            window.occlusionState.contains(.visible)
        }
        let number = CGWindowID(window.windowNumber)
        let state = ShotWindowState.read(
            windowIDs: [number, 0xFFFF_FFF0],
            on: display
        )
        guard case .read(let listings, _, _) = state.windows else {
            Issue.record("the window server gave no list: \(state)")
            return
        }
        let listed = try #require(listings.first?.entry)
        #expect(listed.id == number)
        #expect(
            listed.frame.size == CGSize(width: 120, height: 80),
            "\(listed)"
        )
        #expect(listings.last?.entry == nil)
        #expect(state.displays.contains { $0.id == display.id })
        #expect(state.holder.contains("leased to this process"))
    }

    /// A titled window lists its title before its content, as VoiceOver reads
    /// it and a board draws it, and leaves out the window's close, minimise
    /// and zoom buttons, which a board hides. The window sits past every
    /// display, so it takes no focus.
    @Test
    func listsATitledWindowsTitleFirstWithoutItsButtons() throws {
        let size = CGSize(width: 400, height: 200)
        let right = NSScreen.screens.map(\.frame.maxX).max() ?? 0
        let window = NSWindow(
            contentRect: NSRect(
                origin: NSPoint(x: right + 1_000, y: 0),
                size: size
            ),
            styleMask: [.titled, .closable, .miniaturizable, .resizable],
            backing: .buffered,
            defer: false
        )
        window.animationBehavior = .none
        window.isReleasedWhenClosed = false
        window.title = "Window Title"
        let body = NSTextField(labelWithString: "Body words")
        body.frame = NSRect(x: 20, y: 20, width: 200, height: 20)
        window.contentView?.addSubview(body)
        window.orderFront(nil)
        defer { window.close() }

        let list = try ShotElementList.read(
            board: "a titled window",
            window: window,
            overlays: [],
            size: size,
            scale: 2
        )
        let json = try #require(String(bytes: try list.json(), encoding: .utf8))
        #expect(
            list.elements.compactMap(\.label) == [
                "Window Title", "Body words",
            ],
            "\(json)"
        )
        #expect(!list.elements.contains { $0.role == "button" }, "\(json)")
        for (index, element) in list.elements.enumerated() {
            if let parent = element.parent {
                #expect(parent < index, "\(json)")
            }
        }
    }

    /// AppKit would shrink the window to fit the shot display; the render
    /// fails instead of capturing the scene narrower than it is.
    @Test
    func aWindowWiderThanTheShotDisplayFails() async throws {
        let display = try ShotDisplay.leased()
        await expectOversizedWindowToFail(on: display)
    }

    /// A scene whose window has a sheet over it leaves no window of its own
    /// up: the next scene's alert, raised before its view is in its window,
    /// would otherwise hang from the sheet left behind.
    @Test
    func aSceneWithASheetLeavesNoWindowUp() async throws {
        let display = try ShotDisplay.leased()
        let scene = sheetScene()
        let before = visibleWindows()
        let capture = try await render(scene, on: display)
        // The list holds the sheet's words, so the sheet was up.
        #expect(
            capture.elements.elements.contains { $0.label == "Sheet words" }
        )
        let left = NSApplication.shared.windows.filter {
            $0.isVisible && !before.contains($0.windowNumber)
        }
        #expect(left.isEmpty, "\(left.map { String(describing: $0.frame) })")
    }

    /// The window server takes a sheet off the screen on its own time, which
    /// on a busy Mac can be after AppKit took the sheet down: the scene
    /// passes once the server drops it.
    @Test
    func aSheetTheWindowServerDropsLateLeavesNoWindowUp() async throws {
        let display = try ShotDisplay.leased()
        let server = LateWindowServer(lateReads: 3)
        _ = try await render(
            sheetScene { server.sheet = CGWindowID($0.windowNumber) },
            on: display,
            windowServer: server
        )
        #expect(server.sheet != nil)
    }

    @Test
    func aSheetTheWindowServerNeverDropsFailsTheScene() async throws {
        let display = try ShotDisplay.leased()
        let server = LateWindowServer(lateReads: .max)
        let error = await #expect(throws: ShotError.self) {
            try await render(
                sheetScene { server.sheet = CGWindowID($0.windowNumber) },
                on: display,
                windowServer: server,
                // The server never drops the sheet, so the test waits this
                // out.
                windowsLeaveWithin: .milliseconds(100)
            )
        }
        guard case .windowsLeftUp(_, let windows, nil) = error else {
            Issue.record(
                "expected a window left up: \(String(describing: error))"
            )
            return
        }
        #expect(windows.count == 1, "\(windows)")
        #expect(
            windows.first?.contains("the window server still shows") == true,
            "\(windows)"
        )
    }

    /// A wait for the window server that a cancelled run ends fails the scene
    /// for the sheet the server still shows.
    @Test
    func aCancelledWaitForTheWindowServerFailsTheScene() async throws {
        let display = try ShotDisplay.leased()
        let server = LateWindowServer(lateReads: .max)
        let rendering = Task {
            _ = try await render(
                sheetScene { server.sheet = CGWindowID($0.windowNumber) },
                on: display,
                windowServer: server
            )
        }
        server.onSheetRead = { rendering.cancel() }
        let error = await #expect(throws: ShotError.self) {
            try await rendering.value
        }
        guard case .windowsLeftUp(_, let windows, nil) = error else {
            Issue.record(
                "expected a window left up: \(String(describing: error))"
            )
            return
        }
        #expect(windows.count == 1, "\(windows)")
        #expect(
            windows.first?.contains("CancellationError") == true,
            "\(windows)"
        )
    }

    /// A scene shown in its window with a sheet over it, which gives
    /// `withSheet` the sheet's window once it is up.
    private func sheetScene(
        withSheet: @escaping @MainActor (NSWindow) -> Void = { _ in }
    ) -> ShotScene {
        ShotScene(
            id: "a scene with a sheet",
            size: CGSize(width: 600, height: 400),
            frame: .window(title: "Shot")
        ) {
            ShotStage(
                Color.clear.sheet(isPresented: .constant(true)) {
                    Text("Sheet words").frame(width: 300, height: 120)
                },
                isDrawn: {
                    guard let sheet = $0.window?.attachedSheet else {
                        return false
                    }
                    withSheet(sheet)
                    return true
                }
            )
        }
    }

    /// A system alert's sheet, which the window server shows only through
    /// its glass windows, is captured over its window, and leaves no window
    /// up.
    @Test
    func aSceneWithASystemAlertCapturesIt() async throws {
        let display = try ShotDisplay.leased()
        let scene = ShotScene(
            id: "a scene with a system alert",
            size: CGSize(width: 600, height: 400),
            frame: .window(title: "Shot")
        ) {
            ShotStage(
                AlertRaising(title: "Alert words"),
                isDrawn: { $0.window?.attachedSheet != nil }
            )
        }
        let before = visibleWindows()
        let capture = try await render(scene, on: display)
        #expect(
            capture.elements.elements.contains { $0.label == "Alert words" }
        )
        let left = NSApplication.shared.windows.filter {
            $0.isVisible && !before.contains($0.windowNumber)
        }
        #expect(left.isEmpty, "\(left.map(\.className))")
    }

    /// A scene whose alert begins as its view enters the window makes
    /// AppKit move the window for the sheet; the window is on the shot
    /// display from the start, so no move takes it elsewhere.
    @Test
    func aSceneWhoseAlertBeginsAsItsViewEntersTheWindowStaysOnTheShotDisplay()
        async throws
    {
        let display = try ShotDisplay.leased()
        let room = try display.screen().visibleFrame
        let scene = ShotScene(
            id: "a scene whose alert begins at once",
            size: CGSize(width: 600, height: 400),
            frame: .window(title: "Shot")
        ) {
            ShotStage(
                AlertRaising(title: "Alert words"),
                isDrawn: { $0.window?.attachedSheet != nil }
            )
        }
        var frames: [NSRect] = []
        let observers = [
            NSWindow.didMoveNotification,
            NSWindow.willBeginSheetNotification,
        ]
        .map { name in
            NotificationCenter.default.addObserver(
                forName: name,
                object: nil,
                queue: .main
            ) { note in
                // Posted on the main queue.
                nonisolated(unsafe) let note = note
                MainActor.assumeIsolated {
                    if let window = note.object as? ShotPanel,
                        window.title == "Shot"
                    {
                        frames.append(window.frame)
                    }
                }
            }
        }
        defer { observers.forEach(NotificationCenter.default.removeObserver) }
        _ = try await render(scene, on: display)
        #expect(!frames.isEmpty)
        let outside = frames.filter { !room.contains($0) }
        #expect(outside.isEmpty, "\(outside), room \(room)")
    }

    /// A system alert hung from a sheet is shot over that sheet, key, as an
    /// alert on a window is.
    @Test
    func aSceneWithASystemAlertOverASheetCapturesIt() async throws {
        let display = try ShotDisplay.leased()
        let scene = ShotScene(
            id: "a scene with a system alert over a sheet",
            size: CGSize(width: 600, height: 400),
            frame: .window(title: "Shot")
        ) {
            ShotStage(
                Color.clear.sheet(isPresented: .constant(true)) {
                    AlertRaising(title: "Alert words")
                        .frame(width: 300, height: 120)
                },
                isDrawn: { $0.window?.attachedSheet?.attachedSheet != nil }
            )
        }
        let capture = try await render(scene, on: display)
        #expect(
            capture.elements.elements.contains { $0.label == "Alert words" }
        )
    }

    /// An alert hung from a sheet over the scene's window is shot key, over
    /// the window main, as the app's front window draws it in use, even
    /// when another app took the focus as the alert came up, which takes
    /// main from the window. Keying the window hands the key to its sheet,
    /// which hands it on to the alert, and leaves the window without main.
    @Test(MacTurn())
    func anAlertOverASheetIsShotKeyOverItsMainWindow() async throws {
        let display = try ShotDisplay.leased()
        let alert = PanelOverSheet(
            words: "Alert words",
            takesKeyboard: true
        )
        let scene = ShotScene(
            id: "an alert over a sheet",
            size: CGSize(width: 600, height: 400),
            frame: .window(title: "Shot")
        ) {
            ShotStage(
                Color.clear.sheet(isPresented: .constant(true)) {
                    Text("Sheet words").frame(width: 300, height: 120)
                },
                isDrawn: { host in
                    guard let sheet = host.window?.attachedSheet else {
                        return false
                    }
                    if alert.panel == nil {
                        alert.raise(over: sheet)
                        // Another app takes the focus as the alert comes up.
                        NSApplication.shared.deactivate()
                    }
                    return true
                }
            )
        }
        let capture = try await render(
            scene,
            in: PanelOverSheetLook(hung: alert),
            on: display
        )
        #expect(
            capture.elements.elements.contains { $0.label == "Alert words" }
        )
    }

    @Test
    func aSheetUnderAMenuThatTakesNoKeyboardIsShotKey() async throws {
        let display = try ShotDisplay.leased()
        let menu = PanelOverSheet(
            words: "Menu words",
            takesKeyboard: false
        )
        let drawn = DrawnKey()
        let scene = ShotScene(
            id: "a menu over a sheet",
            size: CGSize(width: 600, height: 400),
            frame: .window(title: "Shot")
        ) {
            ShotStage(
                Color.clear.sheet(isPresented: .constant(true)) {
                    KeyRecordingView(drawn: drawn)
                        .frame(width: 300, height: 120)
                },
                isDrawn: { host in
                    guard let sheet = host.window?.attachedSheet else {
                        return false
                    }
                    if menu.panel == nil { menu.raise(over: sheet) }
                    return true
                }
            )
        }
        _ = try await render(
            scene,
            in: PanelOverSheetLook(hung: menu),
            on: display
        )
        #expect(drawn.last == true)
    }

    /// A scene's own code can activate the app outside a turn, which brings
    /// the app in front and takes the Mac's key focus: the scene takes no
    /// turn and is captured once the app has handed the key focus back.
    @Test(MacTurn())
    func aSceneThatTakesTheKeyFocusIsShotWithTheFocusHandedBack() async throws {
        let display = try ShotDisplay.leased()
        let activation = Activation()
        let scene = ShotScene(
            id: "a scene that activates the app",
            size: CGSize(width: 400, height: 200),
            frame: .window(title: "Shot")
        ) {
            ShotStage(
                Color.clear,
                isDrawn: { _ in activation.activateOnce() }
            )
        }
        let turns = TurnCount()
        _ = try await ShotRenderer.render(
            scene,
            in: PlainLook(),
            boardSizes: ShotBoardSizes(""),
            on: display,
            foreground: CountedForeground(turns: turns)
        )
        #expect(turns.taken == 0)
        #expect(!NSApplication.shared.isActive)
    }

    /// Outside a turn, the app in front can be another test host in the
    /// middle of its own turn: a scene that activates the app hands the key
    /// focus back to that host.
    @Test(MacTurn())
    func aSceneThatTakesTheKeyFocusGivesItBackToATestHostInFront()
        async throws
    {
        let display = try ShotDisplay.leased()
        let front = try #require(NSWorkspace.shared.frontmostApplication)
        let activation = Activation()
        let scene = ShotScene(
            id: "a scene that activates the app over a test host",
            size: CGSize(width: 400, height: 200),
            frame: .window(title: "Shot")
        ) {
            ShotStage(
                Color.clear,
                isDrawn: { _ in activation.activateOnce() }
            )
        }
        _ = try await ShotRenderer.render(
            scene,
            in: PlainLook(),
            boardSizes: ShotBoardSizes(""),
            on: display,
            foreground: CountedForeground(
                turns: TurnCount(),
                testHostBundleIdentifiers: [front.bundleIdentifier ?? ""]
            )
        )
        #expect(NSWorkspace.shared.frontmostApplication == front)
    }

    /// An app's alert makes its panel key as it comes up, which makes the
    /// app active while the app in front stays in front: the scene takes no
    /// turn, and the key focus goes back to the app in front.
    @Test(MacTurn())
    func aSceneWhoseAlertTakesTheKeyFocusGivesItBackToTheAppInFront()
        async throws
    {
        let display = try ShotDisplay.leased()
        let front = try #require(NSWorkspace.shared.frontmostApplication)
        let alert = PanelOverSheet(
            words: "Alert words",
            takesKeyboard: true
        )
        let scene = ShotScene(
            id: "an alert that takes the key focus",
            size: CGSize(width: 600, height: 400),
            frame: .window(title: "Shot")
        ) {
            ShotStage(
                Color.clear.sheet(isPresented: .constant(true)) {
                    Text("Sheet words").frame(width: 300, height: 120)
                },
                isDrawn: { host in
                    guard let sheet = host.window?.attachedSheet else {
                        return false
                    }
                    if alert.panel == nil { alert.raise(over: sheet) }
                    return true
                }
            )
        }
        let turns = TurnCount()
        _ = try await ShotRenderer.render(
            scene,
            in: PanelOverSheetLook(hung: alert),
            boardSizes: ShotBoardSizes(""),
            on: display,
            foreground: CountedForeground(turns: turns)
        )
        #expect(turns.taken == 0)
        #expect(NSWorkspace.shared.frontmostApplication == front)
    }

    /// The window server sends the AppKit-defined event of subtype 23 to a
    /// window that AppKit draws as main while the app is not active, as
    /// when another app's turn in the Mac's foreground ends, and AppKit
    /// would take the window's main look as it handles the event: a window
    /// the harness draws as main keeps that look.
    @Test
    func aWindowDrawnAsMainKeepsItsLookThroughTheWindowServersMainChange()
        async throws
    {
        try await ShotRenderer.leaveKeyFocus(
            .launch,
            returningTo: ShotRenderer.finder,
            by: ContinuousClock.now.advanced(by: HangGuard.duration)
        )
        let window = NSWindow(
            contentRect: try ShotDisplay.leased().screen().visibleFrame
                .insetBy(dx: 400, dy: 300),
            styleMask: [.titled, .closable, .miniaturizable, .resizable],
            backing: .buffered,
            defer: false
        )
        window.animationBehavior = .none
        window.isReleasedWhenClosed = false
        window.orderFront(nil)
        defer { window.close() }
        let keyLoss = try KeyLossDrop()
        defer { keyLoss.stop() }
        try KeyAppearance.give(.main, to: window, from: [], scene: "test")
        let arrival = EventArrival()
        let marker = try EventDrop(
            matching: .applicationDefined,
            to: "mark that AppKit handled the events posted before it",
            drops: { _ in
                MainActor.assumeIsolated { arrival.arrived = true }
                return true
            }
        )
        defer { marker.stop() }
        try post(.appKitDefined, subtype: 23, to: window.windowNumber)
        try post(.applicationDefined, subtype: 0, to: window.windowNumber)
        try await Wait.until { arrival.arrived }
        #expect(KeyAppearance.shows(.main, window))
    }

    /// A sheet's content leaves its window as the scene is torn down: work
    /// the content queued, such as a pop-up it raises over its own window,
    /// would otherwise bring the closed sheet back up over a later scene.
    @Test
    func aTornDownSheetHoldsNoneOfItsContent() async throws {
        let display = try ShotDisplay.leased()
        let held = HeldView()
        let scene = ShotScene(
            id: "a scene whose sheet holds a view",
            size: CGSize(width: 600, height: 400),
            frame: .window(title: "Shot")
        ) {
            ShotStage(
                Color.clear.sheet(isPresented: .constant(true)) {
                    HoldingView(held: held).frame(width: 300, height: 120)
                },
                isDrawn: { _ in held.view?.window != nil }
            )
        }
        _ = try await render(scene, on: display)
        let view = try #require(held.view)
        #expect(view.window == nil, "\(String(describing: view.window))")
    }

    /// The shadow darkens the flat background beyond the sheet's rim.
    @Test
    func aSheetCastsAShadowOnItsWindow() async throws {
        let display = try ShotDisplay.leased()
        let behind = Color(.sRGB, white: 128.0 / 255)
        let face = Color(.sRGB, white: 200.0 / 255)
        let scene = ShotScene(
            id: "a sheet over a flat window",
            size: CGSize(width: 600, height: 400),
            frame: .window(title: "Shot", titleBar: .hidden)
        ) {
            ShotStage(
                behind.ignoresSafeArea()
                    .sheet(isPresented: .constant(true)) {
                        face.frame(width: 300, height: 160)
                    },
                isDrawn: { $0.window?.attachedSheet != nil }
            )
        }
        let capture = try await render(scene, on: display)
        let image = try #require(NSBitmapImageRep(data: capture.png))
        let row = image.pixelsHigh / 2
        func gray(_ x: Int) -> Int {
            var pixel = [Int](repeating: 0, count: 4)
            image.getPixel(&pixel, atX: x, y: row)
            return pixel[0]
        }

        // The 300 pt sheet is centred in the 600 pt window. Sample
        // 8 pt outside it, clear of the one-pixel edge on either side.
        let width = image.pixelsWide
        let outside = width / 4 - 8 * ShotRenderer.scale
        let background = gray(width / 8)
        #expect(gray(width / 2) > background)
        #expect(gray(outside) < background - 3)
        #expect(gray(width - 1 - outside) < background - 3)
    }

    /// A window's picture is clear outside its rounded corners but for its
    /// shadow, whatever lies under the window on the display.
    @Test
    func aWindowsPictureIsClearOutsideItsCorners() async throws {
        let display = try ShotDisplay.leased()
        let scene = ShotScene(
            id: "a window with rounded corners",
            size: CGSize(width: 600, height: 400),
            frame: .window(title: "Shot")
        ) {
            ShotStage(Color.clear)
        }
        let capture = try await render(scene, on: display)
        let image = try #require(NSBitmapImageRep(data: capture.png))
        let right = image.pixelsWide - 1
        let bottom = image.pixelsHigh - 1
        for (x, y) in [(0, 0), (right, 0), (0, bottom), (right, bottom)] {
            let corner = try #require(image.colorAt(x: x, y: y))
            #expect(corner.alphaComponent < 0.5, "\(x), \(y): \(corner)")
        }
        let middle = try #require(image.colorAt(x: right / 2, y: bottom / 2))
        #expect(middle.alphaComponent == 1)
    }

    /// The window server can show the backdrop of the picture before at a
    /// scene's window. Such a picture is taken again, so the window's corners
    /// are clear although each picture the server gives is one picture late.
    @Test
    func aPictureThatShowsTheBackdropBeforeIsTakenAgain() async throws {
        let scene = ShotScene(
            id: "a window whose pictures come late",
            size: CGSize(width: 400, height: 300),
            frame: .window(title: "Shot", titleBar: .hidden)
        ) {
            ShotStage(Color.clear)
        }
        let capture = try await render(
            scene,
            on: try ShotDisplay.leased(),
            windowServer: LatePictures()
        )
        let image = try #require(NSBitmapImageRep(data: capture.png))
        let corner = try #require(image.colorAt(x: 0, y: 0))
        #expect(corner.alphaComponent < 0.5, "\(corner)")
    }

    /// A window that lets its backdrop through its face shows another backdrop
    /// in each of the two pictures, and is refused.
    @Test
    func aSeeThroughWindowIsRefused() async throws {
        let scene = ShotScene(
            id: "a see-through window",
            size: CGSize(width: 400, height: 300),
            frame: .window(title: "Shot", titleBar: .hidden)
        ) {
            ShotStage(Color.clear)
        }
        do {
            _ = try await render(
                scene,
                in: SeeThroughLook(),
                on: try ShotDisplay.leased()
            )
            Issue.record("the scene was captured")
        }
        catch ShotError.refusedTwice(_, .showsThrough, _, _) {}
    }

    /// The window server rounds the colours of the pixels on a window's
    /// curves apart by an amount that depends on the window's colour and
    /// height: a window that stands still is shot whatever they are.
    @Test(
        arguments: [
            (Color(.sRGB, red: 0.075, green: 0.075, blue: 0.09), 280.0),
            (Color(.sRGB, red: 0.8, green: 0.1, blue: 0.3), 320.0),
            (Color(.sRGB, red: 0.9, green: 0.95, blue: 1), 380.0),
        ] as [(Color, Double)]
    )
    func aStillWindowIsShotWhateverItsColourAndHeight(
        color: Color,
        height: Double
    ) async throws {
        let display = try ShotDisplay.leased()
        let scene = ShotScene(
            id: "a still window",
            size: CGSize(width: 874, height: height),
            frame: .window(title: "Shot", titleBar: .hidden)
        ) {
            ShotStage(color)
        }
        let capture = try await render(scene, on: display)
        let image = try #require(NSBitmapImageRep(data: capture.png))
        #expect(image.pixelsHigh == Int(height) * ShotRenderer.scale)
    }

    /// A scene that changes between its first two pictures over black is taken
    /// again, and its picture is the one from when it stood still.
    @Test
    func aSceneThatChangesIsTakenAgainOnceItStandsStill() async throws {
        let (image, taken) = try await stillPicture(
            grays: [0.1, 0.2, 0.3, 0.3, 0.3]
        )
        #expect(taken == [.black, .white, .black, .white, .black])
        #expect(try isGray(image, 0.3))
    }

    /// A change that only a picture over white shows is no backdrop showing
    /// through: the scene is taken again, and the second pair of pictures is
    /// alike.
    @Test
    func aSceneThatChangesUnderItsWhitePictureIsTakenAgain() async throws {
        let (image, taken) = try await stillPicture(
            grays: [0.1, 0.2, 0.1, 0.1, 0.1]
        )
        #expect(taken == [.black, .white, .black, .white, .black])
        #expect(try isGray(image, 0.1))
    }

    /// A window whose face differs over the two backdrops, and does so again,
    /// shows its backdrop.
    @Test
    func aSceneThatShowsItsBackdropTwiceFails() async throws {
        do {
            _ = try await stillPicture(grays: [0.1, 0.2, 0.1, 0.2, 0.1])
            Issue.record("the scene was captured")
        }
        catch ShotError.refusedTwice(_, .showsThrough(let difference), _, _) {
            guard case .pixels(let count, let bounds, _) = difference else {
                Issue.record("\(difference)")
                return
            }
            #expect(count == 1)
            #expect(bounds == CGRect(x: 0, y: 0, width: 1, height: 1))
        }
    }

    /// Two pictures over white that differ from each other are a change, not
    /// a window that shows its backdrop.
    @Test
    func aSceneThatKeepsChangingUnderItsWhitePicturesIsTakenAgain()
        async throws
    {
        let (image, taken) = try await stillPicture(
            grays: [0.1, 0.2, 0.1, 0.3, 0.1, 0.1, 0.1]
        )
        #expect(
            taken == [.black, .white, .black, .white, .black, .white, .black]
        )
        #expect(try isGray(image, 0.1))
    }

    /// Time that runs out after a pair of pictures was refused, before a
    /// second one, fails with that pair, not with an earlier change.
    @Test(arguments: [[0.1, 0.2, 0.1], [0.1, 0.2, 0.3, 0.2, 0.3]])
    func aSceneThatRunsOutOfTimeAfterARefusedPairSaysSo(
        grays: [CGFloat]
    ) async throws {
        do {
            _ = try await stillPicture(grays: grays)
            Issue.record("the scene was captured")
        }
        catch ShotError.refusedOnce(_, .showsThrough, _) {}
    }

    private func isGray(_ image: CGImage, _ gray: CGFloat) throws -> Bool {
        try ShotImage.difference(
            image,
            flatPicture(gray: gray),
            sceneId: "a scene of flat pictures"
        ) == nil
    }

    /// A scene whose pictures over one shade differ until the capture's time
    /// runs out fails, whatever its last pictures are.
    @Test
    func aSceneThatNeverStandsStillFails() async throws {
        let end = ContinuousClock.now.advanced(by: HangGuard.duration)
        var taken: [ShotBackdrop.Shade] = []
        do {
            _ = try await ShotRenderer.stillPicture(
                sceneId: "a scene that never stands still",
                by: end
            ) { shade in
                guard taken.count < 5 else {
                    throw Wait.TimedOut(file: #filePath, line: #line)
                }
                taken.append(shade)
                return try flatPicture(gray: CGFloat(taken.count) / 10)
            }
            Issue.record("the scene was captured")
        }
        catch ShotError.changedDuringCapture {}
        #expect(taken == [.black, .white, .black, .white, .black])
    }

    /// A component's shot draws a SwiftUI shadow as a window's shot does,
    /// as far below its face and as wide.
    @Test(arguments: [false, true])
    func aComponentsShadowReachesAsFarAsAWindows(rasterized: Bool)
        async throws
    {
        let display = try ShotDisplay.leased()
        let size = CGSize(width: 400, height: 300)
        /// The grey levels down the middle of the square's shot, from above
        /// the square to past its shadow.
        func levels(_ frame: ShotFrame) async throws -> [Int] {
            let scene = ShotScene(
                id: "a shadowed square",
                size: size,
                frame: frame
            ) {
                ShotStage(
                    ShadowedSquare(rasterized: rasterized).ignoresSafeArea()
                )
            }
            let capture = try await ShotRenderer.render(
                scene,
                in: PlainLook(),
                boardSizes: ShotBoardSizes("a shadowed square@400x300"),
                on: display,
                foreground: SharedForeground()
            )
            let image = try #require(NSBitmapImageRep(data: capture.png))
            return stride(from: 40, to: 280, by: 5)
                .map { y in
                    var pixel = [Int](repeating: 0, count: 4)
                    image.getPixel(
                        &pixel,
                        atX: image.pixelsWide / 2,
                        y: y * ShotRenderer.scale
                    )
                    return pixel[0]
                }
        }
        let window = try await levels(
            .window(title: "Shot", titleBar: .hidden)
        )
        let component = try await levels(.component)
        // The shadow shows under the square, which ends 190 pt down.
        #expect(window[(200 - 40) / 5] < 200, "\(window)")
        let furthest = zip(window, component).map { abs($0 - $1) }.max() ?? 0
        #expect(furthest <= 3, "window \(window)\ncomponent \(component)")
    }

    /// A board can be as tall as the shot display, menu bar included, and a
    /// fraction of a point off the whole points a window takes; its shot is
    /// the board's size in pixels, to the nearest one.
    @Test(arguments: [(300.5, 601), (300.984375, 602)])
    func aViewAsTallAsTheDisplayIsShotWhole(width: Double, pixels: Int)
        async throws
    {
        let image = try await redView(
            size: CGSize(width: width, height: ShotDisplay.size.height),
            in: PlainLook()
        )
        let right = pixels - 1
        let bottom = Int(ShotDisplay.size.height) * ShotRenderer.scale - 1
        #expect(image.pixelsWide == pixels)
        #expect(image.pixelsHigh == bottom + 1)
        for (x, y) in [(0, 0), (right, 0), (0, bottom), (right, bottom)] {
            let corner = try #require(image.colorAt(x: x, y: y))
            #expect(isRed(corner), "\(x), \(y): \(corner)")
        }
    }

    /// macOS prompts the person for the screen recording permission when a
    /// process requests it, which SkyLight, the window server's library, logs
    /// in that process.
    @Test
    func aShotRequestsNoScreenRecording() async throws {
        _ = try await redView(
            size: CGSize(width: 300, height: 200),
            in: PlainLook()
        )
        let requests = try OSLogStore(scope: .currentProcessIdentifier)
            .getEntries(
                matching: NSPredicate(
                    format: "subsystem == %@ AND category == %@",
                    "com.apple.SkyLight",
                    "screencapture"
                )
            )
            .map(\.composedMessage)
        #expect(requests.isEmpty, "\(requests)")
    }

    /// The app's panel over a view shows in the view's shot.
    @Test
    func aPanelOverAViewIsShotOverIt() async throws {
        let image = try await redView(
            size: CGSize(width: 300, height: 200),
            in: CoverLook(cover: Cover(.blue, inset: 50))
        )
        let middle = try #require(
            image.colorAt(x: image.pixelsWide / 2, y: image.pixelsHigh / 2)
        )
        #expect(!isRed(middle), "\(middle)")
        let corner = try #require(image.colorAt(x: 0, y: 0))
        #expect(isRed(corner), "\(corner)")
    }

    /// The shot of a component that is red all over, at the board size
    /// `size`.
    private func redView(
        size: CGSize,
        in look: some ShotLook
    ) async throws -> NSBitmapImageRep {
        let scene = ShotScene(id: "a red view", size: .zero, frame: .component)
        {
            ShotStage(Color.red)
        }
        let capture = try await ShotRenderer.render(
            scene,
            in: look,
            boardSizes: ShotBoardSizes(
                "a red view@\(size.width)x\(size.height)"
            ),
            on: try ShotDisplay.leased(),
            foreground: SharedForeground()
        )
        return try #require(NSBitmapImageRep(data: capture.png))
    }

    private func isRed(_ color: NSColor) -> Bool {
        color.redComponent > 0.8 && color.blueComponent < 0.4
    }

    /// The picture `cover` leaves of a window with rounded corners.
    private func picture(under cover: Cover) async throws -> NSBitmapImageRep {
        let scene = ShotScene(
            id: "a window under a panel",
            size: CGSize(width: 600, height: 400),
            frame: .window(title: "Shot")
        ) {
            ShotStage(Color.clear)
        }
        let capture = try await render(
            scene,
            in: CoverLook(cover: cover),
            on: try ShotDisplay.leased()
        )
        return try #require(NSBitmapImageRep(data: capture.png))
    }

    /// A panel over the whole window can paint the corners, so no pixel of
    /// the picture shows the backdrop as it is.
    @Test(arguments: [1, 0.5])
    func aPanelOverTheWholeWindowPaintsItsCorners(
        alpha: CGFloat
    ) async throws {
        let image = try await picture(
            under: Cover(NSColor(white: 1, alpha: alpha), inset: 0)
        )
        let corner = try #require(image.colorAt(x: 0, y: 0))
        #expect(corner.alphaComponent >= alpha - 0.01, "\(corner)")
    }

    /// macOS marks a panel that its opaque sheet covers whole as occluded,
    /// and the scene is captured with the sheet over the panel.
    @Test
    func aPanelUnderItsSheetIsShot() async throws {
        let cover = Cover(.white, inset: 150)
        let sheet = NSWindow(
            contentRect: NSRect(x: 0, y: 0, width: 400, height: 200),
            styleMask: [.titled],
            backing: .buffered,
            defer: false
        )
        sheet.isReleasedWhenClosed = false
        sheet.animationBehavior = .none
        sheet.contentView = NSHostingView(rootView: Color.red)
        let scene = ShotScene(
            id: "a panel under its sheet",
            size: CGSize(width: 600, height: 400),
            frame: .window(title: "Shot")
        ) {
            ShotStage(
                Color.clear,
                isDrawn: { _ in
                    if cover.panel.attachedSheet == nil {
                        cover.panel.beginSheet(sheet)
                    }
                    return true
                }
            )
        }
        let capture = try await render(
            scene,
            in: CoverLook(cover: cover),
            on: try ShotDisplay.leased()
        )
        let image = try #require(NSBitmapImageRep(data: capture.png))
        let middle = try #require(
            image.colorAt(x: image.pixelsWide / 2, y: image.pixelsHigh / 2)
        )
        #expect(middle.redComponent > 0.8, "\(middle)")
        #expect(middle.greenComponent < 0.5, "\(middle)")
    }

    /// A scene's window and its sheet stay above another app's window that
    /// opens where they are, so macOS marks neither as occluded and the scene
    /// is captured.
    @Test
    func aSceneIsShotUnderAnotherAppsWindow() async throws {
        let other = OtherApp()
        defer { other.end() }
        let sheet = NSWindow(
            contentRect: NSRect(x: 0, y: 0, width: 400, height: 200),
            styleMask: [.titled],
            backing: .buffered,
            defer: false
        )
        sheet.isReleasedWhenClosed = false
        sheet.animationBehavior = .none
        sheet.contentView = NSHostingView(rootView: Color.red)
        let scene = ShotScene(
            id: "a sheet under another app's window",
            size: CGSize(width: 600, height: 400),
            frame: .window(title: "Shot")
        ) {
            ShotStage(
                Color.clear,
                isDrawn: { host in
                    guard let window = host.window else { return false }
                    guard window.attachedSheet != nil else {
                        window.beginSheet(sheet)
                        return false
                    }
                    return other.covers(window)
                }
            )
        }
        _ = try await render(scene, on: try ShotDisplay.leased())
    }

    /// A panel that leaves nothing of the display beside it, where the capture
    /// reads its backdrop, fails the scene at once, rather than at the end of
    /// its time.
    @Test
    func aPanelOverTheWholeDisplayFailsTheScene() async throws {
        let cover = Cover(.white, inset: -ShotDisplay.size.width)
        do {
            _ = try await picture(under: cover)
            Issue.record("the scene was captured")
        }
        catch ShotError.backdropCovered {}
    }

    /// A window that moves and comes back while its pictures are taken can
    /// make them differ, or cover the part of the display where the capture
    /// reads its backdrop. The move is why, so the renderer places the window
    /// again; with no move, the failure is the scene's own.
    @Test(
        arguments: try [
            ShotError.changedDuringCapture(
                "a window that moves and comes back",
                .sizes(.zero, .zero)
            ),
            ShotError.refusedTwice(
                "a window that moves and comes back",
                .showsThrough(.sizes(.zero, .zero)),
                first: flatPair(black: 0.1, white: 0.2),
                second: flatPair(black: 0.1, white: 0.2)
            ),
            ShotError.refusedOnce(
                "a window that moves and comes back",
                .unevenCorner(black: [40, 36, 36], white: [40, 0, 36]),
                flatPair(black: 0.1, white: 0.2)
            ),
            ShotError.backdropCovered(
                "a window that moves and comes back",
                .zero
            ),
        ]
    )
    func aFailureAMoveCausesRestagesTheWindow(
        failure: ShotError
    ) async throws {
        let display = try ShotDisplay.leased()
        let scene = ShotScene(
            id: "a window that moves and comes back",
            size: CGSize(width: 400, height: 300),
            frame: .window(title: "Moving", titleBar: .hidden)
        ) {
            ShotStage(Color.white)
        }
        let window = ShotPanel(
            contentRect: NSRect(origin: .zero, size: scene.size),
            style: .borderless,
            screen: try display.screen()
        )
        window.animationBehavior = .none
        window.isReleasedWhenClosed = false
        defer { window.close() }
        try ShotRenderer.place(window, on: display, scene: scene)
        window.orderFront(nil)
        await #expect(throws: ShotError.self) {
            try await ShotRenderer.captureWhilePlaced(
                window,
                on: display,
                scene: scene
            ) { _ in throw failure }
        }
        let origin = window.frame.origin
        await #expect(throws: WindowCapturePlacementChanged.self) {
            try await ShotRenderer.captureWhilePlaced(
                window,
                on: display,
                scene: scene
            ) { _ in
                window.setFrameOrigin(NSPoint(x: origin.x + 20, y: origin.y))
                window.setFrameOrigin(origin)
                throw failure
            }
        }
    }

    /// A focused field's text caret blinks, so two captures of one screen
    /// would differ where it shows: a shot draws the field with no caret,
    /// as a board does, whether the scene shows its window or its view.
    @Test(arguments: [true, false])
    func aFocusedFieldIsShotWithNoCaret(window: Bool) async throws {
        let display = try ShotDisplay.leased()
        let scene = ShotScene(
            id: "a focused empty field",
            size: CGSize(width: 400, height: 200),
            frame: window ? .window(title: "Shot", titleBar: .hidden) : .content
        ) {
            ShotStage(
                FocusedField(words: FieldText())
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
                    .background(Color.white),
                isDrawn: { isEditing(in: $0) }
            )
        }
        let capture = try await render(scene, on: display)
        let image = try #require(NSBitmapImageRep(data: capture.png))
        // The field is 200 pt wide and 16 pt high in the middle of the
        // scene, and draws nothing but its caret.
        let scale = ShotRenderer.scale
        let middleX = image.pixelsWide / 2
        let middleY = image.pixelsHigh / 2
        var marked: [String] = []
        for x in (middleX - 110 * scale)...(middleX + 110 * scale) {
            for y in (middleY - 10 * scale)...(middleY + 10 * scale) {
                var pixel = [Int](repeating: 0, count: 4)
                image.getPixel(&pixel, atX: x, y: y)
                if pixel.prefix(3).contains(where: { $0 < 250 }) {
                    marked.append("\(x),\(y): \(pixel)")
                }
            }
        }
        #expect(marked.isEmpty, "\(marked.prefix(5))")
    }

    /// The window server sends the AppKit-defined event of subtype 22 to a
    /// window that draws as key while the app is not active, as when another
    /// app's turn in the Mac's foreground ends, and AppKit would take the
    /// window's key look as it handles the event: the scene keeps the look, so
    /// its shot lists the focused field as focused.
    @Test
    func aFocusedFieldIsListedFocusedThroughTheWindowServersKeyChange()
        async throws
    {
        let display = try ShotDisplay.leased()
        let scene = ShotScene(
            id: "a focused field that would lose the key look",
            size: CGSize(width: 400, height: 200),
            frame: .window(title: "Shot", titleBar: .hidden)
        ) {
            ShotStage(
                FocusedField(words: FieldText())
                    .frame(maxWidth: .infinity, maxHeight: .infinity),
                isDrawn: { isEditing(in: $0) }
            )
        }
        let keyed = try #require(KeyAppearance.changes.first)
        let losses = NotificationCenter.default.addObserver(
            forName: keyed,
            object: nil,
            queue: nil
        ) { notice in
            let window = notice.object as? NSWindow
            MainActor.assumeIsolated {
                do {
                    try post(
                        .appKitDefined,
                        subtype: 22,
                        to: #require(window).windowNumber
                    )
                }
                catch { Issue.record(error) }
            }
        }
        defer { NotificationCenter.default.removeObserver(losses) }
        let elements = try await render(scene, on: display).elements.elements
        let field = try #require(elements.first { $0.role == "field" })
        #expect(field.focused == true)
    }

    /// A text the app marks as a heading is listed as a text with its words
    /// and look, as a board's heading's words are, so the two compare.
    @Test
    func aHeadingTextIsListedAsAText() async throws {
        let display = try ShotDisplay.leased()
        let scene = ShotScene(
            id: "a heading",
            size: CGSize(width: 300, height: 100)
        ) {
            ShotStage(
                Text("Works").font(.headline)
                    .accessibilityAddTraits(.isHeader)
            )
        }
        let elements = try await render(scene, on: display).elements.elements
        let heading = try #require(
            elements.first { $0.label == "Works" },
            "\(elements.map { "\($0.role) \($0.native) \($0.label ?? "-")" })"
        )
        #expect(heading.role == "text")
        #expect(heading.text != nil)
    }

    /// A scroll view under a safe-area padding scrolls its rows through the
    /// padding, past its accessibility frame: the list holds each row its
    /// clip shows, and none past the clip.
    @Test
    func aScrollViewListsTheRowsItsClipShows() async throws {
        let display = try ShotDisplay.leased()
        let scene = ShotScene(
            id: "rows under a padding",
            size: CGSize(width: 300, height: 200)
        ) {
            ShotStage(
                ScrollView {
                    VStack(spacing: 0) {
                        ForEach(1...20, id: \.self) { row in
                            Text("Row \(row)").frame(height: 20)
                        }
                    }
                    .frame(maxWidth: .infinity)
                }
                .safeAreaPadding(.bottom, 40)
                .frame(width: 300, height: 200)
            )
        }
        let elements = try await render(scene, on: display).elements.elements
        let rows = elements.compactMap(\.label).filter { $0.hasPrefix("Row ") }
        // The frame ends 40 pt above the clip's bottom, so rows 9 and 10 show
        // only through the padding.
        #expect(rows == (1...10).map { "Row \($0)" }, "\(rows)")
    }

    /// The list holds the rows of a scroll view on a sheet, whose window is
    /// the sheet's, placed where the sheet draws them over the scene's
    /// window.
    @Test
    func aSheetsScrollViewListsItsRows() async throws {
        let display = try ShotDisplay.leased()
        let scene = ShotScene(
            id: "a sheet with rows",
            size: CGSize(width: 600, height: 400),
            frame: .window(title: "Shot")
        ) {
            ShotStage(
                Color.clear.sheet(isPresented: .constant(true)) {
                    ScrollView {
                        VStack(spacing: 0) {
                            ForEach(1...3, id: \.self) { row in
                                Text("Sheet row \(row)").frame(height: 20)
                            }
                        }
                    }
                    .frame(width: 300, height: 120)
                },
                isDrawn: { $0.window?.attachedSheet != nil }
            )
        }
        let capture = try await render(scene, on: display)
        let rows = capture.elements.elements.compactMap(\.label)
            .filter { $0.hasPrefix("Sheet row ") }
        #expect(rows == ["Sheet row 1", "Sheet row 2", "Sheet row 3"])
        #expect(capture.elements.clips.count == 1)
    }

    /// A window the scene's own teardown leaves up fails the scene that left
    /// it, and is closed, so that no later capture draws it.
    @Test
    func aSceneThatLeavesAWindowUpFails() async throws {
        let display = try ShotDisplay.leased()
        let stray = NSWindow(
            contentRect: NSRect(x: 0, y: 0, width: 120, height: 80),
            styleMask: [.titled],
            backing: .buffered,
            defer: false
        )
        stray.animationBehavior = .none
        stray.isReleasedWhenClosed = false
        stray.title = "Left behind"
        let scene = ShotScene(
            id: "a scene that leaves a window up",
            size: CGSize(width: 300, height: 200),
            frame: .window(title: "Shot")
        ) {
            stray.orderFront(nil)
            return ShotStage(Color.clear)
        }
        let error = await #expect(throws: ShotError.self) {
            try await render(scene, on: display)
        }
        guard case .windowsLeftUp(_, let windows, nil) = error else {
            Issue.record(
                "expected a window left up: \(String(describing: error))"
            )
            return
        }
        #expect(windows.count == 1, "\(windows)")
        #expect(windows.first?.contains("Left behind") == true, "\(windows)")
        #expect(windows.first?.contains("AppKit") == true, "\(windows)")
        #expect(!stray.isVisible)
    }

    @Test
    func anEventATestMakesIsNotFromThePerson() throws {
        let hid = CGEventSource(stateID: .hidSystemState)
        let person = try #require(
            CGEvent(keyboardEventSource: hid, virtualKey: 7, keyDown: true)
        )
        let quartz = try #require(
            CGEvent(keyboardEventSource: nil, virtualKey: 7, keyDown: true)
        )
        let made = try #require(
            NSEvent.keyEvent(
                with: .keyDown,
                location: .zero,
                modifierFlags: [],
                timestamp: 0,
                windowNumber: 0,
                context: nil,
                characters: "x",
                charactersIgnoringModifiers: "x",
                isARepeat: false,
                keyCode: 7
            )
        )
        #expect(
            PersonInputDrop.isFromPerson(try #require(NSEvent(cgEvent: person)))
        )
        #expect(
            !PersonInputDrop.isFromPerson(
                try #require(NSEvent(cgEvent: quartz))
            )
        )
        #expect(!PersonInputDrop.isFromPerson(made))
        #expect(!PersonInputDrop.isFromPerson(try crossing(trackingNumber: 0)))
    }

    /// The window server names the tracking area that the pointer crossed.
    @Test
    func aCrossingOfATrackingAreaIsFromThePerson() throws {
        #expect(PersonInputDrop.isFromPerson(try crossing(trackingNumber: 7)))
    }

    /// The pointer's entry to the tracking area with `trackingNumber`.
    private func crossing(trackingNumber: Int) throws -> NSEvent {
        try #require(
            NSEvent.enterExitEvent(
                with: .mouseEntered,
                location: .zero,
                modifierFlags: [],
                timestamp: 0,
                windowNumber: 0,
                context: nil,
                eventNumber: 0,
                trackingNumber: trackingNumber,
                userData: nil
            )
        )
    }

    /// A key the person presses while a scene's field has the focus leaves
    /// the field's words, and the shot's list of what it shows, as they are.
    @Test
    func thePersonsTypingLeavesAFocusedFieldAsItIs() async throws {
        let display = try ShotDisplay.leased()
        let personInput = try PersonInputDrop()
        defer { personInput.stop() }
        func scene(
            _ words: FieldText,
            drawn: @escaping @Sendable @MainActor (NSView) -> Bool
        ) -> ShotScene {
            ShotScene(
                id: "a focused field the person types at",
                size: CGSize(width: 400, height: 200),
                frame: .window(title: "Shot", titleBar: .hidden)
            ) {
                ShotStage(
                    FocusedField(words: words)
                        .frame(maxWidth: .infinity, maxHeight: .infinity)
                        .background(Color.white),
                    isDrawn: drawn
                )
            }
        }
        let quiet = try await render(
            scene(FieldText()) { isEditing(in: $0) },
            on: display
        )

        let typing = Typing()
        let watch = NSEvent.addLocalMonitorForEvents(matching: .keyDown) {
            guard $0.keyCode == Typing.marker else { return $0 }
            typing.markerArrived = true
            // AppKit plays the Mac's alert sound for a key that no view takes.
            return nil
        }
        defer { watch.map(NSEvent.removeMonitor) }
        let words = FieldText()
        let typed = try await render(
            scene(words) { host in
                guard isEditing(in: host) else { return false }
                typing.sendOnce()
                return typing.markerArrived || typing.failure != nil
            },
            on: display
        )

        if let failure = typing.failure { throw failure }
        #expect(words.text.isEmpty, "\(words.text)")
        // A word typed into this plain field shows in no picture the window
        // server takes of it, so the shot's list, which gives the field's
        // value, is what tells the two apart.
        let listed = try #require(
            String(bytes: try typed.elements.json(), encoding: .utf8)
        )
        #expect(
            try typed.elements.json() == (try quiet.elements.json()),
            "\(listed)"
        )
    }

    /// macOS draws its AutoFill button under a focused secure field only
    /// while the app is active, so such a scene is captured in a turn.
    @Test
    func aFocusedSecureFieldIsShotInATurn() async throws {
        let display = try ShotDisplay.leased()
        let scene = ShotScene(
            id: "a focused secure field",
            size: CGSize(width: 400, height: 200),
            frame: .window(title: "Shot", titleBar: .hidden)
        ) {
            ShotStage(
                FocusedSecureField()
                    .frame(maxWidth: .infinity, maxHeight: .infinity),
                isDrawn: { isEditing(in: $0) }
            )
        }
        let turns = TurnCount()
        _ = try await ShotRenderer.render(
            scene,
            in: PlainLook(),
            boardSizes: ShotBoardSizes(""),
            on: display,
            foreground: CountedForeground(turns: turns)
        )
        #expect(turns.taken == 1)
    }

    /// AppKit draws an alert's default button in the accent only while the
    /// alert holds the Mac's key focus: a scene whose alert loses the focus
    /// to another app during its turn is captured again with the focus.
    @Test
    func anAlertThatLosesTheKeyFocusIsShotAgain() async throws {
        let theft = FocusTheft()
        let scene = ShotScene(
            id: "an alert that loses the key focus",
            size: CGSize(width: 600, height: 400),
            frame: .window(title: "Shot")
        ) {
            ShotStage(
                AlertRaising(title: "Alert words"),
                isDrawn: { theft.isDrawn(in: $0) }
            )
        }
        let capture = try await render(scene, on: try ShotDisplay.leased())
        #expect(try drawsDefaultButtonInAccent(capture))
    }

    /// The pictures of a capture can come from between a loss of the key focus
    /// and its return, so such a capture is refused although its window holds
    /// the focus at the end.
    @Test(MacTurn())
    func aCaptureThatLostTheKeyFocusAndGotItBackIsRefused() async throws {
        let scene = ShotScene(
            id: "a window that gets the key focus back",
            size: CGSize(width: 400, height: 200),
            frame: .window(title: "Shot")
        ) {
            ShotStage(Color.clear)
        }
        let window = ShotPanel(
            contentRect: try ShotDisplay.leased().screen().visibleFrame
                .insetBy(dx: 400, dy: 300),
            style: .titled,
            screen: try ShotDisplay.leased().screen()
        )
        window.animationBehavior = .none
        window.isReleasedWhenClosed = false
        defer { window.close() }
        let dressing = PlainDressing(rootView: AnyView(Color.clear))
        let end = ContinuousClock.now.advanced(by: HangGuard.duration)
        func takeKeyFocus() async throws {
            try await ShotRenderer.takeKeyFocus(
                window,
                dressing: dressing,
                scene: scene,
                by: end
            )
        }
        try await takeKeyFocus()
        let kept: Bool? = try await ShotRenderer.whileKeyFocusHolds(
            window,
            dressing: dressing,
            scene: scene
        ) {
            try await ShotRenderer.leaveKeyFocus(
                .capture(of: scene.id),
                returningTo: ShotRenderer.finder,
                by: end
            )
            try await takeKeyFocus()
            return true
        }
        #expect(window.isKeyWindow)
        #expect(kept == nil)
    }

    /// An alert that comes up once the renderer has found that its scene
    /// needs no key focus sends the scene to a turn, where the alert's
    /// default button draws in the accent.
    @Test
    func anAlertThatComesUpDuringTheCaptureIsShotInATurn() async throws {
        let raiser = AlertRaising.Raiser()
        raiser.title = "Alert words"
        var window: NSWindow?
        let scene = ShotScene(
            id: "an alert that comes late",
            size: CGSize(width: 600, height: 400),
            frame: .window(title: "Shot")
        ) {
            ShotStage(
                Color.clear,
                isDrawn: {
                    window = $0.window
                    return true
                }
            )
        }
        let turns = TurnCount()
        let capture = try await ShotRenderer.render(
            scene,
            in: PlainLook(),
            boardSizes: ShotBoardSizes(""),
            on: try ShotDisplay.leased(),
            foreground: CountedForeground(turns: turns),
            windowServer: WatchedWindowServer(
                beforePicture: {
                    // The alert comes up as its view enters the window.
                    if raiser.window == nil {
                        window?.contentView?.addSubview(raiser)
                    }
                }
            )
        )
        #expect(turns.taken == 1)
        #expect(try drawsDefaultButtonInAccent(capture))
    }

    /// Whether the middle of the left edge of the "OK" button in `capture`,
    /// clear of its word, has a colour rather than a grey.
    private func drawsDefaultButtonInAccent(
        _ capture: ShotRenderer.Capture
    ) throws -> Bool {
        let button = try #require(
            capture.elements.elements.first { $0.label == "OK" }
        )
        let image = try #require(NSBitmapImageRep(data: capture.png))
        var pixel = [Int](repeating: 0, count: 4)
        image.getPixel(
            &pixel,
            atX: Int(button.bounds.x + 12) * ShotRenderer.scale,
            y: Int(button.bounds.y + button.bounds.height / 2)
                * ShotRenderer.scale
        )
        let most = max(pixel[0], pixel[1], pixel[2])
        return most - min(pixel[0], pixel[1], pixel[2]) > 40
    }

    private func visibleWindows() -> Set<Int> {
        Set(
            NSApplication.shared.windows.filter(\.isVisible)
                .map(\.windowNumber)
        )
    }

    private func expectOversizedWindowToFail(on display: ShotDisplay) async {
        let scene = ShotScene(
            id: "a window wider than the shot display",
            size: CGSize(width: ShotDisplay.size.width + 100, height: 300),
            frame: .window(title: "Shot")
        ) {
            ShotStage(Color.clear)
        }
        let error = await #expect(throws: ShotError.self) {
            try await render(scene, on: display)
        }
        guard case .windowTooLarge = error else {
            Issue.record(
                "expected the window to be too large: \(String(describing: error))"
            )
            return
        }
    }

    /// `scene` captured in `look`, the plain one unless given, on `display`.
    /// No scene here is a component, so the boards' sizes list none.
    func render(
        _ scene: ShotScene,
        in look: some ShotLook = PlainLook(),
        on display: ShotDisplay,
        pointer: some MacPointer = SystemPointer(),
        windowServer: some MacWindowServer = SystemWindowServer(),
        windowsLeaveWithin: Duration = HangGuard.duration
    ) async throws -> ShotRenderer.Capture {
        return try await ShotRenderer.render(
            scene,
            in: look,
            boardSizes: ShotBoardSizes(""),
            on: display,
            foreground: SharedForeground(),
            pointer: pointer,
            windowServer: windowServer,
            windowsLeaveWithin: windowsLeaveWithin
        )
    }
}

/// A window server that, once the sheet a test's scene hangs is down, still
/// lists the sheet on the screen for `lateReads` reads, and lists no other
/// window. `onSheetRead` runs at each read of the sheet.
@MainActor
private final class LateWindowServer: MacWindowServer {
    var sheet: CGWindowID?
    var onSheetRead: () -> Void = {}
    private var lateReads: Int

    init(lateReads: Int) {
        self.lateReads = lateReads
    }

    func mayShow(_ id: CGWindowID) -> Bool {
        guard id == sheet else { return false }
        onSheetRead()
        guard lateReads > 0 else { return false }
        lateReads -= 1
        return true
    }

    func picture(of area: CGRect, sceneId: String) async throws -> CGImage {
        try await SystemWindowServer().picture(of: area, sceneId: sceneId)
    }
}

/// The Mac's window server, but each picture it gives is the one taken for the
/// request before, so the first picture over a new backdrop shows the backdrop
/// before it.
@MainActor
private final class LatePictures: MacWindowServer {
    private let system = SystemWindowServer()
    private var last: CGImage?

    func mayShow(_ id: CGWindowID) -> Bool { system.mayShow(id) }

    func picture(of area: CGRect, sceneId: String) async throws -> CGImage {
        let taken = try await system.picture(of: area, sceneId: sceneId)
        defer { last = taken }
        return last ?? taken
    }
}

/// The Mac's window server, which runs `beforePicture` before it takes each
/// picture.
@MainActor
private struct WatchedWindowServer: MacWindowServer {
    let beforePicture: @MainActor () -> Void

    func mayShow(_ id: CGWindowID) -> Bool { SystemWindowServer().mayShow(id) }

    func picture(of area: CGRect, sceneId: String) async throws -> CGImage {
        beforePicture()
        return try await SystemWindowServer()
            .picture(of: area, sceneId: sceneId)
    }
}

/// The foreground that this Mac's test runs share: a scene's turn is a
/// `MacTurn`.
struct SharedForeground: ShotForeground {
    let testHostBundleIdentifiers = MacTurn.testHosts

    func inTurn<Result>(
        _ body: @MainActor () async throws -> Result
    ) async throws -> Result {
        try await MacTurn.run(body)
    }
}

/// The turns a test's scene took.
@MainActor
private final class TurnCount {
    var taken = 0
}

/// `SharedForeground`, counting its turns.
private struct CountedForeground: ShotForeground {
    let turns: TurnCount
    var testHostBundleIdentifiers = MacTurn.testHosts

    func inTurn<Result>(
        _ body: @MainActor () async throws -> Result
    ) async throws -> Result {
        turns.taken += 1
        return try await MacTurn.run(body)
    }
}

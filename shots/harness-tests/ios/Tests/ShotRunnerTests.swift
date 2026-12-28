import XCTest

@MainActor
final class ShotRunnerTests: XCTestCase {
    /// One capture that the tests that read what a scene's shot wrote share,
    /// because each capture launches the shots host app.
    private struct SharedCapture {
        let out: URL
        let failures: SceneFailures?
    }

    private static let harness = Result { try share("ios.harness.") }
    private static let components = Result { try share("ios.component.") }

    private static func share(_ select: String) throws -> SharedCapture {
        let out = try newFolder()
        do {
            try capture(select, into: out)
            return SharedCapture(out: out, failures: nil)
        }
        catch let failures as SceneFailures {
            return SharedCapture(out: out, failures: failures)
        }
    }

    private static let boardSizes =
        "ios.component.harness-label@120x44;"
        + "ios.component.harness-wide@842x44;ios.harness.tall@402x1200"

    /// The folder that the test reads shots from: its own, or the shared
    /// capture's after `read`.
    private var out: URL!

    override func setUp() async throws {
        out = try Self.newFolder()
    }

    private static func newFolder() throws -> URL {
        let folder = FileManager.default.temporaryDirectory
            .appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(
            at: folder,
            withIntermediateDirectories: true
        )
        return folder
    }

    private static func capture(_ select: String, into out: URL) throws {
        let environment = [
            "TEST_UNDECLARED_OUTPUTS_DIR": out.path,
            "BUILDS_SHOTS_BOARD_SIZES_IOS": boardSizes,
            "BUILDS_SHOTS_SELECT_IOS": select,
        ]
        try ShotRunner.capture(XCUIApplication(), environment: environment)
    }

    private func capture(_ select: String) throws {
        try Self.capture(select, into: out)
    }

    /// Reads from `shared`, and gives the scenes that failed in it.
    @discardableResult
    private func read(_ shared: Result<SharedCapture, any Error>) throws
        -> SceneFailures?
    {
        let shared = try shared.get()
        out = shared.out
        return shared.failures
    }

    private func written() throws -> [String] {
        try FileManager.default.contentsOfDirectory(atPath: out.path)
            .filter { $0.hasSuffix("@ios.png") }
            .map { String($0.dropLast("@ios.png".count)) }
            .sorted()
    }

    /// Why scene `id` failed, as the capture wrote it for the checker.
    private func reason(_ id: String) throws -> String {
        try String(
            contentsOf: out.appendingPathComponent("\(id)@ios.failed"),
            encoding: .utf8
        )
    }

    /// The elements of scene `id`, or why the capture failed to shoot it.
    private func list(_ id: String) throws -> List {
        let failed = out.appendingPathComponent("\(id)@ios.failed")
        if FileManager.default.fileExists(atPath: failed.path) {
            throw SceneFailed(description: "\(id): \(try reason(id))")
        }
        return try JSONDecoder()
            .decode(
                List.self,
                from: Data(
                    contentsOf: out.appendingPathComponent("\(id)@ios.json")
                )
            )
    }

    private func picture(_ id: String) throws -> CGSize {
        let image = try XCTUnwrap(
            UIImage(
                contentsOfFile: out.appendingPathComponent("\(id)@ios.png")
                    .path
            )
        )
        return CGSize(
            width: image.size.width * image.scale,
            height: image.size.height * image.scale
        )
    }

    /// The red, green and blue of the pixel of `image` at `x`, `y`, from
    /// its top-left.
    private func pixel(of image: CGImage, x: Int, y: Int) throws -> [UInt8] {
        var rgba = [UInt8](repeating: 0, count: 4)
        let context = try XCTUnwrap(
            CGContext(
                data: &rgba,
                width: 1,
                height: 1,
                bitsPerComponent: 8,
                bytesPerRow: 4,
                space: CGColorSpaceCreateDeviceRGB(),
                bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
            )
        )
        context.draw(
            image,
            in: CGRect(
                x: -x,
                y: y - image.height + 1,
                width: image.width,
                height: image.height
            )
        )
        return Array(rgba.prefix(3))
    }

    func testAScreenListsEachElementInsideTheScreen() throws {
        try read(Self.harness)
        let list = try list("ios.harness.form")
        XCTAssertEqual(list.platform, "ios")
        XCTAssertEqual(list.scale, 3)
        XCTAssertEqual(
            try picture("ios.harness.form"),
            CGSize(
                width: list.size.width * 3,
                height: list.size.height * 3
            )
        )
        let named = list.elements.filter {
            $0.label != nil || $0.placeholder != nil
        }
        XCTAssertEqual(
            named.map(\.summary),
            [
                "text Hello -",
                "button Press -",
                "toggle Wi-Fi on",
                "field Password \u{2022}\u{2022}\u{2022}",
            ]
        )
        let screen = CGRect(
            x: 0,
            y: 0,
            width: list.size.width,
            height: list.size.height
        )
        for element in named {
            XCTAssertTrue(screen.contains(element.bounds.rect), element.summary)
        }
        let toggle = try XCTUnwrap(
            list.elements.firstIndex { $0.role == "toggle" }
        )
        XCTAssertFalse(
            list.elements.contains { $0.parent == toggle },
            "VoiceOver reaches the toggle as one element"
        )
    }

    func testAControlIsListedWithoutTheGlyphsAndTextsItDraws() throws {
        try read(Self.harness)
        let list = try list("ios.harness.glyphs")
        let named = list.elements.filter { $0.label != nil }
        XCTAssertEqual(
            named.map(\.summary).filter { !$0.hasPrefix("other ") },
            ["button Back -", "button Storage -"]
        )
    }

    func testASegmentedPickersChoicesAreRadiosSelectedWhileChosen() throws {
        try read(Self.harness)
        let list = try list("ios.harness.segments")
        let choices = list.elements.filter { $0.label != nil }
            .filter { !$0.summary.hasPrefix("other ") }
        XCTAssertEqual(
            choices.map { "\($0.summary) \($0.selected == true)" },
            ["radio Albums - true", "radio Tracks - false"]
        )
    }

    func testAProgressBarsValueIsAWholePercentWithNoSign() throws {
        try read(Self.harness)
        let list = try list("ios.harness.progress")
        XCTAssertEqual(
            list.elements.filter { $0.role == "progress" }
                .map { "\($0.native) \($0.value ?? "-")" },
            ["ProgressIndicator 45"]
        )
    }

    func testASpinnerHasNoValue() throws {
        try read(Self.harness)
        let list = try list("ios.harness.spinner")
        XCTAssertEqual(
            list.elements.filter { $0.role == "progress" }
                .map { "\($0.native) \($0.value ?? "-")" },
            ["ActivityIndicator -"]
        )
    }

    func testACaptureTakesEverySelectedScene() throws {
        try capture("=ios.harness.form:=ios.harness.alert:=ios.harness.glyphs")
        XCTAssertEqual(
            try written(),
            ["ios.harness.alert", "ios.harness.form", "ios.harness.glyphs"]
        )
    }

    func testACaptureXcodebuildStartedAgainFailsNamingTheSceneItWasOn()
        throws
    {
        try Data("ios.harness.alert".utf8)
            .write(to: out.appendingPathComponent(ShotRunner.progressFile))
        XCTAssertThrowsError(try capture("=ios.harness.form")) { error in
            XCTAssertTrue(
                "\(error)".contains("while it shot scene ios.harness.alert"),
                "\(error)"
            )
        }
        XCTAssertEqual(try written(), [])
        XCTAssertTrue(
            try reason("ios.harness.alert")
                .contains("while it shot scene ios.harness.alert")
        )
    }

    func testACaptureLeavesNoProgressFile() throws {
        try capture("=ios.harness.form")
        XCTAssertFalse(
            FileManager.default.fileExists(
                atPath: out.appendingPathComponent(ShotRunner.progressFile)
                    .path
            )
        )
    }

    func testASceneThatTapsShootsWhatTheTapOpens() throws {
        try read(Self.harness)
        let list = try list("ios.harness.menu")
        let labels = list.elements.compactMap(\.label)
        XCTAssertTrue(labels.contains("Albums"), "\(labels)")
        XCTAssertTrue(labels.contains("Tracks"), "\(labels)")
        // The menu's material is one box, which holds both rows.
        XCTAssertEqual(list.materials.count, 1, "\(list.materials)")
        let menu = try XCTUnwrap(list.materials.first)
        for row in list.elements
        where ["Albums", "Tracks"].contains(row.label) {
            XCTAssertGreaterThanOrEqual(row.bounds.y, menu.y)
            XCTAssertLessThanOrEqual(
                row.bounds.y + row.bounds.height,
                menu.y + menu.height
            )
        }
    }

    func testAConfirmationPopoversGlassIsAMaterial() throws {
        try read(Self.harness)
        let list = try list("ios.harness.confirmation")
        let asked = ["Remove this album?", "Remove album"]
        let labels = list.elements.compactMap(\.label)
        for label in asked {
            XCTAssertTrue(labels.contains(label), "\(labels)")
        }
        // The popover's glass is one box, which holds its words and button.
        XCTAssertEqual(list.materials.count, 1, "\(list.materials)")
        let glass = try XCTUnwrap(list.materials.first)
        for element in list.elements
        where asked.contains(element.label ?? "") {
            XCTAssertGreaterThanOrEqual(element.bounds.x, glass.x)
            XCTAssertGreaterThanOrEqual(element.bounds.y, glass.y)
            XCTAssertLessThanOrEqual(
                element.bounds.x + element.bounds.width,
                glass.x + glass.width
            )
            XCTAssertLessThanOrEqual(
                element.bounds.y + element.bounds.height,
                glass.y + glass.height
            )
        }
    }

    func testASceneThatTapsInTurnShootsWhatTheLastTapOpens() throws {
        try read(Self.harness)
        let labels = try list("ios.harness.menu-sheet").elements
            .compactMap(\.label)
        XCTAssertTrue(labels.contains("Album details"), "\(labels)")
        XCTAssertFalse(labels.contains("Tracks"), "\(labels)")
    }

    func testASceneThatPressesAndHoldsShootsWhatTheLongPressOpens() throws {
        try read(Self.harness)
        let labels = try list("ios.harness.hold").elements.compactMap(\.label)
        XCTAssertTrue(labels.contains("Add to queue"), "\(labels)")
    }

    func testATapThatFindsNoElementFailsNamingWhichTap() throws {
        XCTAssertThrowsError(try capture("=ios.harness-taps.missing")) {
            error in
            XCTAssertTrue(
                "\(error)"
                    .contains(
                        "ios.harness-taps.missing: touch 2 of scene "
                            + "ios.harness-taps.missing (tap “Missing”) "
                            + "finds 0 "
                    ),
                "\(error)"
            )
        }
    }

    func testAViewHiddenFromVoiceOverIsLeftOut() throws {
        try read(Self.harness)
        let list = try list("ios.harness.hidden")
        XCTAssertEqual(
            list.elements.filter { $0.role != "other" }.map(\.summary),
            ["field Name -", "text Albums -", "text Tracks -"]
        )
        XCTAssertFalse(
            list.elements.contains { $0.bounds.height <= 1 },
            "\(list.elements.map(\.summary))"
        )
    }

    func testTheSystemKeyboardIsLeftOut() throws {
        let host = XCUIApplication()
        host.launchEnvironment = [
            "TEST_UNDECLARED_OUTPUTS_DIR": out.path,
            "BUILDS_SHOTS_BOARD_SIZES_IOS": Self.boardSizes,
            "BUILDS_SHOTS_SELECT_IOS": "=ios.harness.keyboard",
        ]
        host.launch()
        XCTAssertTrue(
            host.descendants(matching: .any)[ShotLaunch.listed]
                .waitForExistence(timeout: HangGuard.markSeconds)
        )
        ShotRunner.next()
        XCTAssertTrue(
            host.keyboards.firstMatch.waitForExistence(timeout: 10),
            "the scene shows the system keyboard"
        )
        host.terminate()
        try capture("=ios.harness.keyboard")
        let list = try list("ios.harness.keyboard")
        XCTAssertEqual(
            list.elements.filter { $0.label != nil || $0.placeholder != nil }
                .map(\.role),
            ["field"]
        )
        XCTAssertFalse(list.elements.contains { $0.native == "Keyboard" })
    }

    /// A focused field's caret blinks, so two shots of one screen would
    /// differ where it shows: the shot draws the field with no caret, as a
    /// board does.
    func testAFocusedFieldIsShotWithNoCaret() throws {
        try read(Self.harness)
        let list = try list("ios.harness.caret")
        let field = try XCTUnwrap(list.elements.first { $0.role == "field" })
        let image = try XCTUnwrap(
            UIImage(
                contentsOfFile:
                    out.appendingPathComponent(
                        "ios.harness.caret@ios.png"
                    )
                    .path
            )
        )
        try assertBlankField(
            field.bounds.rect,
            in: image,
            scale: CGFloat(list.scale)
        )
    }

    func testAFieldFocusedAfterSettlingIsShotWithNoCaret() throws {
        let scene = "ios.harness-focus.late-caret"
        let host = XCUIApplication()
        host.launchEnvironment = [
            "TEST_UNDECLARED_OUTPUTS_DIR": out.path,
            "BUILDS_SHOTS_BOARD_SIZES_IOS": Self.boardSizes,
            "BUILDS_SHOTS_SELECT_IOS": "=\(scene)",
        ]
        host.launch()
        defer { host.terminate() }
        _ = try ShotRunner.mark(
            ShotLaunch.listed,
            failed: ShotLaunch.listingFailed,
            of: host,
            for: "the list of scenes"
        )
        ShotRunner.next()
        _ = try ShotRunner.mark(
            ShotLaunch.ready(scene),
            failed: ShotLaunch.failed(scene),
            of: host,
            for: "scene \(scene)"
        )

        host.buttons["Edit"].tap()
        XCTAssertTrue(
            host.keyboards.firstMatch.waitForExistence(
                timeout: HangGuard.markSeconds
            )
        )
        let field = host.textFields["late-caret-field"]
        XCTAssertEqual(field.value as? String, "caret-configured")
        let frame = field.frame
        let picture = XCUIScreen.main.screenshot().image
        XCTAssertEqual(field.frame, frame)
        try assertBlankField(frame, in: picture, scale: picture.scale)
    }

    private func assertBlankField(
        _ frame: CGRect,
        in picture: UIImage,
        scale: CGFloat
    ) throws {
        let image = try XCTUnwrap(
            ShotRunner.crop(picture, to: frame, scale: scale)
        )
        // Draw the field into RGB bytes once and look for any visible ink.
        let width = image.width
        let height = image.height
        var rgba = [UInt8](repeating: 0, count: width * height * 4)
        let context = try XCTUnwrap(
            CGContext(
                data: &rgba,
                width: width,
                height: height,
                bitsPerComponent: 8,
                bytesPerRow: width * 4,
                space: CGColorSpaceCreateDeviceRGB(),
                bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
            )
        )
        context.draw(
            image,
            in: CGRect(x: 0, y: 0, width: width, height: height)
        )
        var marked: [String] = []
        for x in 0..<width {
            for y in 0..<height {
                // The bytes run from the picture's top row down.
                let start = (y * width + x) * 4
                let rgb = Array(rgba[start..<start + 3])
                if rgb.contains(where: { $0 < 250 }) {
                    marked.append("\(x),\(y): \(rgb)")
                }
            }
        }
        XCTAssertEqual(marked.count, 0, "\(marked.prefix(5))")
    }

    func testTheKeyboardOfAScenesFieldIsDownInTheNextScenesShot() throws {
        try capture("=ios.harness.keyboard:=ios.harness.segments")
        let image = try XCTUnwrap(
            UIImage(
                contentsOfFile:
                    out.appendingPathComponent(
                        "ios.harness.segments@ios.png"
                    )
                    .path
            )?
            .cgImage
        )
        // Where the keyboard shows, above the home indicator: the look's
        // white background once the keyboard is down.
        XCTAssertEqual(
            try pixel(of: image, x: image.width / 2, y: image.height - 450),
            [255, 255, 255]
        )
    }

    func testAFieldWithAnInputViewOfItsOwnIsShotWithNoKeyboard() throws {
        try read(Self.harness)
        XCTAssertNoThrow(try list("ios.harness.own-input"))
    }

    func testAScenesShotHoldsNothingOfWhatTheSceneBeforeItOpened() throws {
        try capture("=ios.harness.menu:=ios.harness.menu-sheet")
        let labels = try list("ios.harness.menu-sheet").elements
            .compactMap(\.label)
        XCTAssertTrue(labels.contains("Album details"), "\(labels)")
        XCTAssertFalse(labels.contains("Albums"), "\(labels)")
    }

    func testTheSceneAfterATapThatFindsNoElementIsShot() throws {
        XCTAssertThrowsError(
            try capture("=ios.harness-taps.missing:=ios.harness.hidden")
        ) { error in
            XCTAssertEqual(
                (error as? SceneFailures)?.failures.count,
                1,
                "\(error)"
            )
        }
        XCTAssertNoThrow(try list("ios.harness.hidden"))
    }

    func testTheScenesAfterOneThatCrashesTheHostAreShot() throws {
        // XCTest records the host's crash as an issue of its own, after the
        // capture has gone on, as it does in an app's capture, whose test
        // fails with it.
        let crash = XCTExpectedFailure.Options()
        crash.issueMatcher = { $0.compactDescription.hasSuffix(" crashed") }
        XCTExpectFailure(
            "the scene crashes the shots host app",
            options: crash
        )
        XCTAssertThrowsError(try capture("ios.harness-crash.")) { error in
            let failures = (error as? SceneFailures)?.failures ?? []
            XCTAssertEqual(failures.count, 1, "\(error)")
            XCTAssertTrue(
                failures.first?.hasPrefix("ios.harness-crash.crash: ")
                    == true,
                "\(error)"
            )
        }
        XCTAssertNoThrow(try list("ios.harness-crash.after"))
    }

    func testAnAlertHidesTheScreenUnderIt() throws {
        try read(Self.harness)
        let list = try list("ios.harness.alert")
        let named = list.elements.filter { $0.label != nil }
        XCTAssertTrue(named.contains { $0.native == "Alert" })
        XCTAssertTrue(named.contains { $0.summary == "text Delete? -" })
        XCTAssertTrue(named.contains { $0.summary == "button Cancel -" })
        XCTAssertTrue(named.contains { $0.summary == "button Delete -" })
        XCTAssertFalse(named.contains { $0.label == "Hello" })
        XCTAssertFalse(
            named.contains { $0.label?.contains("scroll bar") == true }
        )
    }

    func testAComponentIsCutToItsBoardSize() throws {
        try read(Self.components)
        let list = try list("ios.component.harness-label")
        XCTAssertEqual(list.size, List.Size(width: 120, height: 44))
        XCTAssertEqual(
            try picture("ios.component.harness-label"),
            CGSize(width: 360, height: 132)
        )
        let label = try XCTUnwrap(list.elements.first { $0.label == "Label" })
        XCTAssertEqual(label.role, "text")
        XCTAssertTrue(
            CGRect(x: 0, y: 0, width: 120, height: 44)
                .contains(label.bounds.rect)
        )
    }

    func testAComponentWiderThanTheScreenFailsItsSceneByName() throws {
        let failures = try read(Self.components)?.failures ?? []
        XCTAssertEqual(failures.count, 1, "\(failures)")
        let failure = failures.first ?? ""
        XCTAssertTrue(
            failure.hasPrefix("ios.component.harness-wide: ")
                && failure.contains("842x44")
                && failure.contains("than the screen"),
            failure
        )
        let reason = try reason("ios.component.harness-wide")
        XCTAssertTrue(
            reason.contains("842x44") && reason.contains("than the screen"),
            reason
        )
        XCTAssertNoThrow(try list("ios.component.harness-label"))
        XCTAssertFalse(
            FileManager.default.fileExists(
                atPath:
                    out.appendingPathComponent(
                        "ios.component.harness-wide@ios.png"
                    )
                    .path
            )
        )
    }

    func testAScreenWhoseBoardIsTallerThanTheScreenListsWhatIsBelowIt() throws {
        try read(Self.harness)
        let list = try list("ios.harness.tall")
        XCTAssertEqual(list.size.height, 1200)
        XCTAssertEqual(
            try picture("ios.harness.tall"),
            CGSize(width: list.size.width * 3, height: 1200 * 3)
        )
        let bottom = try XCTUnwrap(list.elements.first { $0.label == "Bottom" })
        XCTAssertGreaterThan(bottom.bounds.y, 1000)
    }

    func testARowScrolledUnderAPlayerIsListed() throws {
        try read(Self.harness)
        let list = try list("ios.harness.under-player")
        let player = try XCTUnwrap(list.elements.first { $0.label == "Player" })
        let rows = list.elements.filter { $0.label?.hasPrefix("Row ") == true }
        let under = rows.filter {
            let middle = $0.bounds.y + $0.bounds.height / 2
            return middle > player.bounds.y
                && middle < player.bounds.y + player.bounds.height
        }
        XCTAssertFalse(
            under.isEmpty,
            rows.map(\.summary).joined(separator: "\n")
        )
    }

    func testTheLinksInsideATextFollowIt() throws {
        try read(Self.harness)
        let list = try list("ios.harness.linked-text")
        let text = try XCTUnwrap(
            list.elements.firstIndex { $0.label == "by Ada and Leo" },
            list.elements.map(\.summary).joined(separator: "\n")
        )
        let links = list.elements[(text + 1)...].prefix(2)
        XCTAssertEqual(links.map(\.role), ["link", "link"])
        XCTAssertEqual(links.map(\.label), ["Ada", "Leo"])
        XCTAssertEqual(
            links.map(\.parent),
            [list.elements[text].parent, list.elements[text].parent]
        )
    }

    func testAFailedSceneFailsTheCaptureAfterTheOthers() throws {
        let failures = try read(Self.harness)?.failures ?? []
        XCTAssertEqual(failures.count, 1, "\(failures)")
        XCTAssertTrue(
            failures.first?.hasPrefix("ios.harness.broken: ") == true,
            "\(failures)"
        )
        XCTAssertThrowsError(try list("ios.harness.broken")) { error in
            XCTAssertTrue(error is SceneFailed, "\(error)")
        }
        XCTAssertNoThrow(try list("ios.harness.form"))
        XCTAssertNoThrow(try list("ios.harness.alert"))
    }

    func testATreeWithNoWindowOfTheSceneFails() {
        let tree = Snapshot(
            elementType: .application,
            children: [Snapshot(elementType: .window, identifier: "other")]
        )
        XCTAssertThrowsError(
            try ShotElementList.read(
                board: "ios.harness.form",
                host: tree,
                frame: CGRect(x: 0, y: 0, width: 100, height: 100),
                marked: ShotLaunch.Frames(),
                scale: 3
            )
        ) { error in
            XCTAssertTrue(
                "\(error)".contains(ShotLaunch.screen),
                "\(error)"
            )
        }
    }

    func testAFrameLineWithAWordThatIsNoNumberFails() {
        XCTAssertEqual(
            try ShotLaunch.frames(from: "1 2 3 4\nmaterial 5 6 7 8"),
            ShotLaunch.Frames(
                reached: [CGRect(x: 1, y: 2, width: 3, height: 4)],
                materials: [CGRect(x: 5, y: 6, width: 7, height: 8)]
            )
        )
        XCTAssertThrowsError(try ShotLaunch.frames(from: "1 2 junk 3 4"))
    }

    func testASelectionThatPicksNoSceneFails() throws {
        XCTAssertThrowsError(try capture("ios.missing.")) { error in
            XCTAssertTrue(
                "\(error)".contains("no scene the run takes starts with"),
                "\(error)"
            )
        }
    }
}

/// Why a capture failed to shoot a scene, in the capture's words.
private struct SceneFailed: Error, CustomStringConvertible {
    let description: String
}

/// The element list as the checker reads it.
private struct List: Decodable {
    let platform: String
    let size: Size
    let scale: Int
    let elements: [Element]
    let materials: [Bounds]

    struct Size: Decodable, Equatable {
        let width: Double
        let height: Double
    }

    struct Element: Decodable {
        let role: String
        let native: String
        let label: String?
        let value: String?
        let placeholder: String?
        let bounds: Bounds
        let selected: Bool?
        let parent: Int?

        var summary: String {
            "\(role) \(label ?? placeholder ?? "-") \(value ?? "-")"
        }
    }

    struct Bounds: Decodable {
        let x: Double
        let y: Double
        let width: Double
        let height: Double

        var rect: CGRect { CGRect(x: x, y: y, width: width, height: height) }
    }
}

/// A node of an accessibility tree that a test builds by hand.
private final class Snapshot: NSObject, XCUIElementSnapshot {
    let elementType: XCUIElement.ElementType
    let identifier: String
    let frame = CGRect(x: 0, y: 0, width: 100, height: 100)
    let value: Any? = nil
    let title = ""
    let label = ""
    let isEnabled = true
    let horizontalSizeClass = XCUIElement.SizeClass.unspecified
    let verticalSizeClass = XCUIElement.SizeClass.unspecified
    let placeholderValue: String? = nil
    let isSelected = false
    let hasFocus = false
    let children: [XCUIElementSnapshot]
    let dictionaryRepresentation: [XCUIElement.AttributeName: Any] = [:]

    init(
        elementType: XCUIElement.ElementType,
        identifier: String = "",
        children: [XCUIElementSnapshot] = []
    ) {
        self.elementType = elementType
        self.identifier = identifier
        self.children = children
    }
}

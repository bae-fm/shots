import CoreGraphics

/// Why a shot could not be taken.
enum ShotError: Error, CustomStringConvertible {
    /// A variable the checker sets for a capture is unset.
    case unset(String)
    case unknownSelection(String)
    /// Bazel's `TEST_TOTAL_SHARDS` and `TEST_SHARD_INDEX` name no part of
    /// the capture (`ShotPart`).
    case unreadablePart(count: String, index: String)
    case noBoardSize(String)
    case unreadableBoardSize(String)
    /// A field of a scene held the focus and the system keyboard did not show.
    case noKeyboard
    /// The keyboard showed, and the keyboard process did not answer UIKit's
    /// request for what the bar over the keys offers, so the keyboard's height
    /// is not yet known.
    case keyboardUnanswered
    /// UIKit no longer keeps what the host reads to tell the keyboard's height
    /// is known.
    case unreadableKeyboard(String)
    /// A component scene's board is wider or taller than the screen.
    case offScreen(String, CGSize, CGSize)
    /// The shots host app showed no mark for what the UI test waited on.
    case noMark(String)
    /// The UI test's process ended while it shot the scene it names, or
    /// before it shot any when it names none, and xcodebuild started the
    /// test again.
    case restarted(String?)
    /// The shots host app ended, such as by a crash, before it showed a mark
    /// for what the UI test waited on.
    case hostEnded(String)
    /// The shots host app said why it could not list the scenes or show a
    /// scene.
    case hostFailed(String, String)
    case pngEncodingFailed(String)
    /// UIKit drew only part of the window of a scene whose frame is taller
    /// than the screen.
    case incompleteDraw(String)
    /// The shots host app wrote no picture of a scene whose frame is taller
    /// than the screen.
    case noHostPicture(String)
    /// XCUITest gave a toggle a value other than 1 or 0.
    case toggleValue(String)
    /// XCUITest gave a progress bar a value that is no percent.
    case progressValue(String)
    /// The host app's tree held no window with the scene's identifier.
    case noScreenWindow(String)
    /// The scene's element list held other than one element with the label
    /// of one of its touches.
    case touchTarget(ShotTouchTurn, Int)
    /// A scene mark's value names no touch (`ShotTouch.markValue`).
    case touchValue(String)
    /// A line of a scene mark's label gives no frame of what VoiceOver
    /// reaches.
    case reachedLine(String)
    /// The Links rotor of the text it names gave a link with no element.
    case linkWithoutElement(String?)

    var description: String {
        switch self {
        case .unset(let variable):
            "\(variable) is unset: take the shots through builds shots, which "
                + "sets it and its TEST_RUNNER_ copy"
        case .unknownSelection(let prefix):
            "no scene the run takes starts with \(prefix)"
        case .unreadablePart(let count, let index):
            "Bazel names shard \"\(index)\" of \"\(count)\" shards, which is "
                + "no part of the capture"
        case .unreadableBoardSize(let entry):
            "the board sizes hold the unreadable entry \(entry)"
        case .noKeyboard:
            "a field holds the focus and the system keyboard did not come up "
                + "within \(HangGuard.duration)"
        case .keyboardUnanswered:
            "the keyboard came up and did not reach its full height within "
                + "\(HangGuard.duration): the keyboard process gave no answer "
                + "for the bar over the keys"
        case .unreadableKeyboard(let name):
            "UIKit has no \(name) any more, which the harness reads to tell "
                + "the keyboard is at its full height"
        case .noBoardSize(let id):
            "the boards' sizes list none for component scene \(id)"
        case .offScreen(let id, let size, let screen):
            "the board of component scene \(id) is \(points(size)) points, "
                + "wider or taller than the screen's \(points(screen))"
        case .noMark(let what):
            "the shots host app showed no mark for \(what) within "
                + "\(HangGuard.markDuration)"
        case .restarted(let scene):
            "the shots' UI test process ended while it shot "
                + (scene.map { "scene \($0)" } ?? "no scene yet")
                + ", and xcodebuild started the test again, so the capture "
                + "stops instead of taking the shots again; xcodebuild's "
                + "lines before \"Restarting after unexpected exit\" say why "
                + "the process ended"
        case .hostEnded(let what):
            "the shots host app ended before it showed a mark for \(what)"
        case .hostFailed(let what, let why):
            "the shots host app could not show \(what): \(why)"
        case .pngEncodingFailed(let id):
            "failed to PNG-encode scene \(id)"
        case .incompleteDraw(let id):
            "UIKit could not draw all of scene \(id)'s window"
        case .noHostPicture(let id):
            "the shots host app wrote no picture of scene \(id), whose frame "
                + "is taller than the screen"
        case .toggleValue(let value):
            "XCUITest gives a toggle the value \(value), which is neither on "
                + "(1) nor off (0)"
        case .progressValue(let value):
            "XCUITest gives a progress bar the value \(value), which is no "
                + "percent such as 45%"
        case .noScreenWindow(let id):
            "the tree of scene \(id) holds no window with the identifier "
                + "\(ShotLaunch.screen)"
        case .touchTarget(let touch, let count):
            "\(touch) finds \(count) elements with that label in the scene's "
                + "element list, not one"
        case .touchValue(let value):
            "a scene mark's value “\(value)” names no touch"
        case .reachedLine(let line):
            "the shots host app gave \(line) for the frame of an element "
                + "VoiceOver reaches, which is no x, y, width and height"
        case .linkWithoutElement(.some(let text)):
            "the Links rotor of the text “\(text)” gave a link with no element"
        case .linkWithoutElement(nil):
            "the Links rotor of a text with no accessibility label gave a link "
                + "with no element"
        }
    }
}

/// One touch of a scene's touches (`ShotScene.touches`): the scene, the
/// touch's number counted from 1, and the touch.
struct ShotTouchTurn: CustomStringConvertible {
    let scene: String
    let number: Int
    let touch: ShotTouch

    var description: String {
        "touch \(number) of scene \(scene) (\(touch))"
    }
}

/// `size` as `<width>x<height>`, each in points with no fraction when it
/// has none.
private func points(_ size: CGSize) -> String {
    let number = { (value: CGFloat) in
        value.rounded() == value ? "\(Int(value))" : "\(value)"
    }
    return "\(number(size.width))x\(number(size.height))"
}

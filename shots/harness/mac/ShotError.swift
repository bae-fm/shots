import CoreGraphics

/// When the app hands the Mac's key focus on.
enum FocusHandback {
    case launch
    /// The end of the turn of the scene `of` names; `failure` is why the
    /// scene was not captured, when it was not.
    case turn(of: String, failure: (any Error)?)
    /// The capture of the scene `of` names, which takes no turn, once the
    /// scene's own code took the key focus, as an alert that makes its panel
    /// key does.
    case capture(of: String)

    fileprivate var moment: String {
        switch self {
        case .launch: "after its launch"
        case .turn(let id, _): "after scene \(id)'s turn"
        case .capture(let id):
            "after scene \(id) made one of its windows key outside a turn"
        }
    }

    fileprivate var earlierFailure: String {
        switch self {
        case .turn(_, .some(let failure)):
            ". The scene had failed first: \(failure)"
        case .launch, .turn(_, nil), .capture:
            ""
        }
    }
}

/// Why a shot could not be taken.
enum ShotError: Error, CustomStringConvertible {
    /// A variable the checker sets for a capture is unset.
    case unset(String)
    case bitmapAllocationFailed(String)
    case pngEncodingFailed(String)
    /// CoreGraphics exports no `CGWindowListCreateImageFromArray`, which
    /// takes a picture of the app's own windows without the screen recording
    /// permission.
    case noWindowListImage
    /// The window server gave no list of windows or no picture of them.
    case noPicture(String)
    /// The scene still changed between its pictures when the capture's time
    /// ran out; the difference is between the last two pictures over one
    /// backdrop that differed.
    case changedDuringCapture(String, ShotImage.Difference)
    /// `cutOut` refused two pairs of the scene's pictures while the pictures
    /// over each backdrop were alike; the refusal is the second pair's.
    case refusedTwice(
        String,
        ShotImage.Refusal,
        first: ShotImage.Pair,
        second: ShotImage.Pair
    )
    /// The capture's time ran out after `cutOut` refused a pair of the
    /// scene's pictures, before a second pair could confirm the refusal.
    case refusedOnce(String, ShotImage.Refusal, ShotImage.Pair)
    /// The scene's windows, which lie in this frame, leave no part of the
    /// shot display beside them, where the capture reads its backdrop.
    case backdropCovered(String, CGRect)
    /// The window server gives no frame for the scene's window.
    case windowNotListed(String)
    /// The window server did not show a window of the scene in time: the
    /// check that found it, and what the window server and the displays held
    /// then.
    case windowNotDrawn(String, WindowNotDrawn.Check, ShotWindowState)
    /// The window of a scene that needs the key focus never became key;
    /// `focus` is the app macOS named as the front app when the wait ended.
    case windowNotKey(String, focus: FocusHolder)
    /// The app stayed active, so it would take the Mac's key focus as it
    /// shows a window.
    case keyFocusKept(FocusHandback)
    /// The app was active and no app was left to take the key focus: the
    /// app it was to go to was missing or refused it.
    case keyFocusNowhere(FocusHandback)
    /// The scene's windows never drew as the app's front window in use,
    /// its key holder as key and the window under it as main.
    case windowNotInUse(String)
    /// AppKit does not answer the selector, which gives a window the key
    /// appearance without the key focus (`KeyAppearance`).
    case noKeyAppearance(String)
    /// Windows were still up once the scene's own window was closed, and
    /// `after` is why the scene was not captured, when it was not.
    case windowsLeftUp(String, [String], after: (any Error)?)
    /// The scene never reached the state its shot is taken in; `waitingFor`
    /// is the wait that ran out.
    case sceneNeverSettled(String, waitingFor: String)
    /// An overlay scroll bar that shows in the scene has no layer, so the
    /// capture cannot tell whether it faded.
    case scrollBarWithoutLayer(String)
    /// CoreGraphics did not say where the Mac's pointer is.
    case pointerNotRead
    /// CoreGraphics refused to move the Mac's pointer off the shot display.
    case pointerNotMoved(CGError)
    /// The Mac's pointer is on the shot display, which is the Mac's main
    /// display, so there is no other display to move it to.
    case shotDisplayIsMain
    case noContentView(String)
    case noFrameView(String)
    case windowTooLarge(
        String,
        content: CGSize,
        window: CGSize,
        shown: CGSize,
        room: CGSize
    )
    case unknownSelection(String)
    /// Bazel's `TEST_TOTAL_SHARDS` and `TEST_SHARD_INDEX` name no part of
    /// the capture (`ShotPart`).
    case unreadablePart(count: String, index: String)
    case noBoardSize(String)
    case unreadableBoardSize(String)
    /// The process's launch arguments set no multicolour accent; the value
    /// they set, if any.
    case accentNotMulticolor(String?)

    /// The pairs of pictures that `cutOut` refused, in the order they were
    /// taken, when a refusal is why the scene was not captured: this error,
    /// or the earlier failure it carries. Empty for any other failure.
    var refusedPairs: [ShotImage.Pair] {
        switch self {
        case .refusedTwice(_, _, let first, let second):
            return [first, second]
        case .refusedOnce(_, _, let pair):
            return [pair]
        case .windowsLeftUp(_, _, after: .some(let failure)),
            .keyFocusKept(.turn(_, .some(let failure))),
            .keyFocusNowhere(.turn(_, .some(let failure))):
            guard let failure = failure as? ShotError else { return [] }
            return failure.refusedPairs
        default:
            return []
        }
    }

    var description: String {
        switch self {
        case .unset(let variable):
            "\(variable) is unset: take the shots with builds shots take, "
                + "which sets it"
        case .unreadableBoardSize(let entry):
            "the board sizes hold the unreadable entry \(entry)"
        case .bitmapAllocationFailed(let id):
            "failed to allocate the capture bitmap for scene \(id)"
        case .pngEncodingFailed(let id):
            "failed to PNG-encode scene \(id)"
        case .noWindowListImage:
            "CoreGraphics has no CGWindowListCreateImageFromArray, so no "
                + "scene's windows can be pictured without asking for the "
                + "screen recording permission"
        case .noPicture(let id):
            "the window server gave no picture of scene \(id)'s windows"
        case .changedDuringCapture(let id, let difference):
            "scene \(id) kept changing while its pictures were taken, until "
                + "the capture's time ran out: the last two pictures over one "
                + "backdrop that differed did so in \(difference)"
        case .refusedTwice(let id, let refusal, _, _):
            "scene \(id) cannot be cut out of its backdrop: \(refusal), and "
                + "a second pair of pictures showed the same"
        case .refusedOnce(let id, let refusal, _):
            "scene \(id) ran out of the capture's time before a second pair "
                + "of pictures could confirm that it cannot be cut out of its "
                + "backdrop: \(refusal)"
        case .backdropCovered(let id, let frame):
            "scene \(id)'s windows reach over the frame \(frame), which "
                + "leaves no part of the shot display beside them, where the "
                + "capture reads its backdrop"
        case .windowNotListed(let id):
            "the window server gives no frame for scene \(id)'s window"
        case .windowNotDrawn(let id, .notVisible(let frame), let state):
            "macOS did not mark scene \(id)'s window with AppKit frame "
                + "\(frame) as visible before the capture's time ran out. "
                + "\(state.description)"
        case .windowNotDrawn(let id, .offScreen(let frame), let state):
            "the window server shows scene \(id)'s window with frame "
                + "\(frame), off the screen or empty. \(state.description)"
        case .windowNotDrawn(let id, .visibleLate, let state):
            "the wait for the window server to show scene \(id)'s windows "
                + "ran out, and each of them read as visible after it. "
                + "\(state.description)"
        case .windowNotKey(let id, .other(.some(let name), let pid)):
            "\(name) (pid \(pid)) kept the focus, so scene \(id) would draw "
                + "inactive"
        case .windowNotKey(let id, .other(nil, let pid)):
            "an app with no name (pid \(pid)) kept the focus, so scene \(id) "
                + "would draw inactive"
        case .windowNotKey(let id, .thisApp):
            "the shot test is the front app, but scene \(id)'s window never "
                + "became key, so it would draw inactive"
        case .windowNotKey(let id, .noApp):
            "macOS names no front app, and scene \(id)'s window never became "
                + "key, so it would draw inactive"
        case .keyFocusKept(let handback):
            "the shots app stayed active \(handback.moment), so it would "
                + "take the Mac's key focus as it shows a window"
                + handback.earlierFailure
        case .keyFocusNowhere(let handback):
            "the shots app was active \(handback.moment), and the app to "
                + "give the key focus to (the app that was in front, or "
                + "Finder) is not running or did not take it"
                + handback.earlierFailure
        case .windowNotInUse(let id):
            "AppKit kept taking the key or main appearance from scene \(id)'s "
                + "windows, so the scene would draw inactive"
        case .noKeyAppearance(let selector):
            "AppKit has no \(selector), so no scene can draw as the key "
                + "window without taking the Mac's key focus"
        case .windowsLeftUp(let id, let windows, let failure):
            "scene \(id) left these windows up: "
                + windows.joined(separator: "; ")
                + (failure.map { ". The scene had failed first: \($0)" } ?? "")
        case .sceneNeverSettled(let id, let waitingFor):
            "scene \(id) was still waiting for \(waitingFor) when its "
                + "time ran out (\(HangGuard.duration) for a wait, "
                + "\(HangGuard.sceneDuration) for all of them), so no shot "
                + "was taken"
        case .scrollBarWithoutLayer(let id):
            "an overlay scroll bar of scene \(id) has no layer, so the capture "
                + "cannot tell whether it faded"
        case .pointerNotRead:
            "CoreGraphics did not say where the Mac's pointer is, so a scene "
                + "could draw the hover of a view under it"
        case .pointerNotMoved(let error):
            "CoreGraphics refused to move the Mac's pointer off the shot "
                + "display (error \(error.rawValue)), so a scene could draw "
                + "the hover of the view under it"
        case .shotDisplayIsMain:
            "the Mac's pointer is on the shot display, which is the Mac's "
                + "main display. builds leases no main display to a test: read "
                + "builds-displays.log on this Mac"
        case .noContentView(let id):
            "scene \(id)'s window has no content view"
        case .noFrameView(let id):
            "scene \(id)'s window has no frame view"
        case .windowTooLarge(
            let id,
            let content,
            let window,
            let shown,
            let room
        ):
            "scene \(id) asks for \(content) points of content, and its "
                + "window of \(window) points shows \(shown) of it, on a shot "
                + "display with room for \(room) points"
        case .noBoardSize(let id):
            "the boards' sizes list none for component scene \(id)"
        case .accentNotMulticolor(let value):
            "the shots test's host launched with "
                + (value.map { "AppleAccentColor \($0)" }
                    ?? "no AppleAccentColor argument")
                + ", so its controls would draw the host's accent: launch it "
                + "with \(ShotAccent.launchArgument), the multicolour accent"
        case .unknownSelection(let prefix):
            "no scene the run takes starts with \(prefix)"
        case .unreadablePart(let count, let index):
            "Bazel names shard \"\(index)\" of \"\(count)\" shards, which is "
                + "no part of the capture"
        }
    }
}

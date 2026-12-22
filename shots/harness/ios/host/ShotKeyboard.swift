import Observation
import UIKit

/// The system keyboard over the host's windows. A scene whose field holds the
/// focus brings it up, and the host shoots the scene once it is up at its full
/// height. The keyboard goes down once the host takes the scene down; the next
/// scene waits for it to be down, so that its shot holds none of it.
@MainActor
@Observable
final class ShotKeyboard {
    /// Up from when the keyboard has shown until it starts to hide.
    /// With animations off, the keyboard posts no notification that it
    /// has hidden, and it is off the screen by the next scene's shot.
    private(set) var isUp = false

    /// Whether UIKit still waits for the keyboard process's answer about the
    /// bar over the keys.
    @ObservationIgnored
    private let awaitsKeyboardProcess: @MainActor () throws -> Bool

    @ObservationIgnored
    private var observers: [any NSObjectProtocol] = []

    /// The host gives UIKit's own `center` and `uikitAwaitsKeyboardProcess`;
    /// a test gives its own, and so decides when the keyboard shows and when
    /// the keyboard process answers.
    init(
        center: NotificationCenter,
        awaitsKeyboardProcess: @escaping @MainActor () throws -> Bool
    ) {
        self.awaitsKeyboardProcess = awaitsKeyboardProcess
        let watch = { (name: Notification.Name, up: Bool) in
            center.addObserver(forName: name, object: nil, queue: .main) {
                [weak self] _ in
                MainActor.assumeIsolated { self?.isUp = up }
            }
        }
        observers = [
            watch(UIResponder.keyboardDidShowNotification, true),
            watch(UIResponder.keyboardWillHideNotification, false),
        ]
    }

    /// Returns once the keyboard is down.
    func down() async throws {
        try await Wait.until { !isUp }
    }

    /// Returns once the keyboard is up at its full height over `window`, or at
    /// once when no field of `window` brings it up.
    func settled(over window: UIWindow) async throws {
        do {
            try await Wait.untilLaidOut(window) {
                try isSettled(over: window)
            }
        }
        catch is Wait.TimedOut {
            throw isUp ? ShotError.keyboardUnanswered : ShotError.noKeyboard
        }
    }

    /// Whether no field of `window` brings up the keyboard, or the keyboard is
    /// up at its full height.
    func isSettled(over window: UIWindow) throws -> Bool {
        guard Self.bringsUpKeyboard(window) else { return true }
        return try isUp && !awaitsKeyboardProcess()
    }

    /// Whether `view` or a view below it holds the focus and takes its input
    /// from the system keyboard: not from an input view of its own, and not a
    /// text view the person cannot edit.
    private static func bringsUpKeyboard(_ view: UIView) -> Bool {
        if view.isFirstResponder {
            return view is any UIKeyInput && view.inputView == nil
                && (view as? UITextView)?.isEditable != false
        }
        return view.subviews.contains(where: bringsUpKeyboard)
    }

    /// Whether UIKit still waits for the keyboard process to answer its request
    /// for what the bar over the keys offers. Only that answer gives the bar's
    /// height: a secure field's keyboard shows without the bar, and grows by it
    /// once the answer comes, which moves what is laid out above the keyboard.
    /// UIKit posts nothing that tells an answer is still to come, so this reads
    /// the request UIKit keeps while it waits.
    static func uikitAwaitsKeyboardProcess() throws -> Bool {
        let type = NSClassFromString("UIKeyboardImpl") as? NSObject.Type
        let active = NSSelectorFromString("activeInstance")
        guard let type, type.responds(to: active),
            let keyboard = type.perform(active)?.takeUnretainedValue()
        else {
            throw ShotError.unreadableKeyboard("UIKeyboardImpl.activeInstance")
        }
        guard
            let manager = try value(of: "_keyboardStateManager", in: keyboard)
        else {
            throw ShotError.unreadableKeyboard("_keyboardStateManager")
        }
        let request = try value(
            of: "_currentCandidateRequest",
            in: manager as AnyObject
        )
        return request != nil
    }

    /// The object in the instance variable `name` of `object`.
    private static func value(
        of name: String,
        in object: AnyObject
    ) throws -> Any? {
        guard
            let variable = class_getInstanceVariable(
                object_getClass(object),
                name
            )
        else {
            throw ShotError.unreadableKeyboard(name)
        }
        return object_getIvar(object, variable)
    }
}

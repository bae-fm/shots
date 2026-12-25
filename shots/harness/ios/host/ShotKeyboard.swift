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

    /// Whether the keyboard will still grow by the bar over the keys, which
    /// waits for AutoFill's offer.
    @ObservationIgnored
    private let awaitsAutoFill: @MainActor () throws -> Bool

    @ObservationIgnored
    private var observers: [any NSObjectProtocol] = []

    /// The host gives UIKit's own `center` and `uikitAwaitsAutoFill`;
    /// a test gives its own, and so decides when the keyboard shows and when
    /// AutoFill makes its offer.
    init(
        center: NotificationCenter,
        awaitsAutoFill: @escaping @MainActor () throws -> Bool
    ) {
        self.awaitsAutoFill = awaitsAutoFill
        observers = [
            watch(
                UIResponder.keyboardDidShowNotification,
                from: center,
                up: true
            ),
            watch(
                UIResponder.keyboardWillHideNotification,
                from: center,
                up: false
            ),
        ]
    }

    /// An observer that sets `isUp` to `up` each time `center` posts `name`.
    private func watch(
        _ name: Notification.Name,
        from center: NotificationCenter,
        up: Bool
    ) -> any NSObjectProtocol {
        center.addObserver(forName: name, object: nil, queue: .main) {
            [weak self] _ in
            MainActor.assumeIsolated { self?.isUp = up }
        }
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
            throw isUp ? ShotError.noAutoFillOffer : ShotError.noKeyboard
        }
    }

    /// Whether no field of `window` brings up the keyboard, or the keyboard is
    /// up at its full height.
    func isSettled(over window: UIWindow) throws -> Bool {
        guard Self.bringsUpKeyboard(window) else { return true }
        return try isUp && !awaitsAutoFill()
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

    /// Whether UIKit keeps the bar over the keys closed until AutoFill offers a
    /// password for the field that holds the focus. The keyboard of such a
    /// field, one for a password or a user name, can show without the bar, and
    /// grows by it once the offer comes, which moves what is laid out above the
    /// keyboard. UIKit opens or closes the bar of every other field by the
    /// field's traits alone, before the keyboard shows: a field for a one-time
    /// code or a card, and one for contact details, such as an email address,
    /// need AutoFill too, and their bar does not wait for it. UIKit posts
    /// nothing that tells an offer is still to come, so this reads what UIKit's
    /// own choice to show the bar reads
    /// (`UIPredictionViewController.isVisibleForInputDelegate:inputViews:`).
    ///
    /// UIKit's request to the keyboard process (`_currentCandidateRequest`)
    /// does not tell it: the keyboard process never answers the request of a
    /// contact field that has text and no suggestion.
    static func uikitAwaitsAutoFill() throws -> Bool {
        let type = NSClassFromString("UIKeyboardImpl") as? NSObject.Type
        let active = NSSelectorFromString("activeInstance")
        guard let type, type.responds(to: active),
            let keyboard = type.perform(active)?.takeUnretainedValue()
                as? NSObject
        else {
            throw ShotError.unreadableKeyboard("UIKeyboardImpl.activeInstance")
        }
        let needs = { (trait: String) -> Bool in
            try value(of: "textInputTraitsNeed\(trait)", in: keyboard)
        }
        guard try needs("Autofill"), try !needs("OneTimeCode"),
            try !needs("ContactAutoFill")
        else { return false }
        let offers: NSObject = try value(
            of: "autocorrectionController",
            in: keyboard
        )
        return try !value(of: "hasAutofillCandidates", in: offers)
    }

    /// What the method `name` of `object`, which takes no argument, returns.
    private static func value<Value>(
        of name: String,
        in object: NSObject
    ) throws -> Value {
        guard object.responds(to: NSSelectorFromString(name)),
            let value = object.value(forKey: name) as? Value
        else {
            throw ShotError.unreadableKeyboard(name)
        }
        return value
    }
}

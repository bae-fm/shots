import UIKit
import XCTest

@testable import ShotHarnessHost

@MainActor
final class ShotKeyboardTests: XCTestCase {
    /// The window a test focuses its fields in.
    private struct Screen {
        let window: UIWindow
        /// Fills the window down to the keyboard, as a scene's content does.
        let aboveKeyboard: UIView
    }

    private var screen: Screen!

    override func setUp() async throws {
        let scene = try XCTUnwrap(
            UIApplication.shared.connectedScenes.first as? UIWindowScene
        )
        let window = UIWindow(windowScene: scene)
        let controller = UIViewController()
        window.rootViewController = controller
        let aboveKeyboard = UIView()
        aboveKeyboard.translatesAutoresizingMaskIntoConstraints = false
        let view = try XCTUnwrap(controller.view)
        view.addSubview(aboveKeyboard)
        NSLayoutConstraint.activate([
            aboveKeyboard.topAnchor.constraint(equalTo: view.topAnchor),
            aboveKeyboard.widthAnchor.constraint(equalTo: view.widthAnchor),
            aboveKeyboard.bottomAnchor.constraint(
                equalTo: view.keyboardLayoutGuide.topAnchor
            ),
        ])
        window.makeKeyAndVisible()
        screen = Screen(window: window, aboveKeyboard: aboveKeyboard)
    }

    override func tearDown() async throws {
        screen.window.endEditing(true)
        screen.window.isHidden = true
        screen = nil
    }

    /// The keyboard shows after the scene started to wait for it, and
    /// AutoFill makes its offer once the host has asked for it: the scene
    /// settles once both happened.
    func testASceneSettlesOnceALateKeyboardIsAtItsFullHeight() async throws {
        let center = NotificationCenter()
        var asked = 0
        var offered = false
        let keyboard = ShotKeyboard(center: center) {
            asked += 1
            // The offer arrives as work that wakes the main run loop.
            if asked == 1 { DispatchQueue.main.async { offered = true } }
            return !offered
        }
        try focus(UITextField())
        // Runs once this test suspends, so in the scene's wait.
        Task {
            center.post(
                name: UIResponder.keyboardDidShowNotification,
                object: nil
            )
        }

        try await settle(keyboard)

        XCTAssertGreaterThanOrEqual(asked, 2)
    }

    /// The keyboard process never answers UIKit's request for what the bar
    /// offers an email field that has text, and the keyboard shows at its
    /// full height without that answer. A password field's keyboard grows by
    /// the bar once AutoFill makes its offer. Both scenes settle, and only the
    /// password's with the bar.
    func testAKeyboardSettlesWithTheBarOnlyWhereAutoFillOpensIt() async throws {
        let keyboard = ShotKeyboard(
            center: .default,
            awaitsAutoFill: ShotKeyboard.uikitAwaitsAutoFill
        )
        let email = UITextField()
        email.textContentType = .emailAddress
        email.keyboardType = .emailAddress
        email.autocorrectionType = .no
        email.text = "dan@example.com"
        try focus(email)
        try await settle(keyboard)
        let aboveKeys = screen.aboveKeyboard.frame.height

        screen.window.endEditing(true)
        try await keyboard.down()
        let password = UITextField()
        password.isSecureTextEntry = true
        password.text = "abcdefgh"
        try focus(password)
        try await settle(keyboard)

        XCTAssertLessThan(aboveKeys, screen.window.bounds.height)
        XCTAssertLessThan(screen.aboveKeyboard.frame.height, aboveKeys)
    }

    /// Shows `field` in the window and gives it the focus.
    private func focus(_ field: UITextField) throws {
        let view = try XCTUnwrap(screen.window.rootViewController?.view)
        view.addSubview(field)
        XCTAssertTrue(field.becomeFirstResponder())
    }

    private func settle(_ keyboard: ShotKeyboard) async throws {
        try await ShotRenderer.settle(
            screen.window,
            host: try XCTUnwrap(screen.window.rootViewController?.view),
            keyboard: keyboard,
            until: { true },
            drawn: { _ in true }
        )
    }
}

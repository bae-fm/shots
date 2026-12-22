import UIKit
import XCTest

@testable import ShotHarnessHost

@MainActor
final class ShotKeyboardTests: XCTestCase {
    private var window: UIWindow!
    /// Fills the window down to the keyboard, as a scene's content does.
    private var aboveKeyboard: UIView!

    override func setUp() async throws {
        let scene = try XCTUnwrap(
            UIApplication.shared.connectedScenes.first as? UIWindowScene
        )
        window = UIWindow(windowScene: scene)
        let controller = UIViewController()
        window.rootViewController = controller
        aboveKeyboard = UIView()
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
    }

    override func tearDown() async throws {
        window.endEditing(true)
        window.isHidden = true
        window = nil
        aboveKeyboard = nil
    }

    /// The keyboard shows after the scene started to wait for it, and
    /// AutoFill has made its offer only the third time the host asks: the
    /// scene settles once both happened.
    func testASceneSettlesOnceALateKeyboardIsAtItsFullHeight() async throws {
        let center = NotificationCenter()
        var asked = 0
        let keyboard = ShotKeyboard(center: center) {
            asked += 1
            return asked < 3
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

        XCTAssertGreaterThanOrEqual(asked, 3)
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
        let aboveKeys = aboveKeyboard.frame.height

        window.endEditing(true)
        try await keyboard.down()
        let password = UITextField()
        password.isSecureTextEntry = true
        password.text = "abcdefgh"
        try focus(password)
        try await settle(keyboard)

        XCTAssertLessThan(aboveKeys, window.bounds.height)
        XCTAssertLessThan(aboveKeyboard.frame.height, aboveKeys)
    }

    /// Shows `field` in the window and gives it the focus.
    private func focus(_ field: UITextField) throws {
        let view = try XCTUnwrap(window.rootViewController?.view)
        view.addSubview(field)
        XCTAssertTrue(field.becomeFirstResponder())
    }

    private func settle(_ keyboard: ShotKeyboard) async throws {
        try await ShotRenderer.settle(
            window,
            host: try XCTUnwrap(window.rootViewController?.view),
            keyboard: keyboard,
            until: { true },
            drawn: { _ in true }
        )
    }
}

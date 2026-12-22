import UIKit
import XCTest

@testable import ShotHarnessHost

@MainActor
final class ShotKeyboardTests: XCTestCase {
    /// The keyboard shows after the scene started to wait for it, and the
    /// keyboard process has answered only the third time the host asks: the
    /// scene settles once both happened.
    func testASceneSettlesOnceALateKeyboardIsAtItsFullHeight() async throws {
        let scene = try XCTUnwrap(
            UIApplication.shared.connectedScenes.first as? UIWindowScene
        )
        let window = UIWindow(windowScene: scene)
        let controller = UIViewController()
        let field = UITextField()
        controller.view.addSubview(field)
        window.rootViewController = controller
        window.makeKeyAndVisible()
        defer {
            window.endEditing(true)
            window.isHidden = true
        }
        XCTAssertTrue(field.becomeFirstResponder())
        let center = NotificationCenter()
        var asked = 0
        let keyboard = ShotKeyboard(center: center) {
            asked += 1
            return asked < 3
        }
        // Runs once this test suspends, so in the scene's wait.
        Task {
            center.post(
                name: UIResponder.keyboardDidShowNotification,
                object: nil
            )
        }

        try await ShotRenderer.settle(
            window,
            host: controller.view,
            keyboard: keyboard,
            until: { true },
            drawn: { _ in true }
        )

        XCTAssertGreaterThanOrEqual(asked, 3)
    }
}

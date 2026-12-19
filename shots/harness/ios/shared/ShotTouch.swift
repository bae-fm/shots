/// One touch of a scene (`ShotScene.touches`): how the UI test touches the
/// element, and the label of the element, which the scene's element list
/// holds once. A scene names a tap as the label alone (`"View"`), and a
/// press and hold as `.hold("Track 3")`.
struct ShotTouch: Equatable, ExpressibleByStringLiteral,
    CustomStringConvertible
{
    enum Gesture: String {
        case tap
        /// A finger held on the element for a second, longer than a long
        /// press waits, which opens what a long press opens, such as a
        /// row's menu.
        case hold
    }

    let gesture: Gesture
    let label: String

    init(_ gesture: Gesture, _ label: String) {
        self.gesture = gesture
        self.label = label
    }

    init(stringLiteral label: String) {
        self.init(.tap, label)
    }

    static func hold(_ label: String) -> ShotTouch {
        ShotTouch(.hold, label)
    }

    /// The touch as a mark's value gives it: the gesture, a space and the
    /// label.
    var markValue: String { "\(gesture.rawValue) \(label)" }

    /// The touch that a mark's value gives (`markValue`); fails on a value
    /// of another form.
    init(markValue value: String) throws {
        guard let space = value.firstIndex(of: " "),
            let gesture = Gesture(rawValue: String(value[..<space]))
        else {
            throw ShotError.touchValue(value)
        }
        self.init(gesture, String(value[value.index(after: space)...]))
    }

    var description: String {
        switch gesture {
        case .tap: "tap “\(label)”"
        case .hold: "press and hold “\(label)”"
        }
    }
}

import AppKit
import ApplicationServices
import CoreGraphics
import Foundation

private let treeLogger = ShotLog("AccessibilityTree")

/// The accessibility tree of one of this process's own windows, read the way
/// an assistive client reads it: through the accessibility API.
///
/// SwiftUI builds its elements (texts, buttons, toggles, pop-ups) only for a
/// client of the accessibility API; the hosting view's own
/// `accessibilityChildren()` lists none of them. A process may query its own
/// windows without the accessibility permission. The API answers such a
/// request on the calling thread, so the read runs on the main actor, where
/// SwiftUI evaluates view bodies (a body that is main-actor isolated traps
/// when evaluated anywhere else).
///
/// A window can hold elements of another process, such as the views a system
/// service draws in it. They are not this window's to read: the full read and
/// the lookup of one control leave each out, with the elements it holds.
struct AccessibilityTree: Sendable {
    /// The words' look as the tree gives it: the font's name (which names
    /// the weight), its family where the tree gives one, its size in points,
    /// and the colour, which words that set none of their own leave out.
    struct TextStyle: Sendable {
        let fontName: String
        let family: String?
        let size: Double
        let color: Color?
    }

    /// A colour as sRGB, each channel 0 to 1.
    struct Color: Sendable {
        let red: Double
        let green: Double
        let blue: Double
        let alpha: Double
    }

    enum Value: Sendable {
        case text(String)
        case number(Double)
    }

    /// One element, with its box in points from the window's top-left.
    struct Node: Sendable {
        let role: String
        let subrole: String?
        let title: String?
        let description: String?
        /// The words of the element this one names itself by
        /// (`AXTitleUIElement`), such as the label beside a pop-up.
        /// VoiceOver reads them as the name of a control that has no title or
        /// description of its own.
        var titleElementWords: String?
        let placeholder: String?
        let value: Value?
        let x: Double
        let y: Double
        let width: Double
        let height: Double
        let enabled: Bool
        let selected: Bool?
        let focused: Bool?
        /// The words a text field's selection holds; nil when it selects
        /// none, and for every other role.
        let selection: String?
        let style: TextStyle?
        /// The index in `nodes` of the element that holds this one.
        let parent: Int?
        /// For a static text, the box of its words alone, as the tree gives
        /// the bounds of the text's whole range. The element's own box is
        /// its container's when it is the container's only child.
        var wordsBox: CGRect?
        /// Whether the element is the text that Live Text read in a picture.
        var isPictureText = false
    }

    /// The window's elements, each before the ones it holds, in the order an
    /// assistive client reads them. The window itself is not one.
    let nodes: [Node]

    /// The subroles of a window's close, minimise, zoom and full screen
    /// buttons.
    static let windowButtons: Set<String> = [
        NSAccessibility.Subrole.closeButton.rawValue,
        NSAccessibility.Subrole.minimizeButton.rawValue,
        NSAccessibility.Subrole.zoomButton.rawValue,
        NSAccessibility.Subrole.fullScreenButton.rawValue,
    ]

    /// The tree of `window`.
    @MainActor
    static func read(of window: NSWindow, subject: String) throws -> Self {
        try reading(window, subject: subject) { reader, listed in
            try reader.add(heldBy: listed)
            return Self(nodes: reader.nodes)
        }
    }

    /// The first enabled control of `role` in `window`, in the order of
    /// `read`, for which `matches` holds of one of its names: its title,
    /// its description or the words of its title element; nil when the
    /// window lists none. The control's `parent` is nil, since the lookup
    /// lists no other element.
    ///
    /// The lookup reads of each element it passes its role, the elements it
    /// holds and, of one of `role`, its names, and stops at the control: an
    /// element that refuses anything else, such as its position, fails
    /// `read` but not the lookup.
    @MainActor
    static func control(
        of window: NSWindow,
        role: String,
        subject: String,
        named matches: (String) -> Bool
    ) throws -> Node? {
        try reading(window, subject: subject) { reader, listed in
            try reader.control(heldBy: listed, role: role, named: matches)
        }
    }

    /// What `read` gives of the element listed for `window`, with a reader that
    /// tells apart the field that takes the typed keys and the text in
    /// pictures by the marks they carry until `read` returns.
    @MainActor
    private static func reading<Found>(
        _ window: NSWindow,
        subject: String,
        _ read: (inout Reader, AXUIElement) throws -> Found
    ) throws -> Found {
        let listed = try listedWindow(window, subject: subject)
        let typing = TypingField.find(in: window).map { ReadMark($0) }
        defer { typing?.remove() }
        let pictureTexts = try PictureText.areas(in: window, subject: subject)
            .map { ReadMark($0) }
        defer { for text in pictureTexts { text.remove() } }
        var reader = Reader(
            origin: listed.origin,
            subject: subject,
            typingField: typing?.token,
            pictureTexts: Set(pictureTexts.map(\.token))
        )
        return try read(&reader, listed.element)
    }

    struct Reader {
        let origin: CGPoint
        /// What the tree is read for, which an error names.
        let subject: String
        /// The identifier of the field that takes the keys typed in the
        /// window drawn as key (`TypingField`), which the read lists as
        /// focused.
        let typingField: String?
        /// The identifiers of the text areas that hold the text in a picture
        /// (`PictureText`).
        let pictureTexts: Set<String>
        var nodes: [Node] = []

        /// Lists the elements `top` holds, at any depth.
        mutating func add(heldBy top: AXUIElement) throws {
            try Self.walk(
                heldBy: top,
                under: [],
                passing: Int?.none,
                subject: subject
            ) { element, parents, parent in
                // An element the tree gives an infinite position has no box
                // to list, and JSON has no infinity to write one as.
                // The elements it holds are listed under its parent.
                if let frame = try Self.frame(of: element), !frame.isFinite {
                    return .enter(parent)
                }
                let index = nodes.count
                let node = try node(
                    of: element,
                    under: parents,
                    parent: parent
                )
                nodes.append(node)
                return Self.isWindowButton(subrole: node.subrole)
                    ? .leaveHeld : .enter(index)
            }
        }

        /// The first control under `top` that
        /// `AccessibilityTree.control(of:role:subject:named:)` looks up.
        mutating func control(
            heldBy top: AXUIElement,
            role wanted: String,
            named matches: (String) -> Bool
        ) throws -> Node? {
            var found: Node?
            try Self.walk(
                heldBy: top,
                under: [],
                passing: (),
                subject: subject
            ) { element, parents, _ in
                let role = try Self.string(element, kAXRoleAttribute)
                if role == wanted,
                    try Self.names(of: element).contains(where: matches),
                    try Self.enabled(element),
                    // As in `add`, an infinite position is no box.
                    try Self.frame(of: element)?.isFinite != false
                {
                    found = try node(of: element, under: parents, parent: nil)
                    return .stop
                }
                // Only a button can be a window button.
                if role == kAXButtonRole,
                    Self.isWindowButton(
                        subrole: try Self.string(element, kAXSubroleAttribute)
                    )
                {
                    return .leaveHeld
                }
                return .enter(())
            }
            return found
        }

        /// What a walk does after it visits an element.
        enum Step<Passed> {
            /// Visits the elements it holds, and passes them `Passed`.
            case enter(Passed)
            case leaveHeld
            case stop
        }

        /// Visits the elements `element` holds, each before the ones it
        /// holds, until `visit` stops the walk; true when it did. `visit`
        /// takes an element, the elements that hold it from the window down,
        /// and what the visit of the one that holds it passed. A read that
        /// fails names the element it was made of.
        @discardableResult
        private static func walk<Passed>(
            heldBy element: AXUIElement,
            under parents: [AXUIElement],
            passing passed: Passed,
            subject: String,
            _ visit: (AXUIElement, [AXUIElement], Passed) throws -> Step<Passed>
        ) throws -> Bool {
            let held = try naming(element, under: parents, subject: subject) {
                try children(of: element, subject: subject)
            }
            let path = parents + [element]
            for child in held {
                let step = try naming(child, under: path, subject: subject) {
                    try visit(child, path, passed)
                }
                switch step {
                case .enter(let next):
                    if try walk(
                        heldBy: child,
                        under: path,
                        passing: next,
                        subject: subject,
                        visit
                    ) {
                        return true
                    }
                case .leaveHeld: continue
                case .stop: return true
                }
            }
            return false
        }

        /// What `read` gives. When a read of an attribute fails in it, the
        /// error names `element`, which `parents` hold.
        static func naming<Result>(
            _ element: AXUIElement,
            under parents: [AXUIElement],
            subject: String,
            _ read: () throws -> Result
        ) throws -> Result {
            do {
                return try read()
            }
            catch var failure as AccessibilityTree.ReadError.AttributeFailure {
                failure.element = described(element, under: parents)
                failure.subject = subject
                throw failure
            }
        }

        /// The full-screen button holds the view of its menu, which the
        /// window-button service draws. That service answers for the view's
        /// elements, and before it answers it may ask this process's main
        /// thread, where the read runs: each would then wait for the other
        /// until the API's timeout. A walk enters no window button.
        private static func isWindowButton(subrole: String?) -> Bool {
            subrole.map(AccessibilityTree.windowButtons.contains) == true
        }

        /// The names an element goes by, which a lookup matches.
        private static func names(of element: AXUIElement) throws -> [String] {
            [
                try string(element, kAXTitleAttribute),
                try string(element, kAXDescriptionAttribute),
                try titleElementWords(of: element),
            ]
            .compactMap { $0 }
        }

        /// An element with no enabled attribute, such as a group, cannot be
        /// turned off, and VoiceOver reads it as enabled.
        private static func enabled(_ element: AXUIElement) throws -> Bool {
            try bool(element, kAXEnabledAttribute) ?? true
        }

        private func node(
            of element: AXUIElement,
            under parents: [AXUIElement],
            parent: Int?
        ) throws -> Node {
            guard let frame = try Self.frame(of: element),
                let role = try Self.string(element, kAXRoleAttribute)
            else {
                throw AccessibilityTree.ReadError.noFrameOrRole(
                    subject,
                    element: Self.described(element, under: parents)
                )
            }
            let value = try Self.value(element)
            let title = try Self.string(element, kAXTitleAttribute)
            let description = try Self.string(
                element,
                kAXDescriptionAttribute
            )
            let words = Node.textWords(
                role: role,
                value: value,
                name: description ?? title
            )
            return Node(
                role: role,
                subrole: try Self.string(element, kAXSubroleAttribute),
                title: title,
                description: description,
                titleElementWords: try Self.titleElementWords(of: element),
                placeholder: try Self.string(
                    element,
                    kAXPlaceholderValueAttribute
                ),
                value: value,
                x: frame.minX - origin.x,
                y: frame.minY - origin.y,
                width: frame.width,
                height: frame.height,
                enabled: try Self.enabled(element),
                selected: try Self.bool(element, kAXSelectedAttribute),
                focused: try focused(element, role: role),
                selection: Self.textFieldRoles.contains(role)
                    ? try Self.string(element, kAXSelectedTextAttribute) : nil,
                style: try Self.style(
                    of: element,
                    role: role,
                    words: words
                ),
                parent: parent,
                wordsBox:
                    try Self.wordsBox(of: element, words: words)
                    .map { $0.offsetBy(dx: -origin.x, dy: -origin.y) },
                isPictureText: try isPictureText(element, role: role)
            )
        }

        /// Whether `element` holds the keyboard focus: the accessibility API
        /// says so of a field only in the key window, and the read says so
        /// of the field that takes the keys typed in the window drawn as key.
        private func focused(
            _ element: AXUIElement,
            role: String
        ) throws -> Bool? {
            let reported = try Self.bool(element, kAXFocusedAttribute)
            guard let typingField, Self.textFieldRoles.contains(role),
                try Self.string(element, kAXIdentifierAttribute) == typingField
            else { return reported }
            return true
        }

        private func isPictureText(
            _ element: AXUIElement,
            role: String
        ) throws -> Bool {
            guard !pictureTexts.isEmpty, role == kAXTextAreaRole,
                let identifier = try Self.string(
                    element,
                    kAXIdentifierAttribute
                )
            else { return false }
            return pictureTexts.contains(identifier)
        }

        /// The roles of the fields a person types text into, which can hold a
        /// text selection.
        private static let textFieldRoles: Set<String> = [
            kAXTextFieldRole, kAXTextAreaRole, kAXComboBoxRole,
        ]

        static func frame(of element: AXUIElement) throws -> CGRect? {
            var point = CGPoint.zero
            var size = CGSize.zero
            guard
                let position = try attribute(element, kAXPositionAttribute),
                let extent = try attribute(element, kAXSizeAttribute),
                CFGetTypeID(position) == AXValueGetTypeID(),
                CFGetTypeID(extent) == AXValueGetTypeID(),
                AXValueGetValue(
                    unsafeDowncast(position, to: AXValue.self),
                    .cgPoint,
                    &point
                ),
                AXValueGetValue(
                    unsafeDowncast(extent, to: AXValue.self),
                    .cgSize,
                    &size
                )
            else { return nil }
            return CGRect(origin: point, size: size)
        }

        /// What `element` holds under `name`: nil when it has no such
        /// attribute or the attribute holds no value, and an error when the
        /// read fails.
        fileprivate static func attribute(
            _ element: AXUIElement,
            _ name: String
        ) throws -> CFTypeRef? {
            var result: CFTypeRef?
            let status = AXUIElementCopyAttributeValue(
                element,
                name as CFString,
                &result
            )
            switch status {
            case .success:
                return result
            case .attributeUnsupported, .noValue:
                return nil
            case .failure where try refuses(element, name):
                treeLogger.debug(
                    "No \(name) for \(described(element)): error \(status.rawValue)"
                )
                return nil
            default:
                throw AccessibilityTree.ReadError.AttributeFailure(
                    element: described(element),
                    attribute: name,
                    status: status.rawValue
                )
            }
        }

        /// Whether `element` is of a role that lists the attribute `name` and
        /// answers every read of it with a general failure, having nothing to
        /// give: a segmented control's radio group its description, and a
        /// toolbar button of AppKit's its subrole and the element that titles
        /// it, and an AppKit text view's text area its identifier while it has
        /// none.
        private static func refuses(
            _ element: AXUIElement,
            _ name: String
        ) throws -> Bool {
            // The role has no such refusal, so reading it asks this nothing.
            guard name != kAXRoleAttribute,
                let role = try string(element, kAXRoleAttribute)
            else { return false }
            return switch (role, name) {
            case (kAXRadioGroupRole, kAXDescriptionAttribute),
                (kAXButtonRole, kAXSubroleAttribute),
                (kAXButtonRole, kAXTitleUIElementAttribute),
                (kAXTextAreaRole, kAXIdentifierAttribute):
                true
            default: false
            }
        }

        static func string(
            _ element: AXUIElement,
            _ name: String
        ) throws -> String? {
            guard let text = try attribute(element, name) as? String,
                !text.isEmpty
            else { return nil }
            return text
        }

        private static func bool(
            _ element: AXUIElement,
            _ name: String
        ) throws -> Bool? {
            try attribute(element, name) as? Bool
        }

        private static func value(_ element: AXUIElement) throws -> Value? {
            switch try attribute(element, kAXValueAttribute) {
            case let text as String: .text(text)
            case let number as NSNumber: .number(number.doubleValue)
            default: nil
            }
        }

        /// The look of a text element's words over their whole range. A
        /// heading gives no words for a range, and gives them with their
        /// look as its attributed description.
        private static func style(
            of element: AXUIElement,
            role: String,
            words: String?
        ) throws -> TextStyle? {
            let attributed =
                role == kAXHeadingRole
                ? try attribute(element, attributedDescription)
                : try wholeRange(
                    of: element,
                    attribute:
                        kAXAttributedStringForRangeParameterizedAttribute,
                    words: words
                )
            guard
                let text = attributed as? NSAttributedString,
                text.length > 0
            else { return nil }
            let attributes = text.attributes(at: 0, effectiveRange: nil)
            guard
                let font = attributes[NSAttributedString.Key("AXFont")]
                    as? [String: Any],
                let name = font["AXFontName"] as? String,
                let size = (font["AXFontSize"] as? NSNumber)?.doubleValue
            else { return nil }
            return TextStyle(
                fontName: name,
                family: font["AXFontFamily"] as? String,
                size: size,
                color: try color(
                    attributes[NSAttributedString.Key(foregroundColor)],
                    of: element
                )
            )
        }

        /// The colour of `attribute` as sRGB; nil when the words set none,
        /// and draw in their control's own colour. A colour that is no
        /// `CGColor`, or that gives no four sRGB components, is a failed read
        /// of `element`'s words.
        private static func color(
            _ attribute: Any?,
            of element: AXUIElement
        ) throws -> Color? {
            guard let attribute else { return nil }
            guard
                CFGetTypeID(attribute as CFTypeRef) == CGColor.typeID,
                let srgb = CGColorSpace(name: CGColorSpace.sRGB),
                let rgb = unsafeDowncast(
                    attribute as AnyObject,
                    to: CGColor.self
                )
                .converted(to: srgb, intent: .defaultIntent, options: nil),
                let c = rgb.components, c.count == 4
            else {
                throw AccessibilityTree.ReadError.AttributeFailure(
                    element: described(element),
                    attribute: foregroundColor,
                    status: AXError.failure.rawValue
                )
            }
            return Color(red: c[0], green: c[1], blue: c[2], alpha: c[3])
        }
    }
}

/// The attribute that gives an element's description with the look of its
/// words, which AppKit names in no constant.
private let attributedDescription = "AXAttributedDescription"

/// The attribute of an accessibility attributed string that gives its
/// words' colour, which AppKit names in no constant.
private let foregroundColor = "AXForegroundColor"

extension AccessibilityTree.Reader {
    /// The words of the element `element` names itself by, which are the
    /// label's value, without the colon that ends a label: VoiceOver does
    /// not read it.
    fileprivate static func titleElementWords(of element: AXUIElement) throws
        -> String?
    {
        guard
            let named = try attribute(element, kAXTitleUIElementAttribute),
            CFGetTypeID(named) == AXUIElementGetTypeID()
        else { return nil }
        do {
            guard
                let words = try string(
                    unsafeDowncast(named, to: AXUIElement.self),
                    kAXValueAttribute
                )
            else { return nil }
            return words.hasSuffix(":") ? String(words.dropLast()) : words
        }
        catch var failure as AccessibilityTree.ReadError.AttributeFailure {
            // The error names the element the label titles, so it says that
            // the failed value is the label's.
            failure.attribute = "the value of the title element"
            throw failure
        }
    }

    /// What the tree gives under the parameterized `attribute` for the whole
    /// range of a text's `words` (`Node.textWords`); nil when the element is
    /// no text or has nothing to give, and an error when the read fails.
    fileprivate static func wholeRange(
        of element: AXUIElement,
        attribute: String,
        words: String?
    ) throws -> CFTypeRef? {
        guard let words else { return nil }
        var range = CFRange(location: 0, length: words.utf16.count)
        guard let rangeValue = AXValueCreate(.cfRange, &range) else {
            throw AccessibilityTree.ReadError.AttributeFailure(
                element: described(element),
                attribute: attribute,
                status: AXError.illegalArgument.rawValue
            )
        }
        var result: CFTypeRef?
        let status = AXUIElementCopyParameterizedAttributeValue(
            element,
            attribute as CFString,
            rangeValue,
            &result
        )
        switch status {
        case .success:
            return result
        // The tree lists some static texts, such as a few of a scene's
        // credits and addresses, that refuse the range of their own words as
        // an illegal argument, or no longer answer: they have nothing to
        // give. Any other failure is an error.
        case .attributeUnsupported, .parameterizedAttributeUnsupported,
            .noValue, .invalidUIElement, .illegalArgument:
            treeLogger.debug(
                "No \(attribute) for \(described(element)): error \(status.rawValue)"
            )
            return nil
        default:
            throw AccessibilityTree.ReadError.AttributeFailure(
                element: described(element),
                attribute: attribute,
                status: status.rawValue
            )
        }
    }

    /// The bounds the tree gives the whole range of a static text's words,
    /// in the tree's coordinates.
    fileprivate static func wordsBox(
        of element: AXUIElement,
        words: String?
    ) throws -> CGRect? {
        guard
            let bounds = try wholeRange(
                of: element,
                attribute: kAXBoundsForRangeParameterizedAttribute,
                words: words
            )
        else { return nil }
        var box = CGRect.zero
        guard CFGetTypeID(bounds) == AXValueGetTypeID(),
            AXValueGetValue(
                unsafeDowncast(bounds, to: AXValue.self),
                .cgRect,
                &box
            ), box.isFinite
        else {
            throw AccessibilityTree.ReadError.AttributeFailure(
                element: described(element),
                attribute: kAXBoundsForRangeParameterizedAttribute,
                status: AXError.failure.rawValue
            )
        }
        guard !box.isEmpty else {
            // A text with no words laid out has an empty box.
            treeLogger.debug(
                "Empty bounds of the words of \(described(element))"
            )
            return nil
        }
        return box
    }
}

extension AccessibilityTree {
    /// Why a tree could not be read; `subject` names what it was read for.
    enum ReadError: Error, CustomStringConvertible {
        case noScreen(String)
        case unavailable(String, Int32)
        case listsNoWindow(String)
        case windowNotListed(String, wanted: CGRect, listed: [CGRect])
        case noFrameOrRole(String, element: String)
        case scrollAreaWithNoScrollView(
            String,
            frame: CGRect,
            scrollViews: [CGRect]
        )
        case pictureTextNotAnElement(String, child: String)

        /// A failed read of one attribute.
        struct AttributeFailure: Error, CustomStringConvertible {
            /// The element, as far as it says what it is; a walk adds the
            /// elements that hold it.
            var element: String
            var attribute: String
            let status: Int32
            /// What the walk that reached the element read its window for.
            var subject: String?

            var description: String {
                "the accessibility API failed to give \(attribute) of "
                    + "\(element)"
                    + (subject.map { " in \($0)'s window" } ?? "")
                    + " (error \(status))"
                    + (status == AXError.cannotComplete.rawValue
                        ? ": the element's process gave no answer within "
                            + "the API's messaging timeout" : "")
            }
        }

        var description: String {
            switch self {
            case .noScreen(let subject):
                "no display to place \(subject)'s window against"
            case .unavailable(let subject, let status):
                "the accessibility API listed no windows of this process for "
                    + "\(subject) (error \(status))"
            case .listsNoWindow(let subject):
                "the accessibility API lists no window of this process for "
                    + "\(subject); it lists none while the screen is locked"
            case .windowNotListed(let subject, let wanted, let listed):
                "the accessibility tree lists no window with the identifier "
                    + "of \(subject)'s window, at \(wanted); it lists windows "
                    + "at \(listed)"
            case .noFrameOrRole(let subject, let element):
                "the accessibility tree gives no frame or no role for "
                    + "\(element) in \(subject)'s window"
            case .scrollAreaWithNoScrollView(
                let subject,
                let frame,
                let scrollViews
            ):
                "the accessibility tree lists a scroll area at \(frame) in "
                    + "\(subject)'s window, where no AppKit scroll view is, so "
                    + "the list cannot tell which of its rows show; the "
                    + "window's scroll views are at \(scrollViews)"
            case .pictureTextNotAnElement(let subject, let child):
                "VisionKit's overlay over a picture in \(subject)'s window "
                    + "lists \(child), which is no accessibility element, so "
                    + "the list cannot tell the picture's text apart"
            }
        }
    }
}

extension AccessibilityTree.Reader {
    /// The process that supplies an element. For a view that another process
    /// draws in a window, such as the window sharing indicator that macOS
    /// adds to a recorded window's title bar, `AXUIElementGetPid` gives the
    /// window's process, and this private function of HIServices gives the
    /// one that draws.
    private static let actualProcess: ActualProcess = {
        let everyLibrary = UnsafeMutableRawPointer(bitPattern: -2)
        guard
            let symbol = dlsym(everyLibrary, "_AXUIElementGetActualPid")
        else { fatalError("HIServices exports no _AXUIElementGetActualPid") }
        return unsafeBitCast(symbol, to: ActualProcess.self)
    }()

    private typealias ActualProcess =
        @convention(c) (AXUIElement, UnsafeMutablePointer<pid_t>) -> AXError

    /// The elements `element` holds, in the order VoiceOver reads them:
    /// the navigation order where the element gives one, which differs
    /// from the plain list of children for a titled window. A window lists
    /// its content first and its title bar's buttons, toolbar and title
    /// after it, and reads them title bar first. An element that has
    /// neither list holds nothing; any other failure to read one throws.
    /// An element of another process is left out (`ofThisProcess`).
    static func children(
        of element: AXUIElement,
        subject: String
    ) throws -> [AXUIElement] {
        let navigation = NSAccessibility.Attribute
            .childrenInNavigationOrderAttribute.rawValue
        let held =
            try elementList(element, navigation, subject: subject)
            ?? elementList(element, kAXChildrenAttribute, subject: subject)
            ?? []
        return ofThisProcess(held)
    }

    /// `elements` without those of another process, each logged with its
    /// process as it is left out. An element gives its process without
    /// asking that process; one that gives none stays, for its reads to say
    /// what is wrong with it.
    static func ofThisProcess(_ elements: [AXUIElement]) -> [AXUIElement] {
        elements.filter { element in
            var process: pid_t = 0
            guard actualProcess(element, &process) == .success,
                process != getpid()
            else { return true }
            treeLogger.debug(
                "Left out \(described(element)) of process \(process)"
            )
            return false
        }
    }

    /// The elements `element`'s attribute `name` lists, or nil when the
    /// element has no such attribute or it holds no value. Any other
    /// failure, or a value that is not a list of elements, throws.
    private static func elementList(
        _ element: AXUIElement,
        _ name: String,
        subject: String
    ) throws -> [AXUIElement]? {
        var result: CFTypeRef?
        let status = AXUIElementCopyAttributeValue(
            element,
            name as CFString,
            &result
        )
        switch status {
        case .success:
            if let list = result as? [AXUIElement] { return list }
        case .attributeUnsupported, .noValue:
            return nil
        default:
            break
        }
        throw AccessibilityTree.ReadError.AttributeFailure(
            element: described(element),
            attribute: name,
            status: status.rawValue,
            subject: subject
        )
    }

    /// The element as an error names it: its role, subrole, title or
    /// description and position, each as far as the element gives it, and the
    /// roles of `parents`, which hold it, from the window down. It reads them
    /// itself, since a failed read is what it may be naming.
    static func described(
        _ element: AXUIElement,
        under parents: [AXUIElement] = []
    ) -> String {
        func read(_ element: AXUIElement, _ name: String) -> CFTypeRef? {
            var result: CFTypeRef?
            let status = AXUIElementCopyAttributeValue(
                element,
                name as CFString,
                &result
            )
            return status == .success ? result : nil
        }
        func text(_ element: AXUIElement, _ name: String) -> String? {
            (read(element, name) as? String).flatMap { $0.isEmpty ? nil : $0 }
        }
        func role(_ element: AXUIElement) -> String {
            text(element, kAXRoleAttribute) ?? "an element"
        }
        var words = role(element)
        if let subrole = text(element, kAXSubroleAttribute) {
            words += " (\(subrole))"
        }
        if let name = text(element, kAXTitleAttribute)
            ?? text(element, kAXDescriptionAttribute)
        {
            words += " \"\(name)\""
        }
        var point = CGPoint.zero
        if let position = read(element, kAXPositionAttribute),
            CFGetTypeID(position) == AXValueGetTypeID(),
            AXValueGetValue(
                unsafeDowncast(position, to: AXValue.self),
                .cgPoint,
                &point
            )
        {
            words += " at \(point)"
        }
        if !parents.isEmpty {
            words += " under " + parents.map(role).joined(separator: " > ")
        }
        return words
    }
}

extension CGRect {
    fileprivate var isFinite: Bool {
        origin.x.isFinite && origin.y.isFinite && size.width.isFinite
            && size.height.isFinite
    }
}

extension AccessibilityTree {
    /// This tree with `other`'s elements after its own, or before the node at
    /// `index` and the nodes it holds, `other` read from a window that sits at
    /// `x`, `y` points from this tree's window's top-left.
    func adding(
        _ other: Self,
        atX x: Double,
        y: Double,
        before index: Int? = nil
    ) -> Self {
        let at = index ?? nodes.count
        let count = other.nodes.count
        return Self(
            nodes: nodes[..<at].map { $0 }
                + other.nodes.map {
                    $0.placed(dx: x, dy: y, parent: $0.parent.map { $0 + at })
                }
                + nodes[at...]
                .map {
                    $0.placed(
                        dx: 0,
                        dy: 0,
                        parent: $0.parent.map { $0 >= at ? $0 + count : $0 }
                    )
                }
        )
    }

    /// This tree without the nodes `isLeftOut` picks and the nodes they hold.
    func leavingOut(_ isLeftOut: (Node) -> Bool) -> Self {
        pruned(from: ()) { node, _ in (!isLeftOut(node), ()) }
    }

    /// This tree without the nodes `visit` rejects and the nodes they hold.
    /// `visit` takes a node and what the node that holds it passed down (`root`
    /// for a node nothing holds), and says whether to keep the node and what
    /// to pass to the nodes it holds.
    private func pruned<Context>(
        from root: Context,
        _ visit: (Node, Context) -> (keep: Bool, passed: Context)
    ) -> Self {
        // The new index of each node kept, and what it passes down, by the
        // node's old index.
        var kept: [Int: Int] = [:]
        var passedDown: [Int: Context] = [:]
        var out: [Node] = []
        for (index, node) in nodes.enumerated() {
            var parent: Int?
            var context = root
            if let old = node.parent {
                // A node whose holder was left out goes with it.
                guard let new = kept[old], let held = passedDown[old] else {
                    continue
                }
                parent = new
                context = held
            }
            let (keep, passed) = visit(node, context)
            guard keep else { continue }
            kept[index] = out.count
            passedDown[index] = passed
            out.append(node.placed(dx: 0, dy: 0, parent: parent))
        }
        return Self(nodes: out)
    }
}

extension AccessibilityTree {
    /// An AppKit scroll view of a window, in points from the window's
    /// top-left: the frame the accessibility API gives its scroll area, and
    /// the box its clip view shows its content in. The frame leaves out the
    /// scroll view's content insets, such as a safe-area padding, which the
    /// content scrolls through and the picture shows.
    struct ScrollView: Equatable {
        let frame: CGRect
        let clip: CGRect
        /// The part of `clip` the window shows, past what an outer scroll
        /// view or the window cuts; nil when the window shows none of it.
        let shown: CGRect?
    }

    /// This tree without the nodes a person cannot see: a node whose box lies
    /// wholly outside the window's content rect, or wholly outside the clip
    /// box of the scroll view whose scroll area holds it, is a row scrolled
    /// out of view or clipped. The nodes such a node holds go with it.
    /// Each scroll area is one of `scrollViews`, the one its frame is; a
    /// scroll area that none is fails, since the list cannot say which of
    /// its rows show.
    func leavingOutWhatIsNotVisible(
        windowSize: CGSize,
        scrollViews: [ScrollView],
        subject: String
    ) throws -> Self {
        func clip(of node: Node) -> CGRect? {
            scrollViews.first { view in
                abs(view.frame.minX - node.frame.minX) <= 0.5
                    && abs(view.frame.minY - node.frame.minY) <= 0.5
                    && abs(view.frame.maxX - node.frame.maxX) <= 0.5
                    && abs(view.frame.maxY - node.frame.maxY) <= 0.5
            }?
            .clip
        }
        if let area = nodes.first(where: {
            $0.role == kAXScrollAreaRole && clip(of: $0) == nil
        }) {
            throw ReadError.scrollAreaWithNoScrollView(
                subject,
                frame: area.frame,
                scrollViews: scrollViews.map(\.frame)
            )
        }
        // What a node shows through: the window's rect, cut down by the
        // clip of each scroll view that holds it.
        return pruned(from: CGRect(origin: .zero, size: windowSize)) {
            node,
            area in
            let box = node.frame
            let overlaps =
                box.maxX > area.minX && box.minX < area.maxX
                && box.maxY > area.minY && box.minY < area.maxY
            guard node.role == kAXScrollAreaRole, let shown = clip(of: node)
            else { return (overlaps, area) }
            return (overlaps, area.intersection(shown))
        }
    }
}

extension AccessibilityTree.Node {
    var frame: CGRect { CGRect(x: x, y: y, width: width, height: height) }

    /// The name VoiceOver reads for a control: its description, such as its
    /// accessibility label, else its title, else the words of the element it
    /// names itself by.
    var controlName: String? { description ?? title ?? titleElementWords }

    /// The words of a text (`textWords`); nil for any other element.
    var words: String? {
        Self.textWords(role: role, value: value, name: description ?? title)
    }

    /// The words of a text: a static text's value, or the name of a
    /// heading, which SwiftUI gives a text the app marks as a heading in
    /// place of a value. Nil for any other element.
    static func textWords(
        role: String,
        value: AccessibilityTree.Value?,
        name: String?
    ) -> String? {
        switch role {
        case kAXStaticTextRole:
            guard case .text(let words)? = value else { return nil }
            return words
        case kAXHeadingRole: return name
        default: return nil
        }
    }

    /// This node moved `dx`, `dy` points, held by the node at `parent`.
    fileprivate func placed(dx: Double, dy: Double, parent: Int?) -> Self {
        Self(
            role: role,
            subrole: subrole,
            title: title,
            description: description,
            titleElementWords: titleElementWords,
            placeholder: placeholder,
            value: value,
            x: x + dx,
            y: y + dy,
            width: width,
            height: height,
            enabled: enabled,
            selected: selected,
            focused: focused,
            selection: selection,
            style: style,
            parent: parent,
            wordsBox: wordsBox?.offsetBy(dx: dx, dy: dy),
            isPictureText: isPictureText
        )
    }
}

extension AccessibilityTree {
    /// The element the accessibility API lists for `window`, and the
    /// window's top-left in the API's coordinates: points from the top-left
    /// of the main display.
    @MainActor
    static func listedWindow(
        _ window: NSWindow,
        subject: String
    ) throws -> (element: AXUIElement, origin: CGPoint) {
        guard let main = NSScreen.screens.first else {
            throw ReadError.noScreen(subject)
        }
        let frame = window.frame
        let origin = CGPoint(x: frame.minX, y: main.frame.maxY - frame.maxY)
        let size = frame.size
        let application = AXUIElementCreateApplication(getpid())
        AXUIElementSetMessagingTimeout(application, 10)
        var windows: CFTypeRef?
        let status = AXUIElementCopyAttributeValue(
            application,
            kAXWindowsAttribute as CFString,
            &windows
        )
        guard status == .success, let list = windows as? [AXUIElement] else {
            throw ReadError.unavailable(subject, status.rawValue)
        }
        // A locked screen lists no window of any app.
        guard !list.isEmpty else {
            throw ReadError.listsNoWindow(subject)
        }
        // Windows of one frame, such as a window, the window that shields it
        // under an alert and a layer's panel over it, are told apart by an
        // identifier that this read gives `window` alone.
        let mark = ReadMark(window)
        defer { mark.remove() }
        let named = try list.first {
            try Reader.string($0, kAXIdentifierAttribute) == mark.token
        }
        guard let element = named else {
            throw ReadError.windowNotListed(
                subject,
                wanted: CGRect(origin: origin, size: size),
                listed: try list.compactMap(Reader.frame(of:))
            )
        }
        return (element, origin)
    }
}

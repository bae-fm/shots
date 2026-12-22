import SwiftUI
import UIKit

@main
enum ShotHarnessHost {
    @MainActor
    static func main() {
        ShotHost.main(scenes, in: PlainLook())
    }

    @MainActor
    static let scenes = [
        ShotScene(id: "ios.harness.form") { ShotStage(Fields()) },
        ShotScene(id: "ios.harness.alert") { ShotStage(Fields(alert: true)) },
        ShotScene(id: "ios.harness.broken") { throw Broken() },
        ShotScene(id: "ios.harness.glyphs") { ShotStage(Glyphs()) },
        ShotScene(id: "ios.harness.keyboard") { ShotStage(Typing()) },
        ShotScene(id: "ios.harness.caret") { ShotStage(Caret()) },
        ShotScene(id: "ios.harness.secret") { SecretAtFoot.stage() },
        ShotScene(id: "ios.harness-late.secret") {
            try LateKeyboardAnswer.holdNext(for: .seconds(3))
            return SecretAtFoot.stage()
        },
        ShotScene(id: "ios.harness.own-input") { ShotStage(OwnInput()) },
        ShotScene(id: "ios.harness-focus.late-caret") {
            ShotStage(
                LateCaret()
                    .frame(width: 200, height: 40)
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
            )
        },
        ShotScene(id: "ios.harness.segments") { ShotStage(Segments()) },
        ShotScene(id: "ios.harness.progress") {
            ShotStage(ProgressView("Joining", value: 0.45).padding())
        },
        ShotScene(id: "ios.harness.menu", touches: "View") {
            ShotStage(ViewMenu())
        },
        ShotScene(id: "ios.harness.menu-sheet", touches: ["View", "Details"]) {
            ShotStage(DetailsMenu())
        },
        ShotScene(id: "ios.harness.confirmation", touches: "Remove") {
            ShotStage(Confirmation())
        },
        ShotScene(id: "ios.harness-taps.missing", touches: ["View", "Missing"])
        {
            ShotStage(DetailsMenu())
        },
        ShotScene(id: "ios.harness.hold", touches: [.hold("Track 3")]) {
            ShotStage(HeldRow())
        },
        ShotScene(id: "ios.harness.hidden") { ShotStage(Hidden()) },
        ShotScene(id: "ios.harness.spinner") {
            ShotStage(ProgressView("Loading").padding())
        },
        ShotScene(id: "ios.harness.under-player") {
            ShotStage(UnderPlayer())
        },
        ShotScene(id: "ios.harness.linked-text") {
            ShotStage(
                Text(
                    "by [Ada](https://example.com/ada) and [Leo](https://example.com/leo)"
                )
            )
        },
        ShotScene(id: "ios.harness.tall") {
            ShotStage(
                VStack {
                    Text("Top")
                    Spacer()
                    Text("Bottom")
                }
            )
        },
        ShotScene(id: "ios.component.harness-label", frame: .component) {
            ShotStage(Text("Label").padding(12).background(Color.yellow))
        },
        ShotScene(id: "ios.component.harness-wide", frame: .component) {
            ShotStage(Text("Wide"))
        },
        ShotScene(id: "ios.harness-crash.crash") {
            fatalError("the scene crashes the shots host app")
        },
        ShotScene(id: "ios.harness-crash.after") { ShotStage(Fields()) },
    ]
}

/// Rows that scroll under a player drawn over the bottom of their scroll
/// view, as the library's mini player is.
struct UnderPlayer: View {
    var body: some View {
        ZStack(alignment: .bottom) {
            ScrollView {
                VStack(spacing: 0) {
                    ForEach(1...30, id: \.self) { row in
                        Text("Row \(row)").frame(height: 40)
                    }
                }
            }
            Button("Player") {}
                .frame(maxWidth: .infinity, minHeight: 60)
                .background(Color.gray)
                .padding(.bottom, 40)
        }
    }
}

struct Fields: View {
    var alert = false

    var body: some View {
        VStack(spacing: 12) {
            Text("Hello")
            Button("Press") {}
            Toggle("Wi-Fi", isOn: .constant(true))
            SecureField("Password", text: .constant("abc"))
        }
        .padding()
        .alert("Delete?", isPresented: .constant(alert)) {
            Button("Delete", role: .destructive) {}
            Button("Cancel", role: .cancel) {}
        }
    }
}

/// A button that draws a glyph beside its words, and one that draws a glyph
/// the view hides from VoiceOver, as a row that opens a screen does.
struct Glyphs: View {
    var body: some View {
        VStack(spacing: 12) {
            Button {
            } label: {
                HStack {
                    Image(systemName: "chevron.backward")
                    Text("Back")
                }
            }
            Button {
            } label: {
                HStack {
                    Text("Storage")
                    Image(systemName: "chevron.forward")
                        .accessibilityHidden(true)
                }
            }
        }
    }
}

/// A field that holds the focus, so the system's keyboard shows.
struct Typing: View {
    @FocusState
    private var focused: Bool

    var body: some View {
        TextField("Name", text: .constant(""))
            .focused($focused)
            .padding()
            .onAppear { focused = true }
    }
}

/// A field with no words and no placeholder in the middle of the screen,
/// above the keyboard, that holds the focus, so it draws only its caret.
struct Caret: View {
    @FocusState
    private var focused: Bool

    var body: some View {
        TextField("", text: .constant(""))
            .focused($focused)
            .frame(width: 200, height: 40)
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .onAppear { focused = true }
    }
}

/// A secure field at the foot of the screen that holds the focus, which the
/// keyboard pushes up. Its keyboard shows without the bar over its keys, and
/// grows by the bar once the keyboard process answers UIKit's request for what
/// the bar offers.
struct SecretAtFoot: View {
    @FocusState
    private var focused: Bool

    /// SwiftUI gives the field the focus after it appears, so the scene waits
    /// for it.
    static func stage() -> ShotStage {
        ShotStage(SecretAtFoot(), isDrawn: { holdsFocus($0) })
    }

    private static func holdsFocus(_ view: UIView) -> Bool {
        view.isFirstResponder || view.subviews.contains(where: holdsFocus)
    }

    var body: some View {
        VStack {
            Spacer()
            SecureField("Password", text: .constant(""))
                .focused($focused)
        }
        .padding()
        .onAppear { focused = true }
    }
}

/// Holds back one answer of the keyboard process, as a loaded Mac delays it:
/// UIKit gets it after a delay, and until then the keyboard stays without the
/// bar over its keys.
@MainActor
enum LateKeyboardAnswer {
    private typealias Push =
        @convention(c) (AnyObject, Selector, AnyObject?, AnyObject?) -> Void
    private typealias Held =
        @convention(block) (AnyObject, AnyObject?, AnyObject?) -> Void

    private static var delay: Duration?
    private static var installed = false

    static func holdNext(for delay: Duration) throws {
        self.delay = delay
        guard !installed else { return }
        let selector = NSSelectorFromString("pushAutocorrections:requestToken:")
        let manager: AnyClass? = NSClassFromString("_UIKeyboardStateManager")
        guard let method = class_getInstanceMethod(manager, selector) else {
            throw NoAnswerToHold()
        }
        let push = unsafeBitCast(
            method_getImplementation(method),
            to: Push.self
        )
        let held: Held = { keyboard, corrections, token in
            MainActor.assumeIsolated {
                guard let delay = Self.delay else {
                    push(keyboard, selector, corrections, token)
                    return
                }
                Self.delay = nil
                Task {
                    try await Task.sleep(for: delay)
                    push(keyboard, selector, corrections, token)
                }
            }
        }
        method_setImplementation(method, imp_implementationWithBlock(held))
        installed = true
    }

    struct NoAnswerToHold: Error, CustomStringConvertible {
        var description: String {
            "UIKit has no pushAutocorrections:requestToken: to hold back"
        }
    }
}

/// A field that holds the focus and shows an input view of its own, so the
/// system's keyboard never shows.
private struct OwnInput: UIViewRepresentable {
    func makeUIView(context: Context) -> UITextField { Field() }

    func updateUIView(_ view: UITextField, context: Context) {}

    private final class Field: UITextField {
        override func didMoveToWindow() {
            super.didMoveToWindow()
            guard window != nil else { return }
            inputView = UIView(
                frame: CGRect(x: 0, y: 0, width: 0, height: 200)
            )
            becomeFirstResponder()
        }
    }
}

/// A scene that creates and focuses a blank field when the test taps Edit.
private struct LateCaret: View {
    @State
    private var editing = false

    var body: some View {
        if editing {
            LateCaretField()
        }
        else {
            Button("Edit") { editing = true }
        }
    }
}

private struct LateCaretField: UIViewRepresentable {
    func makeUIView(context: Context) -> UITextField {
        let field = Field()
        field.accessibilityIdentifier = "late-caret-field"
        return field
    }

    func updateUIView(_ view: UITextField, context: Context) {}

    private final class Field: UITextField {
        override func didMoveToWindow() {
            super.didMoveToWindow()
            if window != nil { becomeFirstResponder() }
        }

        override func becomeFirstResponder() -> Bool {
            guard super.becomeFirstResponder() else { return false }
            // Keep the cursor visible until XCTest takes the screenshot.
            let displays = Self.selectionDisplays(below: self)
            for display in displays {
                let cursor = display.cursorView
                cursor.isBlinking = false
                cursor.isHidden = false
                cursor.alpha = 1
            }
            accessibilityValue =
                displays.isEmpty
                ? "missing-selection-display" : "caret-configured"
            return true
        }

        private static func selectionDisplays(below view: UIView)
            -> [UITextSelectionDisplayInteraction]
        {
            view.interactions.compactMap {
                $0 as? UITextSelectionDisplayInteraction
            }
                + view.subviews.flatMap(selectionDisplays(below:))
        }
    }
}

/// A menu that a tap on its button opens.
/// A menu whose item opens a sheet, which a scene reaches in two taps.
struct DetailsMenu: View {
    @State
    private var details = false

    var body: some View {
        Menu("View") {
            Button("Details") { details = true }
            Button("Tracks") {}
        }
        .padding()
        .sheet(isPresented: $details) { Text("Album details") }
    }
}

/// A row that shows its actions on a long press, as an app's track row
/// opens its menu.
struct HeldRow: View {
    @State
    private var open = false

    var body: some View {
        VStack {
            Text("Track 3")
                .padding()
                .onLongPressGesture(minimumDuration: 0.35) { open = true }
            if open {
                Button("Add to queue") {}
            }
        }
    }
}

/// A button that asks before it acts, in the popover iOS points at the
/// button, as an app asks before it deletes.
struct Confirmation: View {
    @State
    private var asking = false

    var body: some View {
        Button("Remove") { asking = true }
            .padding()
            .confirmationDialog(
                "Remove this album?",
                isPresented: $asking,
                titleVisibility: .visible
            ) {
                Button("Remove album", role: .destructive) {}
            } message: {
                Text("Its tracks stay in the library.")
            }
    }
}

struct ViewMenu: View {
    var body: some View {
        Menu("View") {
            Button("Albums") {}
            Button("Tracks") {}
        }
        .padding()
    }
}

/// Views the app hides from VoiceOver: a title beside a field, and a
/// hairline over each row of a list.
struct Hidden: View {
    var body: some View {
        VStack(spacing: 0) {
            HStack {
                Text("Library name").accessibilityHidden(true)
                TextField("Name", text: .constant(""))
            }
            .frame(height: 44)
            ForEach(["Albums", "Tracks"], id: \.self) { row in
                Text(row)
                    .frame(
                        maxWidth: .infinity,
                        minHeight: 44,
                        alignment: .leading
                    )
                    .overlay(alignment: .top) {
                        Rectangle()
                            .fill(Color.gray)
                            .frame(height: 1)
                            .accessibilityHidden(true)
                    }
            }
        }
        .padding()
    }
}

/// A segmented picker of two choices, the first chosen.
struct Segments: View {
    var body: some View {
        Picker("Show", selection: .constant("Albums")) {
            Text("Albums").tag("Albums")
            Text("Tracks").tag("Tracks")
        }
        .pickerStyle(.segmented)
        .padding()
    }
}

struct Broken: Error, CustomStringConvertible {
    var description: String { "the scene's fixture failed" }
}

@MainActor
struct PlainLook: ShotLook {
    func dress(_ view: AnyView, framedAs frame: ShotFrame) -> any ShotDressing {
        Dressing(rootView: view)
    }

    struct Dressing: ShotDressing {
        let rootView: AnyView

        func dress(_ window: UIWindow) {
            window.backgroundColor = .white
            window.overrideUserInterfaceStyle = .light
        }
    }
}

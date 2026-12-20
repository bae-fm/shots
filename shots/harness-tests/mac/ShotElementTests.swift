import AppKit
import Testing

@testable import ShotHarness

/// How a tree node reads as an element of a shot's list.
struct ShotElementTests {
    /// macOS gives a radio button its checked state as a value of 1 or 0; the
    /// list writes it as `selected` and leaves the value out, as the board
    /// side does.
    @Test
    func listsARadiosCheckedStateAsSelected() {
        func radio(_ value: Double) -> ShotElementList.Element {
            ShotElementList.Element(
                node: .fixture(
                    role: NSAccessibility.Role.radioButton.rawValue,
                    title: "Albums",
                    value: .number(value)
                )
            )
        }
        #expect(radio(1).role == "radio")
        #expect(radio(1).selected == true)
        #expect(radio(1).value == nil)
        #expect(radio(0).selected == false)
        #expect(radio(0).value == nil)
    }

    /// A text that is the only child of a padded container reports the
    /// container's box through the tree; the list boxes it by its words, as
    /// the board's text is. A text that starts at its box's edge keeps the
    /// box, which is what the board's text fills.
    @Test
    func boxesATextByItsWordsWhenTheyAreCentredInTheElement() {
        func text(words: CGRect) -> ShotElementList.Element {
            var node = AccessibilityTree.Node.fixture(
                role: NSAccessibility.Role.staticText.rawValue,
                value: .text("Barcode"),
                width: 70,
                height: 17
            )
            node.wordsBox = words
            return ShotElementList.Element(node: node)
        }
        let centred = text(words: CGRect(x: 6, y: 2, width: 44, height: 12))
        #expect(centred.bounds.x == 6)
        #expect(centred.bounds.y == 2)
        #expect(centred.bounds.width == 44)
        #expect(centred.bounds.height == 12)
        let flush = text(words: CGRect(x: 0, y: 2, width: 44, height: 12))
        #expect(flush.bounds.x == 0)
        #expect(flush.bounds.width == 70)
        #expect(flush.bounds.height == 17)
    }

    /// AppKit names its system font by family and weight, with none for the
    /// regular weight and `Demi` for semibold; SwiftUI names it, and AppKit
    /// its monospaced system font, with the weight after a dash. Each reads as
    /// the weight on the 100 to 900 scale.
    @Test
    func readsTheWeightOfAppKitsAndSwiftUIsSystemFontNames() {
        let weight = ShotElementList.Element.weight(ofFont:)
        #expect(weight(".AppleSystemUIFont") == 400)
        #expect(weight(".AppleSystemUIFontBold") == 700)
        #expect(weight(".AppleSystemUIFontDemi") == 600)
        #expect(weight(".AppleSystemUIFontUltraLight") == 100)
        #expect(weight(".SFNS-Semibold") == 600)
        #expect(weight(".SFNS-Regular") == 400)
        #expect(weight(".AppleSystemUIFontMonospaced-Regular") == 400)
        #expect(weight(".AppleSystemUIFontMonospaced-Semibold") == 600)
        #expect(weight("Helvetica") == nil)
    }

    /// A text whose words set no colour of their own, as an AppKit label's
    /// that draws in its field's colour, keeps its font's size and weight.
    @Test
    func aStyleWithNoColourKeepsItsFont() {
        // mac.welcome.reset.unfinished-failed: the title, 22 pt bold.
        let node = AccessibilityTree.Node.fixture(
            role: NSAccessibility.Role.staticText.rawValue,
            value: .text("Finish reset from cloud?"),
            style: AccessibilityTree.TextStyle(
                fontName: ".AppleSystemUIFontBold",
                family: ".AppleSystemUIFont",
                size: 22,
                color: nil
            )
        )
        let text = ShotElementList.Element(node: node).text
        #expect(
            text
                == ShotElementList.TextStyle(
                    size: 22,
                    weight: 700,
                    color: nil,
                    family: ".AppleSystemUIFont"
                )
        )
    }
}

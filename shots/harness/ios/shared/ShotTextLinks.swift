import UIKit

/// The links inside a text. SwiftUI reads a `Text` whose words hold links as
/// one element, and VoiceOver reaches each link through that element's
/// Links rotor: a custom rotor of the system's link type, whose items are
/// the links, each with its words, its frame and the link trait. The boards
/// list each such link after its text.
@MainActor
enum ShotTextLinks {
    /// The links of `element`, in the order its Links rotor gives them:
    /// none when it is no text or has no such rotor. Only a text is asked
    /// for its rotors: asking SwiftUI for the rotors of every element of a
    /// screen, such as a row that shows a picture, delays what the screen
    /// draws past the moment the shot is taken. A rotor result with no
    /// element fails.
    static func links(of element: NSObject) throws -> [NSObject] {
        guard element.accessibilityTraits.contains(.staticText),
            let rotor = element.accessibilityCustomRotors?
                .first(where: { $0.systemRotorType == .link })
        else { return [] }
        var links: [NSObject] = []
        var current: UIAccessibilityCustomRotorItemResult?
        while true {
            let predicate = UIAccessibilityCustomRotorSearchPredicate()
            predicate.searchDirection = .next
            if let current { predicate.currentItem = current }
            // The rotor answers no result after its last link. A rotor that
            // starts over at its first link ends the list there too.
            guard let result = rotor.itemSearchBlock(predicate) else {
                return links
            }
            guard let link = result.targetElement as? NSObject else {
                throw ShotError.linkWithoutElement(
                    element.accessibilityLabel ?? ""
                )
            }
            if links.contains(where: { $0 === link }) { return links }
            links.append(link)
            current = result
        }
    }
}

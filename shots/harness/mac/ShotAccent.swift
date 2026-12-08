import Foundation

/// The accent colour a shot draws the app's controls in: the multicolour
/// accent, where each control takes the app's own accent (its
/// `NSAccentColorName`), whatever accent the host Mac is set to. An NSAlert's
/// default button, a selection and a focus ring take the accent, and the app
/// cannot recolour the alert's button, so two hosts set to two accents would
/// otherwise draw two shots of one commit.
///
/// AppKit reads `AppleAccentColor` once, before the shots test runs, and
/// never again while the process runs, so the shots test's host process takes
/// it as a launch argument, whose domain outranks the host's settings. AppKit
/// gives -2 the meaning the multicolour setting has (it reads a missing or
/// unknown value as -2), and the argument's value is a property list integer
/// because a plain `-2` reads as another option.
enum ShotAccent {
    static let multicolor = -2
    static let launchArgument = "-AppleAccentColor <integer>-2</integer>"

    /// Fails unless `arguments`, the process's argument domain, sets the
    /// multicolour accent.
    static func check(_ arguments: [String: Any]) throws {
        let value = arguments["AppleAccentColor"]
        guard (value as? NSNumber)?.intValue == multicolor else {
            throw ShotError.accentNotMulticolor(value.map { "\($0)" })
        }
    }
}

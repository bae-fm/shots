import UIKit

/// The boxes of a window of the shots host app that the system fills with a
/// translucent material, whose colours come from what is behind it, so that
/// the check compares none of them with a board's.
@MainActor
enum ShotMaterial {
    /// The classes of the views that draw a material: one list of a system
    /// menu, the menu's own or a submenu's, and the glass of a popover, such
    /// as the one a confirmation dialog shows, with its tip. UIKit gives
    /// neither a public class, and its accessibility tree gives them no type
    /// that tells them from another container, so the host matches each view
    /// by its class's name. The harness's tests fail when a system version
    /// names one otherwise.
    private static let classes: Set<String> = [
        "_UIContextMenuListView", "_UIPopoverGlassBackground",
    ]

    /// The frames on the screen of the system menu lists and popover glass
    /// `view` shows.
    static func frames(in view: UIView) -> [CGRect] {
        if view.isHidden || view.alpha == 0 { return [] }
        if classes.contains(String(describing: type(of: view))) {
            return [
                UIAccessibility.convertToScreenCoordinates(
                    view.bounds,
                    in: view
                )
            ]
        }
        return view.subviews.flatMap(frames(in:))
    }
}

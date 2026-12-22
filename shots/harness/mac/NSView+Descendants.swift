import AppKit

extension NSView {
    /// The view and the views below it that are of `kind`, each before the ones
    /// below it.
    func views<Kind: NSView>(of kind: Kind.Type) -> [Kind] {
        ((self as? Kind).map { [$0] } ?? [])
            + subviews.flatMap { $0.views(of: kind) }
    }
}

extension NSWindow {
    /// The views of `kind` in the window, its title bar and toolbar included.
    func views<Kind: NSView>(of kind: Kind.Type) -> [Kind] {
        (contentView?.superview ?? contentView)?.views(of: kind) ?? []
    }
}

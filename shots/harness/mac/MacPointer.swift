import AppKit

/// Where the Mac's pointer is, in the window server's coordinates, and a way
/// to put it elsewhere.
@MainActor
protocol MacPointer {
    var location: CGPoint { get throws }

    func move(to point: CGPoint) throws
}

/// The pointer the person moves.
struct SystemPointer: MacPointer {
    var location: CGPoint {
        get throws {
            guard let event = CGEvent(source: nil) else {
                throw ShotError.pointerNotRead
            }
            return event.location
        }
    }

    /// CoreGraphics sends no event for the move, so macOS does not count it
    /// as the person's input, which would end the Mac's window tests.
    func move(to point: CGPoint) throws {
        let error = CGWarpMouseCursorPosition(point)
        guard error == .success else {
            throw ShotError.pointerNotMoved(error)
        }
    }
}

extension ShotDisplay {
    /// The vendor number of each virtual display that builds makes.
    private static let vendor: UInt32 = 0xB11D

    /// Whether builds made the display `id`, which no person sees.
    static func isVirtual(_ id: CGDirectDisplayID) -> Bool {
        CGDisplayVendorNumber(id) == vendor
    }

    /// Moves `pointer` from this display to the middle of one the person
    /// sees, the one with the menu bar if it can. A pointer on another display
    /// stays where it is, since the person may be using it.
    ///
    /// SwiftUI asks a window where the pointer is after an update and hovers
    /// the view under it, with no event that `PersonInputDrop` could drop. No
    /// window on this display is under a pointer on another: neither the
    /// scene's own, nor a sheet's, which SwiftUI makes, nor a panel of the
    /// app's. builds runs a window test only while nobody uses the Mac, and
    /// runs it again when the person's input reached it, so the pointer stays
    /// away while a scene is drawn.
    func moveAway(_ pointer: some MacPointer) throws {
        guard CGDisplayBounds(id).contains(try pointer.location) else { return }
        // AppKit lists the screen with the menu bar first.
        let seen = NSScreen.screens.compactMap(\.shotDisplayNumber)
            .first { !Self.isVirtual($0) }
        guard let seen else { throw ShotError.noDisplayForPointer }
        let bounds = CGDisplayBounds(seen)
        try pointer.move(to: CGPoint(x: bounds.midX, y: bounds.midY))
    }
}

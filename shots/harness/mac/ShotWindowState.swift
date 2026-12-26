import AppKit

/// What the window server and the displays held when a scene's window was
/// not shown: the failure names it, so whoever reads the failure sees why
/// the window was missing.
struct ShotWindowState: Sendable, Equatable {
    /// The window server's entry for one window, which it lists whether or
    /// not the window is on the screen.
    struct Entry: Sendable, Equatable {
        let id: CGWindowID
        let frame: CGRect
        let layer: Int
        let onScreen: Bool
        /// The process of the window's app.
        let pid: pid_t
        /// The app's name; nil when the window server gives none.
        let owner: String?
    }

    /// One display AppKit lists.
    struct Display: Sendable, Equatable {
        let id: CGDirectDisplayID
        let frame: CGRect
        let scale: CGFloat
    }

    /// The window server's entry for one of the scene's windows, or nil when
    /// it lists none.
    struct Listing: Sendable, Equatable {
        let id: CGWindowID
        let entry: Entry?
    }

    /// A window of this process the scene did not ask for.
    struct Other: Sendable, Equatable {
        let entry: Entry
        let className: String
    }

    /// What the window server's list of windows says.
    enum WindowList: Sendable, Equatable {
        /// One listing for each of the scene's windows, in order, and every
        /// other window of this process that the window server shows on the
        /// screen, with the class AppKit gives it: a window left over from
        /// an earlier scene can cover one of the scene's. `inFront` holds the
        /// windows of other processes that it shows on the shot display in
        /// front of the backmost of the scene's, front first: such a window
        /// can cover the scene's.
        case read([Listing], others: [Other], inFront: [Entry])
        /// The window server gave no list.
        case unread
    }

    let windows: WindowList
    let displays: [Display]
    /// The display the scene is drawn on.
    let shotDisplay: CGDirectDisplayID
    /// Who holds that display (`ShotDisplay.holder`).
    let holder: String

    /// The state now, for the windows numbered `windowIDs`.
    @MainActor
    static func read(
        windowIDs: [CGWindowID],
        on display: ShotDisplay
    ) -> Self {
        func list(_ option: CGWindowListOption) -> [[String: Any]]? {
            CGWindowListCopyWindowInfo(option, kCGNullWindowID)
                as? [[String: Any]]
        }
        return Self(
            windows: windowList(
                windowIDs,
                listed: list(.optionAll),
                onScreen: list(.optionOnScreenOnly),
                shotBounds: CGDisplayBounds(display.id)
            ),
            displays: NSScreen.screens.compactMap { screen in
                screen.shotDisplayNumber.map {
                    Display(
                        id: $0,
                        frame: screen.frame,
                        scale: screen.backingScaleFactor
                    )
                }
            },
            shotDisplay: display.id,
            holder: display.holder
        )
    }

    /// What the window server's lists say of the windows numbered
    /// `windowIDs`, drawn on the display with `shotBounds` in its
    /// coordinates: `listed` is its list of all windows, and `onScreen` its
    /// list of the windows on the screen, which is in order from the front.
    /// Either is nil when it gave none.
    @MainActor
    static func windowList(
        _ windowIDs: [CGWindowID],
        listed: [[String: Any]]?,
        onScreen: [[String: Any]]?,
        shotBounds: CGRect
    ) -> WindowList {
        guard let listed, let onScreen else { return .unread }
        let entries = listed.compactMap(entry(from:))
        let ours = Set(ownWindowIDs(in: listed))
        let classes = Dictionary(
            NSApplication.shared.windows.map {
                (CGWindowID($0.windowNumber), $0.className)
            },
            uniquingKeysWith: { first, _ in first }
        )
        let fromFront = onScreen.compactMap(entry(from:))
        let backmost = fromFront.lastIndex { windowIDs.contains($0.id) }
        let inFront =
            backmost.map { index in
                fromFront[..<index]
                    .filter {
                        $0.pid != getpid() && $0.frame.intersects(shotBounds)
                    }
            }
        return .read(
            windowIDs.map { id in
                Listing(id: id, entry: entries.first { $0.id == id })
            },
            others:
                entries.filter {
                    ours.contains($0.id) && $0.onScreen
                        && !windowIDs.contains($0.id)
                }
                .map {
                    Other(entry: $0, className: classes[$0.id] ?? "unknown")
                },
            // With none of the scene's windows on the screen, no window is
            // in front of one.
            inFront: inFront ?? []
        )
    }

    /// The numbers of this process's windows among those that `listed`, the
    /// window server's list, describes, in its order.
    static func ownWindowIDs(in listed: [[String: Any]]) -> [CGWindowID] {
        let pid = Int(getpid())
        return listed.compactMap { info in
            guard info[kCGWindowOwnerPID as String] as? Int == pid else {
                return nil
            }
            return (info[kCGWindowNumber as String] as? Int)
                .map(CGWindowID.init)
        }
    }

    /// The entry the window server's description of a window gives, or nil
    /// when the description lacks its number, frame or process.
    static func entry(from info: [String: Any]) -> Entry? {
        guard
            let number = info[kCGWindowNumber as String] as? Int,
            let bounds = info[kCGWindowBounds as String] as? [String: Any],
            let frame = CGRect(
                dictionaryRepresentation: bounds as CFDictionary
            ),
            let pid = info[kCGWindowOwnerPID as String] as? Int
        else { return nil }
        return Entry(
            id: CGWindowID(number),
            frame: frame,
            layer: info[kCGWindowLayer as String] as? Int ?? 0,
            // The window server leaves the key out for a window that is not
            // on the screen.
            onScreen: info[kCGWindowIsOnscreen as String] as? Bool ?? false,
            pid: pid_t(pid),
            // Reading the app's name takes no screen recording permission,
            // as reading a window's title would.
            owner: info[kCGWindowOwnerName as String] as? String
        )
    }

    /// The state as the failure prints it.
    var description: String {
        let windowLines: [String] =
            switch windows {
            case .unread:
                ["the window server gave no list of windows"]
            case .read(let listings, let others, let inFront):
                listings.map(\.description) + others.map(\.description)
                    + inFront.map(\.inFrontDescription)
            }
        let displayLines = displays.map {
            "display \($0.id)\($0.id == shotDisplay ? " (the shot display)" : ""): "
                + "frame \($0.frame), \($0.scale)x"
        }
        return
            (windowLines + displayLines
            + ["shot display held as: \(holder)"])
            .joined(separator: "; ")
    }
}

extension ShotWindowState.Listing: CustomStringConvertible {
    var description: String {
        entry.map {
            "window \(id): window server frame \($0.frame), "
                + "layer \($0.layer), "
                + "\($0.onScreen ? "on" : "not on") the screen"
        } ?? "window \(id): the window server lists no entry"
    }
}

extension ShotWindowState.Other: CustomStringConvertible {
    var description: String {
        "other window \(entry.id) (\(className)) of this process: "
            + "window server frame \(entry.frame), layer \(entry.layer), "
            + "on the screen"
    }
}

extension ShotWindowState.Entry {
    /// A window of another process in front of the scene's.
    fileprivate var inFrontDescription: String {
        let app =
            if let owner { owner }
            else { "an app with no name" }
        return "window \(id) of \(app) (pid \(pid)) in front of the scene's: "
            + "window server frame \(frame), layer \(layer)"
    }
}

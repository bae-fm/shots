import CoreGraphics

/// The window server, another process, as the check for windows left up reads
/// it.
@MainActor
protocol MacWindowServer {
    /// Whether it shows window `id` on the screen, or gives no list that says
    /// it does not.
    func mayShow(_ id: CGWindowID) -> Bool
}

/// The Mac's window server.
struct SystemWindowServer: MacWindowServer {
    func mayShow(_ id: CGWindowID) -> Bool {
        guard
            let listed = CGWindowListCopyWindowInfo(
                [.optionIncludingWindow],
                id
            ) as? [[String: Any]]
        else { return true }
        // The window server leaves the key out for a window that is not on
        // the screen.
        return listed.contains {
            $0[kCGWindowIsOnscreen as String] as? Bool == true
        }
    }
}

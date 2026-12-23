import CoreGraphics

/// The window server, another process, as the pictures of a scene and the check
/// for windows left up read it.
@MainActor
protocol MacWindowServer: Sendable {
    /// Whether it shows window `id` on the screen, or gives no list that says
    /// it does not.
    func mayShow(_ id: CGWindowID) -> Bool

    /// This app's windows in the part of the screen under `area`, in the
    /// window server's coordinates, as the server shows them, with their
    /// shadows and rims.
    func picture(of area: CGRect, sceneId: String) async throws -> CGImage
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

    /// macOS shows the person no prompt for a picture of windows that the app
    /// names and that are its own, and asks tccd, its permission service,
    /// about the app at the process's first picture alone. A capture of an
    /// area of the screen requests the screen recording permission, and macOS
    /// then prompts the person again for each new build of an app signed ad
    /// hoc. A ScreenCaptureKit capture through a content filter prompts
    /// nobody, but leaves out the windows' shadows and rims and asks tccd at
    /// each picture. tccd opens files for each question: the questions of a
    /// few test processes that take pictures side by side use up its file
    /// limit, and tccd then denies every process on the Mac what it asks for.
    @concurrent
    nonisolated func picture(
        of area: CGRect,
        sceneId: String
    ) async throws -> CGImage {
        guard let windowListImage = Self.windowListImage else {
            throw ShotError.noWindowListImage
        }
        guard
            let listed = CGWindowListCopyWindowInfo(
                [.optionOnScreenOnly],
                kCGNullWindowID
            ) as? [[String: Any]]
        else { throw ShotError.noPicture(sceneId) }
        // The function draws the windows in the order of its array, the front
        // one first, as the window server lists them. The array's values are
        // the window numbers themselves, not objects.
        var windows = ShotWindowState.ownWindowIDs(in: listed)
            .map { UnsafeRawPointer(bitPattern: UInt($0)) }
        guard
            let array = CFArrayCreate(nil, &windows, windows.count, nil),
            let image = windowListImage(area, array, [])
        else { throw ShotError.noPicture(sceneId) }
        return image.takeRetainedValue()
    }

    /// CoreGraphics' `CGWindowListCreateImageFromArray`, or nil when it
    /// exports none. The SDK marks the function obsolete as of macOS 15, so
    /// Swift code can reach it by its symbol but not by its name.
    nonisolated private static let windowListImage = LoadedFunction.named(
        "CGWindowListCreateImageFromArray",
        as: WindowListImage.self
    )

    private typealias WindowListImage =
        @convention(c) (CGRect, CFArray, CGWindowImageOption) ->
        Unmanaged<CGImage>?
}

import AppKit
import Testing

@testable import ShotHarness

/// A turn in this Mac's foreground, which a test holds while this app takes
/// the key focus. As a test's trait, it lasts for the whole test.
///
/// The Mac has one key focus, whichever display a window is on, and other
/// test runs, such as those of an app that uses the harness, take it in turns
/// too: an app that activates in the middle of another run's turn takes the
/// focus from that run, and one that hands the focus back after that turn
/// activates the other run's app outside its turn. The runs take turns by
/// locking one file in the user's temporary folder, whose name is fixed
/// between them.
struct MacTurn: TestTrait, TestScoping {
    /// macOS names no temporary folder for the user.
    private struct NoTemporaryFolder: Error {}

    private static let lockName = "bae-foreground.lock"

    /// The bundle identifiers of the apps that host the other runs' tests. A
    /// host in front as a turn begins is left over from a turn that ended, so
    /// it gets no key focus back.
    static let testHosts: Set<String> = [
        "fm.bae.desktop.xcode",
        "fm.bae.desktop.uitests",
        "fm.bae.bae",
    ]

    /// Whether a test of this run holds the foreground now. The tests that
    /// take turns run one at a time (`ShotDisplayTests`).
    @MainActor
    private static var isHeld = false

    func provideScope(
        for test: Test,
        testCase: Test.Case?,
        performing function: @Sendable () async throws -> Void
    ) async throws {
        try await Self.run(function)
    }

    /// Runs `body` during a turn, the test's own when it holds one. The app is
    /// inactive again before the turn ends, however `body` ended.
    @MainActor
    static func run<Value>(
        _ body: @MainActor () async throws -> Value
    ) async throws -> Value {
        guard !isHeld else { return try await body() }
        let lock = try await takeLock()
        isHeld = true
        // Closing the file releases its lock.
        defer {
            isHeld = false
            close(lock)
        }
        let result: Result<Value, any Error>
        do { result = .success(try await body()) }
        catch { result = .failure(error) }
        do {
            try await ShotRenderer.leaveKeyFocus(
                .launch,
                returningTo: ShotRenderer.finder,
                by: ContinuousClock.now.advanced(by: HangGuard.duration)
            )
        }
        catch {
            Issue.record(error, "The test kept the Mac's key focus.")
        }
        return try result.get()
    }

    /// Fails the run for each time this app becomes active, or one of its
    /// windows becomes key, outside a turn, from now until the process ends.
    /// A panel that does not activate the app takes the key focus as it
    /// becomes key.
    @MainActor
    static func requireForKeyFocus() {
        for change in [
            NSApplication.didBecomeActiveNotification,
            NSWindow.didBecomeKeyNotification,
        ] {
            _ = NotificationCenter.default.addObserver(
                forName: change,
                object: nil,
                queue: nil
            ) { _ in
                MainActor.assumeIsolated {
                    guard !isHeld else { return }
                    Issue.record(
                        "\(change.rawValue) came outside a turn in the Mac's foreground: this app took the key focus from another test run. Give the test that takes it the MacTurn() trait."
                    )
                }
            }
        }
    }

    /// Opens the lock file and returns its descriptor once this process has
    /// locked it. The wait for another run's turn blocks a thread of its own
    /// queue, so the main actor stays free.
    private static func takeLock() async throws -> Int32 {
        let path = try userTemporaryFolder().appending(path: lockName).path
        return try await withCheckedThrowingContinuation { taken in
            DispatchQueue.global()
                .async {
                    taken.resume(with: Result { try lockFile(at: path) })
                }
        }
    }

    private static func lockFile(at path: String) throws -> Int32 {
        let file = open(path, O_RDWR | O_CREAT | O_CLOEXEC, 0o644)
        guard file >= 0 else { throw lastError() }
        while flock(file, LOCK_EX) != 0 {
            let error = lastError()
            guard error.code == Int(EINTR) else {
                close(file)
                throw error
            }
        }
        return file
    }

    /// The user's temporary folder, which every run of the user shares: a
    /// test's TMPDIR names a folder of its own.
    private static func userTemporaryFolder() throws -> URL {
        var path = [CChar](repeating: 0, count: Int(PATH_MAX))
        guard confstr(_CS_DARWIN_USER_TEMP_DIR, &path, path.count) > 0 else {
            throw NoTemporaryFolder()
        }
        return URL(filePath: String(cString: path), directoryHint: .isDirectory)
    }

    private static func lastError() -> NSError {
        NSError(domain: NSPOSIXErrorDomain, code: Int(errno))
    }
}

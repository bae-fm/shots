// swift-tools-version: 6.0
import PackageDescription

// The tests of the Mac harness's own code. An app compiles the harness's
// sources from the folder `builds shots harness mac` writes, never through
// this package. Run them with
// `builds display run -- swift test --package-path shots`: the window tests
// draw on the shot display that builds leases them and names in
// BUILDS_DISPLAY, and fail without one.
let package = Package(
    name: "ShotHarness",
    platforms: [.macOS(.v15)],
    targets: [
        .target(
            name: "ShotHarness",
            path: "harness",
            sources: ["mac", "swift"]
        ),
        .testTarget(
            name: "ShotHarnessTests",
            dependencies: ["ShotHarness"],
            path: "harness-tests/mac"
        ),
    ]
)

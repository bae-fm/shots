"""The shots workspace as coven's tools/bazel-build-gen/gen.py
builds it (the names gen.py's Settings lists). gen.py defines Config, HOST and
ROOT."""

# Every crate's tests, on this Mac. The Linux triples give each third-party
# crate targets that build for Linux (x86-64 on the cloud boxes), where
# //bazel/config:rust_exec=linux compiles proc macros.
CONFIGS = [
    Config(  # noqa: F821
        "dev",
        [HOST, "aarch64-unknown-linux-gnu", "x86_64-unknown-linux-gnu"],  # noqa: F821
        ["--workspace"],
        edges="normal,build,dev",
        what="cargo test --workspace on this Mac",
        # A name of this module's own, so that a workspace that takes it
        # (bae, builds) keeps its `crates`.
        universe="shots_crates",
        universe_folder=".",
    ),
]

# Every test target runs through bazel/rust_tests.py.
RUST_TEST_LOAD = "//bazel:rust_test.bzl"

# The crates' doc comments contain no Rust examples.
DOC_TESTS = False


# App repos build shots' Rust programs through the shots Bazel module and
# need the programs' dependencies.
CRATE_UNIVERSE_DEV_DEPENDENCY = False

# harness.rs embeds these sources through a macro.
MEMBER_COMPILE_DATA = {
    "shots": [":android_harness", ":mac_harness", ":ios_host", ":ios_shared", ":ios_tests"],
}

# The whole test run of the drawing code, and of the shots checker, takes
# minutes.
TEST_SIZES = {"drawing": "large", "shots": "large"}
# The pinned Chrome the tests draw with, so that none downloads it, and the file
# of its archive whose path tells a test where the archive is (MODULE.bazel,
# drawing/src/render/fixture.rs).
CHROME_FILE = "@chrome_mac_arm64//:chrome-mac-arm64/ABOUT"
_CHROME_DATA = ["@chrome_mac_arm64//:files", CHROME_FILE]
_CHROME_ENV = {"SHOTS_TEST_CHROME": f'"$(rlocationpath {CHROME_FILE})"'}
TEST_DATA = {"drawing": _CHROME_DATA, "shots": _CHROME_DATA}
# The drawing code's tests run on a Mac in the locale of a person's terminal, in
# which macOS's `pkill` and `pgrep` read command lines as UTF-8. Bazel gives a
# test no locale, which is the C one.
TEST_ENV = {
    "drawing": {**_CHROME_ENV, "LC_ALL": '"en_US.UTF-8"'},
    "shots": _CHROME_ENV,
}

# Apps compile the harness sources from the same module as the shots
# programs. The hosted iPhone tests use the Mac display without its renderer.
EXTRA = {
    "drawing": """
# The tests' script fills it (//bazel:chrome_test.bzl).
exports_files(["src/render/chrome/fonts.conf"])
""",
    "shots": """
filegroup(
    name = "style_files",
    srcs = [
        ".editorconfig",
        ".swift-format",
    ],
)

filegroup(
    name = "android_harness",
    srcs = glob(["harness/android/*.kt"]),
)

filegroup(
    name = "mac_harness",
    srcs = glob([
        "harness/mac/*.swift",
        "harness/swift/*.swift",
    ]),
)

# The Swift package of the Mac harness's own tests and the script that runs
# them, which //:mac_harness_tests runs.
filegroup(
    name = "mac_harness_package",
    srcs = [
        "Package.swift",
        ":mac_harness",
    ] + glob(["harness-tests/mac/*.swift"]),
)

exports_files([
    "harness-tests/ios/test.sh",
    "harness-tests/mac/test.sh",
])

# The Xcode project of the iOS harness's own tests, with the sources that it
# names, which //:ios_harness_tests runs.
filegroup(
    name = "ios_harness_project",
    srcs = [
        "harness-tests/ios/project.yml",
        ":ios_host",
        ":ios_shared",
        ":ios_tests",
    ] + glob(["harness-tests/ios/**/*.swift"]),
)

filegroup(
    name = "mac_display",
    srcs = [
        "harness/mac/HangGuard.swift",
        "harness/mac/NSScreen+ShotDisplayNumber.swift",
        "harness/mac/ShotDisplay.swift",
        "harness/mac/Wait.swift",
        "harness/swift/IdleReadings.swift",
    ],
)

filegroup(
    name = "ios_host",
    srcs = glob(["harness/ios/host/*.swift"]),
)

filegroup(
    name = "ios_shared",
    srcs = glob([
        "harness/ios/shared/*.swift",
        "harness/swift/*.swift",
    ]),
)

filegroup(
    name = "ios_tests",
    srcs = glob(["harness/ios/tests/*.swift"]),
)
""",
}

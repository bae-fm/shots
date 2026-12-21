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
    ),
]

# Every test target runs through bazel/rust_tests.py.
RUST_TEST_LOAD = "//bazel:rust_test.bzl"

# The crates' doc comments contain no Rust examples.
DOC_TESTS = False


def importable_crate_universe(generator):
    # App repos use shots' Rust programs through the shots Bazel module.
    # Keep their dependencies available when shots is not the root module.
    module = generator["crates_module"]()
    extension = 'use_extension("@rules_rust//crate_universe:extensions.bzl", "crate"'
    dev_extension = extension + ", dev_dependency = True)"
    if module.count(dev_extension) != 1:
        raise ValueError("The BUILD generator changed how it declares the crate universe.")
    return {"bazel/crates.MODULE.bazel": module.replace(dev_extension, extension + ")")}


EXTRA_FILES = importable_crate_universe

# The whole test run of the shots checker takes minutes.
TEST_SIZES = {"shots": "large"}

# Apps compile the harness sources from the same module as the shots
# programs. The hosted iPhone tests use the Mac display without its renderer.
EXTRA = {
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

exports_files(["harness-tests/mac/test.sh"])

filegroup(
    name = "mac_display",
    srcs = [
        "harness/mac/HangGuard.swift",
        "harness/mac/NSScreen+ShotDisplayNumber.swift",
        "harness/mac/ShotDisplay.swift",
        "harness/mac/Wait.swift",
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

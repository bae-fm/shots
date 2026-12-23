"""rust_test as the BUILD files call it (bazel/build_gen_config.py): each test
target runs its binary through bazel/rust_tests.py, in its crate's folder as
cargo runs it. The binary is the target <name>_binary, which the check
configuration's clippy lints and `bazel test` leaves out.

The tests of the targets in _DRAWING_IN_CHROME draw in Chrome: <name> runs them
on Linux (bazel/chrome_test.bzl), and <name>_mac runs on a Mac those of the
modules named `needs_mac`, which the Linux binary compiles without."""

load("@rules_python//python:py_binary.bzl", "py_binary")
load("@rules_python//python:py_test.bzl", "py_test")
load("@rules_rust//rust:defs.bzl", _rust_test = "rust_test")
load("//bazel:chrome_test.bzl", "chrome_test")

_DRAWING_IN_CHROME = [
    "//drawing:unit_tests",
    "//shots:unit_tests",
]

def rust_test(name, size = "medium", tags = [], data = [], env = None, exec_properties = None, target_compatible_with = None, **kwargs):
    package = native.package_name()
    binary = name + "_binary"
    _rust_test(
        name = binary,
        data = data,
        tags = tags + ["in-process"],
        target_compatible_with = target_compatible_with,
        **kwargs
    )
    args = [
        "$(rootpath :%s)" % binary,
        package,
        "--",
    ]
    on_mac = name
    if "//%s:%s" % (package, name) in _DRAWING_IN_CHROME:
        on_mac = name + "_mac"
        args = args + ["needs_mac::"]
        runner = name + "_runner"
        py_binary(
            name = runner,
            srcs = ["//bazel:rust_tests.py"],
            main = "//bazel:rust_tests.py",
            testonly = True,
            tags = ["manual"],
        )
        chrome_test(
            name = name,
            runner = ":" + runner,
            binary = ":" + binary,
            size = size,
            tags = tags,
            target_compatible_with = target_compatible_with,
        )
    py_test(
        name = on_mac,
        srcs = ["//bazel:rust_tests.py"],
        main = "//bazel:rust_tests.py",
        args = args,
        data = data + [":" + binary],
        env = env,
        exec_properties = exec_properties,
        size = size,
        tags = tags,
        target_compatible_with = target_compatible_with,
    )

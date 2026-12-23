"""rust_test as the BUILD files call it (bazel/build_gen_config.py): each test
target runs its binary through bazel/rust_tests.py, in its crate's folder as
cargo runs it. The binary is the target <name>_binary, which the check
configuration's clippy lints and `bazel test` leaves out."""

load("@rules_python//python:py_test.bzl", "py_test")
load("@rules_rust//rust:defs.bzl", _rust_test = "rust_test")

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
    py_test(
        name = name,
        srcs = ["//bazel:rust_tests.py"],
        main = "//bazel:rust_tests.py",
        args = [
            "$(rootpath :%s)" % binary,
            package,
            "--",
        ],
        data = data + [":" + binary],
        env = env,
        exec_properties = exec_properties,
        size = size,
        tags = tags,
        target_compatible_with = target_compatible_with,
    )

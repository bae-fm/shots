"""The test target of a Rust test binary whose tests draw in Chrome: the binary
built for Linux on x86-64 and run on a box, with the pinned Chrome, the
libraries it loads and the last resort font as data, as a drawing on Linux has
them (shots/rules.bzl)."""

load("@bazel_skylib//lib:shell.bzl", "shell")

# The cores the test asks its worker for, and how many of the binary's tests
# libtest runs at once. A test that draws opens one or two pages, and each of
# the others uses one core.
_CORES = "8"

def _to_linux_impl(_settings, _attr):
    return {"//command_line_option:platforms": str(Label("//bazel/platforms:linux_x86_64"))}

_to_linux = transition(
    implementation = _to_linux_impl,
    inputs = [],
    outputs = ["//command_line_option:platforms"],
)

# Chrome's helpers can outlive the test's process by a moment, so they end
# before their folder is deleted. Its path is short, as Chrome's socket needs
# (shots/src/render/chrome/given.rs).
_SCRIPT = """#!/bin/bash
temporary=$(mktemp -d /tmp/shots-XXXXXX) || exit 1
trap 'pkill -KILL -f -- "$temporary"; rm -rf "$temporary"' EXIT
export HOME="$temporary" BUILDS_ROOT="$temporary" SHOTS_TEST_TEMPORARY="$temporary"
export SHOTS_TEST_CHROME="$PWD"/{chrome}
export SHOTS_TEST_CHROME_LIBRARIES="$PWD"/{libraries}
export SHOTS_TEST_LAST_RESORT_FONT="$PWD"/{font}
export RUST_TEST_THREADS={threads}
{runner} {binary} {package} -- "$@"
"""

def _chrome_test_impl(ctx):
    runner = ctx.attr.runner[DefaultInfo]
    binary = ctx.attr.binary[DefaultInfo]
    libraries = ctx.attr._libraries.label
    script = ctx.actions.declare_file(ctx.label.name)
    ctx.actions.write(script, _SCRIPT.format(
        chrome = shell.quote(ctx.file._chrome.short_path),
        libraries = shell.quote("../" + libraries.workspace_name + "/usr/lib/x86_64-linux-gnu"),
        font = shell.quote(ctx.file._last_resort_font.short_path),
        threads = _CORES,
        runner = shell.quote("./" + runner.files_to_run.executable.short_path),
        binary = shell.quote(binary.files_to_run.executable.short_path),
        package = shell.quote(ctx.label.package),
    ), is_executable = True)
    runfiles = ctx.runfiles(
        files = [ctx.file._last_resort_font],
        transitive_files = depset(transitive = [
            ctx.attr._chrome_files[DefaultInfo].files,
            ctx.attr._libraries[DefaultInfo].files,
        ]),
    ).merge_all([runner.default_runfiles, binary.default_runfiles])
    return [DefaultInfo(executable = script, runfiles = runfiles)]

_chrome_test = rule(
    implementation = _chrome_test_impl,
    # On the rule, so that the test's own target platform is Linux: Bazel runs
    # a test on a platform that has its target platform's constraints.
    cfg = _to_linux,
    test = True,
    attrs = {
        "runner": attr.label(cfg = "target", executable = True, mandatory = True),
        "binary": attr.label(cfg = "target", executable = True, mandatory = True),
        "_chrome": attr.label(default = Label("@chrome_linux_x86_64//:chrome"), allow_single_file = True),
        "_chrome_files": attr.label(default = Label("@chrome_linux_x86_64//:files")),
        "_libraries": attr.label(default = Label("@chrome_libraries_linux_x86_64//:libraries")),
        "_last_resort_font": attr.label(default = Label("@last_resort_font//file"), allow_single_file = True),
    },
)

def chrome_test(name, runner, binary, **kwargs):
    """A test that runs <binary> through <runner> on Linux, with the Chrome.

    Args:
      name: The target's name.
      runner: The program that runs a Rust test binary as cargo would
        (bazel/rust_tests.py).
      binary: The Rust test binary.
      **kwargs: The attributes of every test.
    """
    _chrome_test(
        name = name,
        runner = runner,
        binary = binary,
        exec_properties = {"cpu_count": _CORES},
        **kwargs
    )

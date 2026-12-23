"""The test target of a Rust test binary whose tests draw in Chrome: the binary
built for Linux on x86-64 and run on a box, with the pinned Chrome, the
libraries it loads and the last resort font as data, as a drawing on Linux has
them (shots/rules.bzl)."""

load("@bazel_skylib//lib:shell.bzl", "shell")

# The cores the test asks its worker for. In a box's action log, three runs of
# tests that draw used 4.8 to 7.0 cores with _THREADS tests at once, 5.7 on
# average.
_CORES = "6"

# How many of the binary's tests libtest runs at once: more than the cores, since
# a test that draws spends part of its time waiting for its page.
_THREADS = "8"

def _to_linux_impl(_settings, _attr):
    return {"//command_line_option:platforms": str(Label("//bazel/platforms:linux_x86_64"))}

_to_linux = transition(
    implementation = _to_linux_impl,
    inputs = [],
    outputs = ["//command_line_option:platforms"],
)

# The tests' fixture links into their cache, as the unpacked pinned archive, the
# folder two above the file SHOTS_TEST_CHROME names (drawing/src/render/fixture.rs).
# The script makes that folder, with a launcher of the given Chrome with its
# libraries and its one font, so that the tests start that Chrome.
#
# Chrome puts a socket in the temporary folder, whose path Linux limits to 107
# bytes, so the folder is under /tmp. Chrome's helpers can outlive the test's
# process by a moment, so they end before the folder is deleted.
_SCRIPT = """#!/bin/bash
set -euo pipefail
temporary=$(mktemp -d /tmp/shots-XXXXXX)
trap 'pkill -KILL -f -- "$temporary" || true; rm -rf "$temporary"' EXIT
export HOME="$temporary" TMPDIR="$temporary" BUILDS_ROOT="$temporary"
archive="$temporary/archive/chrome-linux64"
mkdir -p "$archive" "$temporary/fonts"
cp {font} "$temporary/fonts/last-resort.ttf"
sed -e "s|@FONTS@|$temporary/fonts|" -e "s|@CACHE@|$temporary/fontconfig|" \\
    {fontconfig} > "$temporary/fonts.conf"
printf '#!/bin/bash\\nLD_LIBRARY_PATH=%q FONTCONFIG_FILE=%q exec %q "$@"\\n' \\
    "$PWD"/{libraries} "$temporary/fonts.conf" "$PWD"/{chrome} > "$archive/chrome"
chmod +x "$archive/chrome"
export SHOTS_TEST_CHROME="$archive/ABOUT"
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
        fontconfig = shell.quote(ctx.file._fontconfig.short_path),
        threads = _THREADS,
        runner = shell.quote("./" + runner.files_to_run.executable.short_path),
        binary = shell.quote(binary.files_to_run.executable.short_path),
        package = shell.quote(ctx.label.package),
    ), is_executable = True)
    runfiles = ctx.runfiles(
        files = [ctx.file._fontconfig, ctx.file._last_resort_font],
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
        "_fontconfig": attr.label(default = Label("//drawing:src/render/chrome/fonts.conf"), allow_single_file = True),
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

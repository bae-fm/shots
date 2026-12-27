"""The test that draws an app's scenes and compares each with its board.

`shots_test` wraps the test that takes an app's shots, its capture, in
`shots-test run` (shots/src/shots_test.rs): the run takes the app's part of the
selection (selection.bzl) and the drawings of its boards, runs the capture for
those scenes and writes `shots.json`, which says which of them differ and how,
into the test's undeclared outputs.

The capture's arguments are in none of its providers, so the caller gives the
same `args` to both.
"""

load("@bazel_skylib//lib:shell.bzl", "shell")

# The prefix of the variables that `shots-test run` sets for a capture, which
# the test does not inherit from its caller.
_CAPTURE_VARIABLES = "BUILDS_SHOTS_"

def _shots_test_impl(ctx):
    part = [file for file in ctx.files.selection if not file.is_directory]
    boards = [file for file in ctx.files.selection if file.is_directory]
    if len(part) != 1:
        fail("%s: the selection has %d files beside its drawings, and needs one part" % (ctx.label, len(part)))
    command = [
        ctx.executable._program.short_path,
        "run",
        "--app",
        ctx.attr.platform,
        "--selection",
        part[0].short_path,
    ]
    if boards:
        command += ["--boards"] + [folder.short_path for folder in boards]
    command += ["--", ctx.executable.capture.short_path]
    script = ctx.actions.declare_file(ctx.label.name)
    ctx.actions.write(
        script,
        "#!/bin/sh\nexec %s \"$@\"\n" % " ".join([shell.quote(word) for word in command]),
        is_executable = True,
    )
    runfiles = ctx.runfiles(
        files = [ctx.executable.capture, ctx.file.settings] + ctx.files.selection + ctx.files.data,
    ).merge_all([
        ctx.attr.capture[DefaultInfo].default_runfiles,
        ctx.attr._program[DefaultInfo].default_runfiles,
    ])
    providers = [DefaultInfo(executable = script, runfiles = runfiles)]
    if RunEnvironmentInfo in ctx.attr.capture:
        environment = ctx.attr.capture[RunEnvironmentInfo]
        providers.append(RunEnvironmentInfo(
            environment = environment.environment,
            inherited_environment = [
                name
                for name in environment.inherited_environment
                if not name.startswith(_CAPTURE_VARIABLES)
            ],
        ))
    return providers

_ATTRS = {
    "capture": attr.label(
        cfg = "target",
        executable = True,
        mandatory = True,
        doc = "The test that takes the app's shots.",
    ),
    "data": attr.label_list(allow_files = True, doc = "The files that `args` names with $(rootpath)."),
    "platform": attr.string(mandatory = True, values = ["mac", "ios", "android", "gpui"]),
    "selection": attr.label(
        allow_files = True,
        mandatory = True,
        doc = "The app's part of the selection and the drawings of its boards.",
    ),
    "settings": attr.label(allow_single_file = True, mandatory = True, doc = "The repo's .shots."),
    "_program": attr.label(
        default = Label("//shots:shots-test"),
        executable = True,
        # The platform the test runs on, which is not the target platform when a
        # Mac test is built for a Linux target.
        cfg = config.exec("test"),
    ),
}

_mac_shots_test = rule(
    implementation = _shots_test_impl,
    doc = "The rule of `shots_test` for Mac and iPhone apps.",
    attrs = _ATTRS,
    exec_groups = {
        "test": exec_group(exec_compatible_with = [str(Label("@platforms//os:macos"))]),
    },
    test = True,
)

_linux_shots_test = rule(
    implementation = _shots_test_impl,
    doc = "The rule of `shots_test` for Android and GPUI apps.",
    attrs = _ATTRS,
    exec_groups = {
        "test": exec_group(exec_compatible_with = [
            str(Label("@platforms//os:linux")),
            str(Label("@platforms//cpu:x86_64")),
        ]),
    },
    test = True,
)

def shots_test(name, platform, capture, **kwargs):
    """A test that draws an app's scenes and compares each with its board.

    Args:
      name: The target's name.
      platform: The app, `mac`, `ios`, `android` or `gpui`.
      capture: The test that takes the app's shots.
      **kwargs: The attributes of a test, such as `args`, `shard_count`,
        `tags` and `exec_properties`.
    """
    test = _mac_shots_test if platform in ["mac", "ios"] else _linux_shots_test
    test(
        name = name,
        platform = platform,
        capture = capture,
        # Strings, so that the app repo's names resolve them.
        selection = "@shots_selection//:" + platform,
        settings = "//:.shots",
        **kwargs
    )

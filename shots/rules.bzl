"""The rules that draw an app's boards and compare its shots with them, as
Bazel actions, so that Bazel's action cache and its remote store keep each
board picture and each comparison by what it is made from.

selection.bzl declares the design system, preparing and drawing targets for
the screens of a selection. The BUILD file of a take folder, which take.bzl
gives to the app's repo, can declare these targets too, and a `shots_recheck`
for each screen to compare again.
Where each action runs (drawing/src/draw_program.rs,
src/compare_program.rs):

- ShotsDesignSystem and ShotsPrepare run on Linux on x86-64: they read and
  write design files. The design system's bundler runs on the build's Python.
- ShotsDraw of Mac and iPhone boards runs on a Mac: those boards draw text in
  Apple's SF fonts, whose license covers Apple's systems, and the SF Mono files
  the pages load are Terminal.app's. It downloads the pinned Chrome into the
  build volume.
- ShotsDraw of Android, GPUI and web boards runs on Linux on x86-64: the pinned
  Chrome, the Debian libraries it loads and Unicode's Last Resort font are
  inputs of the action (MODULE.bazel), and the pages draw with the design
  system's fonts and no font of the machine.
- ShotsMatch, ShotsCompare and ShotsRecheck run on Linux on x86-64: the
  comparing program reads pictures, element lists and design files. A take's
  findings and those of its base's run, which the program compares again, thus
  come from one platform: a Mac and Linux can differ in the last digit of a
  colour distance.

The app's repo registers the Linux execution platform and compiles the programs
with a Linux Rust toolchain, as its `box` config does.
"""

load("@bazel_skylib//lib:shell.bzl", "shell")

# The exec group of the actions that build the design system and gather what a
# group's boards are drawn from.
_PREPARING = "preparing"

# The exec group of the actions that compare.
_COMPARING = "comparing"

# The exec group of the action that draws: a shots_draw target asks its worker
# for the action's cores under this group's name.
_DRAWING = "drawing"

# The cores a drawing action asks its worker for, as the worker's `cpu_count`.
# The action draws its boards one at a time, each on one page of a Chrome of
# its own (drawing/src/render.rs, `draw_with`), and a drawing page keeps up to two
# cores busy: Chrome's renderer, its one raster thread, its compositor and its
# browser process. In the action logs of two Macs, 37,000 drawing actions used
# 1.6 cores on average while their Mac had cores free, 1.9 at the 90th
# percentile and 2.3 at most. The worker counts these cores, so the page takes
# none of the host's page slots (drawing/src/render/chrome.rs, `Pages`).
_DRAWING_CORES = "2"

_ON_A_MAC = exec_group(exec_compatible_with = [str(Label("@platforms//os:macos"))])

_ON_LINUX = exec_group(exec_compatible_with = [
    str(Label("@platforms//os:linux")),
    str(Label("@platforms//cpu:x86_64")),
])

_PREPARING_EXEC_GROUPS = {_PREPARING: _ON_LINUX}

_COMPARING_EXEC_GROUPS = {_COMPARING: _ON_LINUX}

# A drawing on Linux runs `sh`, `pkill` and `pgrep`, which end what Chrome
# leaves behind (drawing/src/render/chrome.rs, `Watchdog`).
_LINUX_PATH = {"PATH": "/usr/bin:/bin"}

def _program(target, group):
    return attr.label(
        default = Label(target),
        executable = True,
        cfg = config.exec(group),
    )

def _design_system_impl(ctx):
    out = ctx.actions.declare_directory(ctx.label.name)
    python = ctx.attr._python[platform_common.ToolchainInfo].py3_runtime
    ctx.actions.run(
        executable = ctx.executable._draw,
        arguments = ["design-system", "--root", ".", "--python", python.interpreter.path, "--into", out.path],
        inputs = depset(ctx.files.inputs, transitive = [ctx.attr._python[DefaultInfo].files]),
        outputs = [out],
        exec_group = _PREPARING,
        mnemonic = "ShotsDesignSystem",
        progress_message = "Building the design system the boards load",
    )
    return [DefaultInfo(files = depset([out]))]

shots_design_system = rule(
    implementation = _design_system_impl,
    doc = "The design system the boards load, built from the repo's files.",
    attrs = {
        "inputs": attr.label_list(allow_files = True, doc = "The repo's design files and .shots."),
        "_draw": _program("//drawing:shots-draw", _PREPARING),
        "_python": attr.label(
            default = Label("@rules_python//python:current_py_toolchain"),
            cfg = config.exec(_PREPARING),
            doc = "The Python that runs the design system's build-bundle.py.",
        ),
    },
    exec_groups = _PREPARING_EXEC_GROUPS,
)

def _names(names):
    flags = []
    for name in names:
        flags += ["--name", name]
    return flags

_Drawings = provider(fields = {
    "folder": "The pictures, element lists and hashes at one scale.",
    "names": "The scenes the folder contains.",
})

_Prepared = provider(fields = {
    "folders": "The folder of each group, by the name of the group's shots_draw target.",
})

def _prepare_impl(ctx):
    folders = {}
    groups = []
    for group, names in ctx.attr.groups.items():
        folder = ctx.actions.declare_directory(group + ".inputs")
        folders[group] = folder
        groups.append({"names": names, "into": folder.path})
    params = ctx.actions.declare_file(ctx.label.name + ".groups.json")
    ctx.actions.write(params, json.encode(groups))
    ctx.actions.run(
        executable = ctx.executable._draw,
        arguments = ["prepare-groups", "--root", ".", "--design-system", ctx.file.design_system.path, "--groups", params.path],
        inputs = ctx.files.inputs + [ctx.file.design_system, params],
        outputs = folders.values(),
        exec_group = _PREPARING,
        mnemonic = "ShotsPrepare",
        progress_message = "Gathering what the boards of %{label} are drawn from",
    )
    return [DefaultInfo(files = depset(folders.values())), _Prepared(folders = folders)]

shots_prepare = rule(
    implementation = _prepare_impl,
    doc = """The folder each group of scenes is drawn from, written by one step.

    A group's folder, `<group>.inputs`, has what the pictures of the group's
    scenes depend on, so an edit elsewhere in the design leaves the folder,
    and the group's cached pictures, as they were. A `shots_draw` target
    named like the group takes its folder from this target.""",
    attrs = {
        "design_system": attr.label(allow_single_file = True, mandatory = True),
        "inputs": attr.label_list(allow_files = True, doc = "The repo's design files and .shots."),
        "groups": attr.string_list_dict(mandatory = True, doc = "The scenes of each group, by the name of the group's shots_draw target."),
        "_draw": _program("//drawing:shots-draw", _PREPARING),
    },
    exec_groups = _PREPARING_EXEC_GROUPS,
)

def _draw(ctx, chrome_arguments, chrome_inputs, env):
    """Draws the target's boards with the Chrome that <chrome_arguments> name,
    whose files are <chrome_inputs>."""
    if ctx.attr.prepared:
        prepared = ctx.attr.prepared[_Prepared].folders[ctx.label.name]
    else:
        if not ctx.file.design_system:
            fail("%s needs `prepared`, or `design_system` and `inputs` to gather its own folder" % ctx.label)
        prepared = ctx.actions.declare_directory(ctx.label.name + ".inputs")
        ctx.actions.run(
            executable = ctx.executable._prepare,
            arguments = ["prepare", "--root", ".", "--design-system", ctx.file.design_system.path] +
                        _names(ctx.attr.names) + ["--into", prepared.path],
            inputs = ctx.files.inputs + [ctx.file.design_system],
            outputs = [prepared],
            exec_group = _PREPARING,
            mnemonic = "ShotsPrepare",
            progress_message = "Gathering what the boards of %{label} are drawn from",
        )
    out = ctx.actions.declare_directory(ctx.label.name)
    ctx.actions.run(
        executable = ctx.executable._draw,
        arguments = ["draw", "--root", prepared.path, "--scale", ctx.attr.scale] + chrome_arguments +
                    _names(ctx.attr.names) + ["--into", out.path],
        inputs = depset([prepared], transitive = chrome_inputs),
        outputs = [out],
        env = env,
        exec_group = _DRAWING,
        mnemonic = "ShotsDraw",
        progress_message = "Drawing the boards of %{label}",
    )
    return [DefaultInfo(files = depset([out])), _Drawings(folder = out, names = ctx.attr.names)]

def _draw_on_mac_impl(ctx):
    return _draw(ctx, ["--volume", ctx.attr.volume], [], {})

def _draw_on_linux_impl(ctx):
    libraries = ctx.attr._libraries.label.workspace_root + "/usr/lib/x86_64-linux-gnu"
    return _draw(
        ctx,
        ["--chrome", ctx.file._chrome.path, "--chrome-libraries", libraries, "--last-resort-font", ctx.file._last_resort_font.path],
        [ctx.attr._chrome_files[DefaultInfo].files, ctx.attr._libraries[DefaultInfo].files, depset([ctx.file._last_resort_font])],
        _LINUX_PATH,
    )

_DRAW_ATTRS = {
    "design_system": attr.label(allow_single_file = True, doc = "The built design system, for a target without `prepared`."),
    "inputs": attr.label_list(allow_files = True, doc = "The repo's design files and .shots, for a target without `prepared`."),
    "prepared": attr.label(providers = [_Prepared], doc = "The shots_prepare target whose folder for this target's group the drawing reads. Without it, the target gathers its own folder."),
    "names": attr.string_list(mandatory = True, doc = "The scenes whose boards to draw."),
    "scale": attr.string(mandatory = True, doc = "The pixels per point to draw at."),
    "_prepare": _program("//drawing:shots-draw", _PREPARING),
}

_shots_draw_on_mac = rule(
    implementation = _draw_on_mac_impl,
    doc = "The rule of `shots_draw` for Mac and iPhone boards.",
    attrs = _DRAW_ATTRS | {
        "volume": attr.string(mandatory = True, doc = "The build volume, whose caches hold the pinned Chrome."),
        "_draw": _program("//drawing:shots-draw", _DRAWING),
    },
    exec_groups = {_DRAWING: _ON_A_MAC, _PREPARING: _ON_LINUX},
)

_shots_draw_on_linux = rule(
    implementation = _draw_on_linux_impl,
    doc = "The rule of `shots_draw` for Android, GPUI and web boards.",
    attrs = _DRAW_ATTRS | {
        "_chrome": attr.label(default = Label("@chrome_linux_x86_64//:chrome"), allow_single_file = True),
        "_chrome_files": attr.label(default = Label("@chrome_linux_x86_64//:files")),
        "_libraries": attr.label(default = Label("@chrome_libraries_linux_x86_64//:libraries")),
        "_last_resort_font": attr.label(default = Label("@last_resort_font//file"), allow_single_file = True),
        "_draw": _program("//drawing:shots-draw", _DRAWING),
    },
    exec_groups = {_DRAWING: _ON_LINUX, _PREPARING: _ON_LINUX},
)

def shots_draw(name, platform, volume = None, **kwargs):
    """The pictures of the boards of a group of scenes at one scale, each with its element list and hash.

    A step first copies what the pictures depend on into a folder, so an edit
    elsewhere in the design leaves the drawing's inputs, and its cached
    pictures, as they were. With `prepared`, a `shots_prepare` target writes
    the folders of many groups in one step; without it, the target writes its
    own. The drawing action asks its worker for
    `_DRAWING_CORES` cores.

    Args:
      name: The target's name.
      platform: The platform of the scenes' app (`mac`, `ios`, `android`,
        `gpui` or `web`), which decides where the boards are drawn.
      volume: The build volume, whose caches hold the Chrome that a drawing of
        Mac or iPhone boards downloads. A drawing on Linux reads none of it.
      **kwargs: The attributes of the rule: `design_system`, `inputs`, `names`, `prepared` and `scale`.
    """
    exec_properties = {_DRAWING + ".cpu_count": _DRAWING_CORES}
    if platform in ["mac", "ios"]:
        _shots_draw_on_mac(name = name, volume = volume, exec_properties = exec_properties, **kwargs)
    elif platform in ["android", "gpui", "web"]:
        _shots_draw_on_linux(name = name, exec_properties = exec_properties, **kwargs)
    else:
        fail("%s: no platform is named %r" % (name, platform))

def _recheck_impl(ctx):
    out = ctx.actions.declare_file(ctx.label.name + ".json")
    failing = []
    for choice in ctx.attr.failing:
        failing += ["--failing", choice]
    ctx.actions.run(
        executable = ctx.executable._compare,
        arguments = ["recheck", "--report", ctx.file.findings.dirname, "--into", out.path] + failing,
        inputs = ctx.files.findings + ctx.files.pictures,
        outputs = [out],
        exec_group = _COMPARING,
        mnemonic = "ShotsRecheck",
        progress_message = "Comparing a report's shots again for %{label}",
    )
    return [DefaultInfo(files = depset([out]))]

shots_recheck = rule(
    implementation = _recheck_impl,
    doc = "The findings.json of a report as the comparing program makes it.",
    attrs = {
        "failing": attr.string_list(doc = "The warning kinds that fail an app's scenes, each as <app>:<kind>. A take gives none: it compares with the report's records by their kinds."),
        "findings": attr.label(allow_single_file = True, mandatory = True, doc = "The report's findings.json."),
        "pictures": attr.label_list(allow_files = True, doc = "The report's pictures and element lists."),
        "_compare": _program("//shots:shots-compare", _COMPARING),
    },
    exec_groups = _COMPARING_EXEC_GROUPS,
)

def _repo_path(ctx, folder):
    return ctx.label.workspace_root + "/" + folder if ctx.label.workspace_root else folder

def _match(ctx, drawing, settings, taken):
    # Keep the commit, reference and capture logs out of the pixel comparison.
    # A change in another screen's pictures leaves this action cached.
    out = ctx.actions.declare_file(ctx.label.name + ".pairs/" + drawing.folder.basename + ".json")
    ctx.actions.run(
        executable = ctx.executable._compare,
        arguments = [
            "match",
            "--taken",
            _repo_path(ctx, ctx.attr.taken_folder),
            "--boards",
            drawing.folder.path,
            "--into",
            out.path,
        ] + _names(drawing.names),
        inputs = [drawing.folder] + settings + [f for name in drawing.names for f in taken.get(name, [])],
        outputs = [out],
        exec_group = _COMPARING,
        mnemonic = "ShotsMatch",
        progress_message = "Comparing pictures and elements for " + drawing.folder.basename,
    )
    return out

def _compare_impl(ctx):
    out = ctx.actions.declare_directory(ctx.label.name)
    output = ctx.actions.declare_file(ctx.label.name + ".txt")
    args = [
        "compare",
        "--app",
        ctx.attr.app,
        "--select",
        ctx.attr.prefix,
        "--taken",
        _repo_path(ctx, ctx.attr.taken_folder),
        "--commit",
        ctx.attr.commit,
        "--into",
        out.path,
    ]
    if ctx.attr.windows:
        args.append("--windows")
    settings = [f for f in ctx.files.inputs if f.path == ".shots"]
    taken = {}
    for f in ctx.files.taken:
        taken.setdefault(f.basename.partition("@")[0], []).append(f)
    matched = []
    for drawn in ctx.attr.boards:
        drawing = drawn[_Drawings]
        result = _match(ctx, drawing, settings, taken)
        matched += [drawing.folder, result]
        args += ["--matched", drawing.folder.path, result.path]
    before = []
    if ctx.file.before_findings:
        before = [ctx.file.before_findings] + ctx.files.before_report
        args += [
            "--before-findings",
            ctx.file.before_findings.path,
            "--before-report",
            _repo_path(ctx, ctx.attr.before_report_folder),
        ]
    for scene in ctx.attr.added:
        args += ["--added", scene]

    # The comparison prints its findings and verdict; the step keeps what it
    # printed as an output, and shows it when the program could not compare.
    command = "{program} {args} > {output} 2>&1 || {{ cat {output} >&2; exit 1; }}".format(
        program = shell.quote(ctx.executable._compare.path),
        args = " ".join([shell.quote(arg) for arg in args]),
        output = shell.quote(output.path),
    )
    ctx.actions.run_shell(
        command = command,
        tools = [ctx.executable._compare],
        inputs = ctx.files.inputs + ctx.files.taken + matched + before,
        outputs = [out, output],
        exec_group = _COMPARING,
        mnemonic = "ShotsCompare",
        progress_message = "Checking regressions and writing the report for %{label}",
    )
    return [DefaultInfo(files = depset([out, output]))]

shots_compare = rule(
    implementation = _compare_impl,
    doc = """The comparison of one prefix's shots with their boards and the base's
run: a folder with the report and the verdict (`exit-code`), and what the
comparison printed.""",
    attrs = {
        "added": attr.string_list(doc = "The prefix's scenes that the branch adds, which its merge base does not declare."),
        "app": attr.string(mandatory = True),
        "before_findings": attr.label(allow_single_file = True, doc = "The base's findings, as shots_recheck makes them."),
        "before_report": attr.label_list(allow_files = True, doc = "The base's report, which holds its pictures."),
        "before_report_folder": attr.string(doc = "The base's report folder, in the repo of this target."),
        "boards": attr.label_list(providers = [_Drawings], doc = "The shots_draw targets of the prefix's scenes."),
        "commit": attr.string(mandatory = True, doc = "The commit the shots were taken of."),
        "inputs": attr.label_list(allow_files = True, doc = "The repo's design files, .shots and declared shots."),
        "prefix": attr.string(mandatory = True),
        "taken": attr.label_list(allow_files = True, doc = "The shots the app's shots test took."),
        "taken_folder": attr.string(mandatory = True, doc = "The folder of the taken shots, in the repo of this target."),
        "windows": attr.bool(doc = "The take took the shots that take the keyboard focus."),
        "_compare": _program("//shots:shots-compare", _COMPARING),
    },
    exec_groups = _COMPARING_EXEC_GROUPS,
)

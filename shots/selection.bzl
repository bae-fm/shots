"""The repository of the scenes that shots tests draw and compare.

`shots-test select` writes a selection (shots/src/selection.rs) into a file
that `--repo_env=SHOTS_SELECTION=<file>` names. This rule declares the drawings
of the boards of its screens (rules.bzl) and, for each platform, a filegroup
named after it: the drawings of the platform's app and `<platform>.json`, the
app's part of the selection. An app's test (shots_test.bzl) takes its own
platform's filegroup, so a change of one app's selection leaves another app's
test as it was. Without a selection, each part has no app.

An app repo declares it once in its MODULE.bazel:

    shots_selection = use_repo_rule("@shots//shots:selection.bzl", "shots_selection")
    shots_selection(name = "shots_selection")

and lets this repository's package see `//:shots_inputs`, the design files and
`.shots` that the drawings read.
"""

_PLATFORMS = ["mac", "ios", "android", "gpui"]

# The target of the app repo's main repository that gives the files the
# drawings read.
_INPUTS = "@@//:shots_inputs"

def _draw(platform, screen, names, scale, volume):
    return """
shots_draw(
    name = {name},
    platform = {platform},
    names = {names},
    prepared = ":prepare",
    scale = {scale},
    volume = {volume},
)
""".format(
        name = repr(screen),
        platform = repr(platform),
        names = repr(names),
        scale = repr(scale),
        volume = repr(volume),
    )

def _shots_selection_impl(rctx):
    selection = {"apps": {}, "volume": ""}
    path = rctx.getenv("SHOTS_SELECTION", "")
    if path:
        # A relative path would name a file of this repository, not the one
        # that `shots-test select --into` wrote in the app repo.
        if not path.startswith("/"):
            fail("SHOTS_SELECTION is %s, and has to be an absolute path" % path)
        file = rctx.path(path)
        rctx.watch(file)
        selection = json.decode(rctx.read(file))

    apps = selection["apps"]
    screens = {}
    for app in apps.values():
        screens.update(app["screens"])

    build = "# The drawings and parts of a shots selection (@shots//shots:selection.bzl).\n"
    if screens:
        build += """load("@shots//shots:rules.bzl", "shots_design_system", "shots_draw", "shots_prepare")

shots_design_system(
    name = "design_system",
    inputs = [{inputs}],
)

shots_prepare(
    name = "prepare",
    design_system = ":design_system",
    inputs = [{inputs}],
    groups = {groups},
)
""".format(inputs = repr(_INPUTS), groups = repr(screens))

    for platform in _PLATFORMS:
        part = {"apps": {}}
        drawings = []
        if platform in apps:
            app = apps[platform]
            part["apps"][platform] = app
            for screen, names in app["screens"].items():
                build += _draw(platform, screen, names, app["scale"], selection["volume"])
                drawings.append(":" + screen)
        rctx.file(platform + ".json", json.encode(part))
        build += """
filegroup(
    name = {name},
    srcs = {srcs},
    visibility = ["//visibility:public"],
)
""".format(name = repr(platform), srcs = repr([platform + ".json"] + drawings))

    rctx.file("BUILD.bazel", build)

shots_selection = repository_rule(
    implementation = _shots_selection_impl,
    doc = "The drawings and parts of the selection that SHOTS_SELECTION names.",
)

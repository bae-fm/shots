"""The repository of a shots take: the folder that
`--repo_env=BUILDS_SHOTS_TAKE=<folder>` names. The folder holds a BUILD file
that declares the take's drawing and comparing targets (rules.bzl), the shots
the app's tests took and the base's report. Bazel fetches the repository again
when the variable or anything in the folder changes.

An app repo declares it once in its MODULE.bazel:

    shots_take = use_repo_rule("@shots//shots:take.bzl", "shots_take")
    shots_take(name = "shots_take")

With no take, the repository declares no target.
"""

def _shots_take_impl(rctx):
    folder = rctx.getenv("BUILDS_SHOTS_TAKE", "")
    if not folder:
        rctx.file("BUILD.bazel", "# No shots take: BUILDS_SHOTS_TAKE names none.\n")
        return
    root = rctx.path(folder)
    rctx.watch_tree(root)
    for entry in root.readdir():
        rctx.symlink(entry, entry.basename)

shots_take = repository_rule(
    implementation = _shots_take_impl,
    doc = "The targets and files of the shots take that BUILDS_SHOTS_TAKE names.",
)

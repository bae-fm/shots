"""One configuration for the steps that no platform changes.

A step whose command and inputs are the same for each platform, such as one that
reads a crate's Cargo.toml, would run and be cached once for each platform that
a build reaches it from. A rule with this transition makes its steps in one
configuration, whichever platform the target that uses them builds for.
"""

# The boxes' platform. A compile names the paths of these steps' outputs, so the
# build tools that compile on a box keep the paths, and the cached results, that
# the other repos' builds of the same crates have.
_PLATFORMS = ["//bazel/platforms:linux_x86_64"]

def _platform_independent_impl(_settings, _attr):
    return {"//command_line_option:platforms": _PLATFORMS}

platform_independent = transition(
    implementation = _platform_independent_impl,
    inputs = [],
    outputs = ["//command_line_option:platforms"],
)

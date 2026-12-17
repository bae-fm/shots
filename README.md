# shots

shots checks an app's screenshots against the app's design boards. It contains:

- `shots/`, the Rust crate with the programs `shots-draw`, `shots-compare` and
  `shots-harness`, and the checker that `builds shots` runs.
- `boards/`, the Rust crate that reads a repo's design files from a folder or a
  commit.
- `shots/harness/`, the sources of the code that takes shots inside an app's own
  tests, one folder for each platform (mac, ios, android).
- `shots/rules.bzl` and `shots/take.bzl`, the Bazel rules that an app repo runs
  its shots through.

An app repo takes the Bazel module `shots` and names its targets as
`@shots//shots:...` and `@shots//boards:...`. The module registers no toolchain
for a root module: its toolchains and test-only dependencies are
`dev_dependency`, so the app repo registers its own.

`shots-harness <platform> --into <folder>` writes the harness sources of a
platform into a folder, which an app's tests compile.

## Develop

Format files with `bazel run //:format -- <file>...`, which also rewrites the
BUILD files from the Cargo manifests. Test a crate with `bazel test
//shots:unit_tests` or `//boards:unit_tests`. `bazel test --config=check` runs
the format and lint checks.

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

## Element lists

A shot's element list and a board's list the elements that a screen reader
reaches in the scene's frame, in the order it reads them:

- The comparison skips an element if its box has no area inside the picture.
  A list can retain a button with no size or text past the edge after a scroll.
- An element inside a scroll area counts as shown when at least half of its
  height shows inside the scroll area, and a text counts when any of its lines
  shows.
- A bar drawn over a scroll area, such as a mini player, hides no element under
  it: a screen reader still reaches the element. The board marks the element as
  covered, so the comparison does not take the pixels of its box as its own.
- When a modal view hides the screen from the element reader, the list
  contains the modal view's elements.
- On Android, the list gives a menu in a separate window before the screen's
  elements.
- On iOS, the links inside a text, which VoiceOver reaches through the text's
  Links rotor, follow the text in the list.
- On iOS, a container's elements come in the order that the container gives
  them, which is the order the app sets.
- On Android, a clickable notice lists its title at the title text's drawn
  bounds and lists its buttons at their own bounds.
- On a Mac, the harness draws a scene's window as the key window without
  making it key, and the field that takes the keys typed in that window counts
  as focused.

## Develop

Format files with `bazel run //:format -- <file>...`, which also rewrites the
BUILD files from the Cargo manifests. Test a crate with `bazel test
//shots:unit_tests` or `//boards:unit_tests`. `bazel test --config=check` runs
the format and lint checks.

To test changes to the Android harness in bae, temporarily replace the `shots`
Git override in bae's `MODULE.bazel` with a `local_path_override` whose `path`
names your shots checkout. From the bae checkout, run `builds shots take bae`
followed by a scene prefix that starts with `android.` and selects scenes that
exercise your change. The command compares the screenshots and element lists
with their boards.

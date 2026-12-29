# shots

shots checks an app's screenshots against the app's design boards. It contains:

- `drawing/`, the Rust crate that draws and reads boards, with the program
  `shots-draw`.
- `shots/`, the Rust crate with the programs `shots-test`, `shots-compare` and
  `shots-harness`, and the checker that `builds-next shots` runs.
- `boards/`, the Rust crate that reads a repo's design files from a folder or a
  commit.
- `shots/harness/`, the sources of the code that takes shots inside an app's own
  tests, one folder for each platform (mac, ios, android).
- `shots/rules.bzl` and `shots/take.bzl`, the Bazel rules that an app repo runs
  its shots through, and `shots/selection.bzl` and `shots/shots_test.bzl`, those
  of the test below.

An app repo takes the Bazel module `shots` and names its targets as
`@shots//shots:...` and `@shots//boards:...`. The module registers no toolchain
for a root module: its toolchains and test-only dependencies are
`dev_dependency`, so the app repo registers its own.

`shots-harness <platform> --into <folder>` writes the harness sources of a
platform into a folder, which an app's tests compile.

## The test that compares shots with boards

One test of each app draws the scenes that somebody names, compares each with
its board, and leaves a file that says which of them differ and how.

An app repo gives each app a test with `shots_test` (`shots/shots_test.bzl`),
around the test that takes the app's shots, names it in `.shots` with an
`app-shots <app> <test>` line, and declares `shots_selection`
(`shots/selection.bzl`) in its `MODULE.bazel`. A run is two commands:

    bazel run @shots//shots:shots-test -- select --into <file> --volume <volume> <prefix>...
    bazel test <test> --repo_env=SHOTS_SELECTION=<file>

`SHOTS_SELECTION` takes an absolute path.

A prefix selects the scenes whose names start with it, and `=<name>` one scene.
`--all` in place of the prefixes selects each scene of each app.

The test compares each shot with its board and passes when it compared each,
also when some differ. A scene that could not be drawn, or has no board, fails
it.

`bazel run @shots//shots:shots-test -- again <folder>` compares the pictures of
a folder of a test's outputs again with this checker, and prints the differences
that the folder's `shots.json` has and this checker does not find, and those
that are new.

### The selection

`select` writes it, and the repository rule `shots_selection` and the test read
it:

```json
{ "version": 1, "volume": "/Volumes/Builds",
  "apps": { "mac": { "test": "//app:compared_shots", "scale": "2",
                     "scenes": ["mac.welcome.join"], "without_board": [],
                     "screens": { "mac_welcome": ["mac.welcome.create", "mac.welcome.join"] } } } }
```

`scenes` are the ones to draw, in name order. `screens` are the drawings that
cover them, each with the scenes of its screen that have a board.
`without_board` are the selected scenes with no board.

### The result

The test writes `shots.json` into its undeclared outputs, one for each shard:

```json
{ "version": 1, "app": "mac",
  "scenes": [ { "name": "mac.welcome.join", "state": "differs",
                "differences": [ { "level": "warning", "kind": "region", "component": "MacField",
                                   "sentence": "The pictures differ in the area …" } ],
                "shot": "<sha256>-<size>", "board": "<sha256>-<size>",
                "shot_list": "<sha256>-<size>", "board_list": "<sha256>-<size>" } ] }
```

`state` is `alike`, `differs` or `failed`. A failed scene has `why` in place of
the differences and the digests. `component` is left out when no component
draws the element. `shot` and `board` name the two pictures in the store, and
`shot_list` and `board_list` name their element lists. Beside
`shots.json` are `<name>.shot.png` and `<name>.shot.json` for each scene that
the app drew, and `<name>.board.png` and `<name>.board.json` for each that
differs. A Mac picture is kept without its colour profile.

## Where boards are drawn

Bazel draws Mac and iPhone boards on a Mac, since they draw text in Apple's
fonts, and Android, GPUI and web boards on Linux on x86-64. It builds the
design system and compares the pictures on Linux for every platform. So an app
repo registers a Linux x86-64 execution platform, with a Rust and a Python
toolchain that run there.

On Linux a board draws with the fonts its page loads and no font of the
machine. The design system loads a face for every character that its boards
draw: a drawing fails, and names the text and the character, when none of the
page's fonts has one.

## GPUI scenes

A GPUI app supplies its own Rust harness. `shots-declared gpui` names the
source folder of each crate that declares shots, as in
`shots-declared gpui app/shots/src app/component-shots/src`. The checker reads
`shot` calls as screens and `component` calls as preview rows in each of those
folders, such as `shot("gpui.library.albums", ...)` for a screen and
`component("gpui.component.window.window", ...)` for a preview row. Use the
full component name in snake case for the module name. For example,
`GpuiWindow` uses `gpui_window.rs`. Keep the preview rows for one component
in one file. The checker searches the subfolders of each named folder and
reads literal scene names in calls, including calls in macro arguments. The
checker skips test functions and test modules.

The app selects the preview variant with `shots-body-class` and marks
window shapes, focus and text selections with `shots-window`, `shots-focus`
and `shots-selection`. The harness writes a PNG and JSON pair with the
`@gpui` suffix. Each image dimension in pixels equals the corresponding
dimension in points times the scale, rounded to the nearest pixel.

## Failed scenes

A harness attempts each scene that the run selects. When a scene fails, the
harness writes why into `<name>@<platform>.failed` beside the shots it took and
fails the test. The checker reports the text as the reason that the scene has
no shot, and compares the other scenes.

The Mac harness pictures a scene's window over a black backdrop and over a white
one, and refuses a scene whose window differs between the two away from its
rounded corners, even by one step of one colour. A picture counts as taken over
a backdrop when the picture itself shows that backdrop beside the window:
otherwise the harness takes it again at a later frame of the display, until the
scene's time runs out. When it refuses a scene, it
writes the pictures of each pair it compared beside the shots, as
`<name>@macos.refused-<pair>-over-black.png` and
`<name>@macos.refused-<pair>-over-white.png`, and names the files in the reason.

macOS draws some scenes as in use only while their window has the Mac's keyboard
focus, such as an alert with a default button in the accent color. The Mac
harness gives such a window the focus and takes the scene again when the window
lost the focus during the capture. A scene whose window does not get the focus
before its time runs out fails.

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
- On GPUI, the list gives the page first, followed by the menus and dialogs
  in paint order. Each overlay starts a tree with the native role `menu`,
  `dialog` or `alertdialog`. Caption buttons use the button role. Fields
  report focus and selected text. Secure fields use bullets. Sliders and
  progress bars report numeric values as strings.
- On Android, the list gives a menu in a separate window before the screen's
  elements.
- On Android, the harness reads the order from Compose, which lists no node in
  Robolectric's legacy graphics. A test that reads an order there fails, and the
  message names the annotation it needs,
  `@GraphicsMode(GraphicsMode.Mode.NATIVE)`.
- On iOS, the links inside a text, which VoiceOver reaches through the text's
  Links rotor, follow the text in the list.
- On iOS, a container's elements come in the order that the container gives
  them, which is the order the app sets.
- On Android, a clickable notice lists its title at the title text's drawn
  bounds and lists its buttons at their own bounds.
- On a Mac, the harness draws a scene's window as the key window without
  making it key, and the field that takes the keys typed in that window counts
  as focused.
- On a Mac, the list leaves out the text that Live Text reads in a picture, which
  VisionKit's overlay lists as a text area over the picture. A board draws the
  picture whole.
- A text's style gives the size, weight, family and sRGB colour of its words,
  each where the platform gives it. On a board the colour is one that Chrome
  computes as `rgb()`, `rgba()` or `color(srgb …)`: a text whose colour has
  another form keeps its size, weight and family.

## Pages of the designs

`builds-next shots designs` writes a repo's boards as pages that a browser
opens from a file or from a server of files. It starts no Chrome, and it replaces the folder
`--into` whole, so a reload finds the old pages or the new ones.

- `designs <prefix>... --into <folder>` writes the boards whose names start with
  a prefix, scratch boards included, under the pages of the canvas. A board that
  differs from `origin/main` (its file, a board that it mounts or the design
  system) stands beside origin/main's. `index.html#dark` shows the dark theme.
  A board's own page is `now/<board>.html`, which a picture of a web page can
  take.
- `designs --into <folder>` writes the page of all designs of `origin/main`: a
  tab per canvas page with its boards on a canvas, the design system and the
  scratch boards.
- `designs --scratch <board> --into <folder>` writes the view of one board of
  the checkout beside origin/main's.
- `designs --scratch-list` prints, as JSON, the scratch boards of each checkout
  that `git worktree list` names.

`designs` keeps a checkout's `bundle.css` and `bundle.js` in the checker's cache,
and builds them again only after a change to a file that the bundler reads. So a
view draws again in well under a second after a save of a board.

A server of these folders gives the page of all designs at `/designs/<project>`
and a view at `/design/<project>/scratch/<checkout>/<board>`, ignoring the query
of a file's address. For the view it also gives `drawing.json`, a SharedWorker
at `/design/<project>/scratch-hub.js` and the events at
`/design/<project>/scratch-events/<checkout>...`: the worker takes
`{join: <checkout>, events: <address>}` and `{leave: true}` from a view, and
sends it `{type: "changed"}` after the server drew the view again,
`{type: "refused", error}` or `{type: "lost", closed}`. The page of all designs
reads the scratch boards from `/design/<project>/scratch-list`, the output of
`--scratch-list`.

The view links to a board's own page, where the sandbox of the view's frame does
not apply. So that a board's scripts reach neither the server nor its other
pages, the server sends `Content-Security-Policy: sandbox allow-scripts` with
each HTML file of a view's `now/` and `main/`. It sends none with the view's own
page, which reads `drawing.json` and starts the SharedWorker.

## Develop

Format files with `bazel run //:format -- <file>...`, which also rewrites the
BUILD files from the Cargo manifests. Test a crate with `bazel test
//boards:unit_tests`. `bazel test --config=check` runs the format and lint
checks.

`bazel test --config=box //drawing:unit_tests //shots:unit_tests` runs the tests
of the drawing code and of the checker on a Linux x86-64 worker, with the pinned
Chrome, its libraries and the Last Resort font, and no font of the machine, so a
test's page loads the fonts it draws with. `bazel test //drawing:unit_tests_mac
//shots:unit_tests_mac` runs on a Mac the tests in the `needs_mac` modules:
those of what only a drawing of Mac and iPhone boards does, such as loading
Terminal's fonts.

To test changes to the Android harness in bae, temporarily replace the `shots`
Git override in bae's `MODULE.bazel` with a `local_path_override` whose `path`
names your shots checkout. From the bae checkout, run `builds-next shots`
followed by a scene prefix that starts with `android.` and selects scenes that
exercise your change. The command compares the screenshots and element lists
with their boards.

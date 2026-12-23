use super::*;
use crate::design::tests::{system, write};

/// A design tree with a board that mounts a part, which mounts another, and
/// a board and a part of another group.
fn repo() -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    let r = root.path();
    write(
        r,
        "design/mocks/mac.a.b.dc.html",
        r#"<x-dc><dc-import name="mac.parts.one"></dc-import></x-dc>"#,
    );
    write(
        r,
        "design/mocks/mac.parts.one.dc.html",
        r#"<x-dc><dc-import name="mac.parts.two"></dc-import></x-dc>"#,
    );
    write(r, "design/mocks/mac.parts.two.dc.html", "<x-dc>two</x-dc>");
    write(
        r,
        "design/mocks/mac.c.d.dc.html",
        r#"<x-dc><dc-import name="mac.parts.other"></dc-import></x-dc>"#,
    );
    write(
        r,
        "design/mocks/mac.parts.other.dc.html",
        "<x-dc>other</x-dc>",
    );
    write(
        r,
        "design/mocks/canvas.json",
        r#"{"designSystems":[{"namespace":"demo"}],"boards":{"mac.a.b.dc.html":{"w":690,"h":600},"mac.c.d.dc.html":{"w":10,"h":20}}}"#,
    );
    root
}

fn prepared(root: &Path, names: &[&str]) -> tempfile::TempDir {
    prepared_from(root, names, &system("tokens", "css", "js"))
}

/// The folder of the group of <names> of the repo at <root>, which draws with
/// <design>.
fn prepared_from(root: &Path, names: &[&str], design: &DesignSystem) -> tempfile::TempDir {
    let design_system = root.join("built");
    design.write(&design_system).unwrap();
    let into = tempfile::tempdir().unwrap();
    let names: Vec<String> = names.iter().map(|name| name.to_string()).collect();
    prepare(root, &design_system, &names, into.path()).unwrap();
    into
}

#[test]
fn a_prepared_folder_holds_the_group_s_boards_and_parts_and_no_other_board() {
    let root = repo();
    let into = prepared(root.path(), &["mac.a.b"]);
    let mocks = into.path().join(boards::MOCKS);
    for board in ["mac.a.b", "mac.parts.one", "mac.parts.two"] {
        assert!(mocks.join(format!("{board}.dc.html")).is_file(), "{board}");
    }
    for board in ["mac.c.d", "mac.parts.other"] {
        assert!(!mocks.join(format!("{board}.dc.html")).exists(), "{board}");
    }
    let canvas: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(mocks.join("canvas.json")).unwrap()).unwrap();
    assert_eq!(
        canvas,
        serde_json::json!({
            "boards": {"mac.a.b.dc.html": {"w": 690, "h": 600}},
        })
    );
    assert_eq!(
        DesignSystem::read(&into.path().join(DESIGN_SYSTEM)).unwrap(),
        system("tokens", "css", "js")
    );
}

/// The hash of the board `mac.a.b` of the repo at <root>, which draws with
/// <design>.
fn hash_of(root: &Path, design: &DesignSystem) -> String {
    let settings = Settings::load(root).unwrap();
    let name = Name::parse("mac.a.b", &settings.apps).unwrap();
    let previews = Previews::of(root).unwrap();
    let scales = Scales::from([(name.clone(), 2.0)]);
    let hashes = render::hashes(
        root, &scales, &previews, design, "runtime", "program", &settings,
    )
    .unwrap();
    hashes[&name].clone()
}

/// The draw hashes a board from the prepared folder alone, so the folder
/// must give it what the repo gives it: an edit to another group's board
/// leaves both the folder and the hash as they are.
#[test]
fn a_board_hashes_alike_in_its_prepared_folder_and_in_the_repo() {
    let root = marked_repo("shots-picture .art .card\nshots-slot .slot\nshots-glyph svg.art\n");
    let design = system("", ".art { top: 0 }\n.card { top: 1px }\n", SCRIPT);
    let into = prepared_from(root.path(), &["mac.a.b"], &design);
    let folder_design = DesignSystem::read(&into.path().join(DESIGN_SYSTEM)).unwrap();
    assert_ne!(folder_design, design);
    let in_folder = hash_of(into.path(), &folder_design);
    assert_eq!(hash_of(root.path(), &design), in_folder);
    write(
        root.path(),
        "design/mocks/mac.parts.other.dc.html",
        "<x-dc>edited</x-dc>",
    );
    let again = prepared_from(root.path(), &["mac.a.b"], &design);
    assert_eq!(hash_of(again.path(), &folder_design), in_folder);
}

/// The repo of `repo`, with the settings <settings>, in which a part of
/// `mac.a.b` draws an element of the class `art`.
fn marked_repo(settings: &str) -> tempfile::TempDir {
    let root = repo();
    write(
        root.path(),
        "design/mocks/mac.parts.two.dc.html",
        r#"<x-dc><div class="art">two</div></x-dc>"#,
    );
    write(root.path(), ".shots", settings);
    root
}

/// The folder of the group of `mac.a.b` in `marked_repo`.
fn prepared_marked(settings: &str) -> std::collections::BTreeMap<PathBuf, Vec<u8>> {
    let root = marked_repo(settings);
    let design = system("", "", SCRIPT);
    files(prepared_from(root.path(), &["mac.a.b"], &design).path())
}

#[test]
fn an_edit_of_a_marker_that_no_page_of_a_group_can_match_leaves_its_folder() {
    let before = prepared_marked("shots-picture .art .fill\nshots-slot .slot\n");
    let after = prepared_marked("shots-picture .art .fill .new>img\nshots-slot .other\n");
    assert_eq!(after, before);
}

#[test]
fn an_edit_of_a_marker_that_a_page_of_a_group_can_match_changes_its_folder() {
    let before = prepared_marked("shots-picture .art\n");
    let after = prepared_marked("shots-picture .art .art>img\n");
    assert_ne!(after, before);
}

/// Bazel gives the step read-only inputs, and a copy keeps their mode, so a
/// file that two scenes of the group share is copied once.
#[test]
fn a_part_two_screens_of_the_group_mount_is_prepared_from_read_only_files() {
    use std::os::unix::fs::PermissionsExt;

    let root = repo();
    write(
        root.path(),
        "design/mocks/mac.a.e.dc.html",
        r#"<x-dc><dc-import name="mac.parts.two"></dc-import></x-dc>"#,
    );
    let mocks = root.path().join(boards::MOCKS);
    for entry in std::fs::read_dir(&mocks).unwrap() {
        let path = entry.unwrap().path();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o444)).unwrap();
    }
    let into = prepared(root.path(), &["mac.a.b", "mac.a.e"]);
    let prepared_mocks = into.path().join(boards::MOCKS);
    for board in ["mac.a.b", "mac.a.e", "mac.parts.one", "mac.parts.two"] {
        assert!(
            prepared_mocks.join(format!("{board}.dc.html")).is_file(),
            "{board}"
        );
    }
}

/// Every file under <folder>, by its path in the folder, with its contents.
fn files(folder: &Path) -> std::collections::BTreeMap<PathBuf, Vec<u8>> {
    fn walk(root: &Path, folder: &Path, found: &mut std::collections::BTreeMap<PathBuf, Vec<u8>>) {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(root, &path, found);
            } else {
                let relative = path.strip_prefix(root).unwrap().to_path_buf();
                found.insert(relative, std::fs::read(&path).unwrap());
            }
        }
    }
    let mut found = std::collections::BTreeMap::new();
    walk(folder, folder, &mut found);
    found
}

#[test]
fn two_groups_prepared_by_one_run_have_the_files_that_two_runs_give() {
    let root = repo();
    let design_system = root.path().join("built");
    system("tokens", "css", "js").write(&design_system).unwrap();
    let alone = [
        prepared(root.path(), &["mac.a.b"]),
        prepared(root.path(), &["mac.c.d"]),
    ];
    let together = tempfile::tempdir().unwrap();
    let groups = [
        Group {
            names: vec!["mac.a.b".to_string()],
            into: together.path().join("first"),
        },
        Group {
            names: vec!["mac.c.d".to_string()],
            into: together.path().join("second"),
        },
    ];
    prepare_groups(root.path(), &design_system, &groups).unwrap();
    assert_eq!(files(&groups[0].into), files(alone[0].path()));
    assert_eq!(files(&groups[1].into), files(alone[1].path()));
}

/// The folder of the group of `mac.a.b`, whose board mounts `Demo.Row`,
/// prepared with a design system whose script is <script>.
fn prepared_with(script: &str) -> std::collections::BTreeMap<PathBuf, Vec<u8>> {
    let root = repo();
    write(
        root.path(),
        "design/mocks/mac.parts.two.dc.html",
        r#"<x-dc><x-import component="Demo.Row"></x-import></x-dc>"#,
    );
    let design_system = root.path().join("built");
    system(
        ":root { --gap: 1px }",
        ".row { top: 0 }\n.card { top: 1px }\n",
        script,
    )
    .write(&design_system)
    .unwrap();
    let into = tempfile::tempdir().unwrap();
    prepare(
        root.path(),
        &design_system,
        &["mac.a.b".to_string()],
        into.path(),
    )
    .unwrap();
    files(into.path())
}

/// A row, which draws a text, and a card.
const SCRIPT: &str = r#"/* @ds-bundle: {"namespace":"Demo"} */
(function () {
  function Text(props) { return React.createElement('b', null, props.value); }
  function Row(props) { return React.createElement(Text, props); }
  function Card() { return React.createElement('div', { className: 'card' }); }
  window.Demo = Object.assign({}, { Row: Row, Card: Card });
})();"#;

#[test]
fn an_edit_of_a_component_changes_the_folders_of_the_groups_that_draw_it() {
    let before = prepared_with(SCRIPT);
    let edited = |from: &str, to: &str| {
        let script = SCRIPT.replace(from, to);
        assert_ne!(script, SCRIPT, "{from}");
        prepared_with(&script)
    };
    assert_eq!(edited("'div'", "'p'"), before);
    assert_ne!(edited("(Text, props)", "(Text, null)"), before);
    assert_ne!(edited("'b'", "'i'"), before);
}

#[test]
fn a_group_that_draws_with_code_that_lists_names_has_the_whole_design_system() {
    let listing = SCRIPT.replace("null, props.value", "null, Object.keys(props)");
    let whole = String::from_utf8(prepared_with(&listing).into_values().flatten().collect());
    assert!(whole.unwrap().contains("Card"));
}

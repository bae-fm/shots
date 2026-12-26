use super::*;

const SHOTS: &str = "\
shots-declared mac mac/Shots
shots-declared ios ios/Shots
shots-preview .row .row-name .row-cell
shots-preview-calls N
app-shots mac //mac:compared_shots
app-shots ios //ios:compared_shots
";

fn write_file(root: &Path, path: &str, text: &str) {
    let file = root.join(path);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, text).unwrap();
}

fn scene(id: &str) -> String {
    format!("ShotScene(id: \"{id}\", frame: .sheet) {{ }}\n")
}

/// A repo with a Mac and an iPhone app. `mac.welcome.missing` has no board.
fn repo() -> tempfile::TempDir {
    let repo = tempfile::tempdir().unwrap();
    let root = repo.path();
    write_file(root, ".shots", SHOTS);
    let welcome = [
        "mac.welcome.create",
        "mac.welcome.join",
        "mac.welcome.join-done",
        "mac.album.credits",
    ];
    let mac: String = welcome
        .into_iter()
        .chain(["mac.welcome.missing"])
        .map(scene)
        .collect();
    write_file(root, "mac/Shots/Scenes.swift", &mac);
    write_file(
        root,
        "mac/Shots/Components/Checkbox.swift",
        &["mac.component.checkbox.off", "mac.component.checkbox.on"]
            .map(scene)
            .concat(),
    );
    write_file(root, "ios/Shots/Scenes.swift", &scene("ios.welcome.join"));
    for board in welcome.into_iter().chain(["ios.welcome.join"]) {
        write_file(
            root,
            &format!("design/mocks/{board}.dc.html"),
            "<x-dc></x-dc>",
        );
    }
    write_file(
        root,
        "design/system/components/MacCheckbox/preview.html",
        "N('Off'); N('On');",
    );
    repo
}

fn selected(root: &Path, all: bool, prefixes: &[&str]) -> Result<Selected, String> {
    let prefixes: Vec<Prefix> = prefixes
        .iter()
        .map(|text| Prefix::parse(text).unwrap())
        .collect();
    select(root, Path::new("/volume"), all, &prefixes)
}

fn strings(words: &[&str]) -> Vec<String> {
    words.iter().map(|word| word.to_string()).collect()
}

fn screens(screens: &[(&str, &[&str])]) -> BTreeMap<String, Vec<String>> {
    screens
        .iter()
        .map(|(screen, scenes)| (screen.to_string(), strings(scenes)))
        .collect()
}

const WELCOME: [&str; 3] = [
    "mac.welcome.create",
    "mac.welcome.join",
    "mac.welcome.join-done",
];

#[test]
fn a_prefix_selects_the_scenes_it_starts() {
    let repo = repo();
    let selected = selected(repo.path(), false, &["mac.welcome.join"]).unwrap();
    assert_eq!(
        selected.apps["mac"],
        AppSelection {
            test: "//mac:compared_shots".to_string(),
            scale: "2".to_string(),
            scenes: strings(&["mac.welcome.join", "mac.welcome.join-done"]),
            without_board: Vec::new(),
            screens: screens(&[("mac_welcome", &WELCOME)]),
        }
    );
    assert_eq!(selected.apps.len(), 1);
}

#[test]
fn a_scene_with_no_board_is_selected_and_no_drawing_covers_it() {
    let repo = repo();
    let selected = selected(repo.path(), false, &["mac.welcome."]).unwrap();
    let mac = &selected.apps["mac"];
    assert_eq!(mac.scenes.len(), 4);
    assert_eq!(mac.without_board, ["mac.welcome.missing"]);
    assert_eq!(mac.screens, screens(&[("mac_welcome", &WELCOME)]));
}

#[test]
fn a_board_file_that_cannot_be_read_fails_the_selection() {
    let repo = repo();
    let preview = repo
        .path()
        .join("design/system/components/MacCheckbox/preview.html");
    std::fs::remove_file(&preview).unwrap();
    std::fs::create_dir(&preview).unwrap();
    let error = selected(repo.path(), false, &["=mac.component.checkbox.on"]).unwrap_err();
    assert!(
        error.starts_with("cannot read design/system/components/MacCheckbox/preview.html: "),
        "{error}"
    );
}

#[test]
fn one_scene_brings_the_boards_of_its_screen() {
    let repo = repo();
    let selected = selected(repo.path(), false, &["=mac.component.checkbox.on"]).unwrap();
    let mac = &selected.apps["mac"];
    assert_eq!(mac.scenes, ["mac.component.checkbox.on"]);
    assert_eq!(
        mac.screens,
        screens(&[(
            "mac_component_checkbox",
            &["mac.component.checkbox.off", "mac.component.checkbox.on"]
        )])
    );
}

#[test]
fn prefixes_of_two_apps_select_both_at_their_own_scales() {
    let repo = repo();
    let selected = selected(repo.path(), false, &["=mac.welcome.join", "ios.welcome."]).unwrap();
    assert_eq!(selected.apps["mac"].scale, "2");
    assert_eq!(selected.apps["ios"].scale, "3");
    assert_eq!(selected.apps["ios"].scenes, ["ios.welcome.join"]);
}

#[test]
fn all_selects_each_scene_of_each_app_with_a_test() {
    let repo = repo();
    let selected = selected(repo.path(), true, &[]).unwrap();
    assert_eq!(selected.apps["mac"].scenes.len(), 7);
    assert_eq!(selected.apps["ios"].scenes, ["ios.welcome.join"]);
}

#[test]
fn a_prefix_that_selects_nothing_names_the_scenes_that_start_most_like_it() {
    let repo = repo();
    let error = selected(repo.path(), false, &["=mac.welcome.joint"]).unwrap_err();
    assert_eq!(
        error,
        "'=mac.welcome.joint' selects no declared shot. The names that start most like it: \
         mac.welcome.join, mac.welcome.join-done."
    );
}

#[test]
fn an_app_with_no_app_shots_line_is_refused() {
    let repo = repo();
    write_file(
        repo.path(),
        ".shots",
        &SHOTS.replace("app-shots ios //ios:compared_shots\n", ""),
    );
    let error = selected(repo.path(), false, &["ios.welcome."]).unwrap_err();
    assert!(
        error.contains("no app-shots line for the app ios"),
        "{error}"
    );
}

#[test]
fn the_same_selection_is_written_as_the_same_bytes() {
    let repo = repo();
    let written = |file: &str| {
        let into = repo.path().join(file);
        write(&selected(repo.path(), true, &[]).unwrap(), &into).unwrap();
        std::fs::read_to_string(into).unwrap()
    };
    let first = written("out/first.json");
    assert_eq!(first, written("out/second.json"));
    let value: serde_json::Value = serde_json::from_str(&first).unwrap();
    assert_eq!(value["version"], 1);
    assert_eq!(value["volume"], "/volume");
}

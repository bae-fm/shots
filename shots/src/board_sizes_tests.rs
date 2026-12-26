use super::*;
use crate::CheckerVersions;
use drawing::element_list::{Bounds, ElementList};
use drawing::render::fixture::{copy_tree, folders};

/// The one state of a preview with no named rows.
const SCENE: &str = "mac.component.row.default";
const PAGE: &str = "<html><head></head><body><p>a row</p></body></html>";
/// A preview whose cell is 20.5 points high on a display of 2 pixels per
/// point. A drawing at 1 pixel per point widens the half-point border to a
/// whole point.
const HAIRLINE_PAGE: &str = "<html><head></head><body><div id=\"root\"><div class=\"row\">\
<span class=\"name\">default</span><div class=\"cell\">\
<div style=\"height:20px\"></div><div style=\"border-top:0.5px solid white\"></div></div></div></div></body></html>";

/// A copy of the repo's own design files, with a one-row preview of `MacRow`.
fn repo() -> tempfile::TempDir {
    let here = Path::new(&std::env::var("CARGO_MANIFEST_DIR").expect("the test run sets it"))
        .join("tests/design");
    let repo = tempfile::tempdir().unwrap();
    copy_tree(&here, &repo.path().join("design"));
    let canvas = repo.path().join("design/mocks/canvas.json");
    let text = std::fs::read_to_string(&canvas).unwrap();
    let text = text.replacen(
        "\"attachments\": {},",
        "\"attachments\": {}, \"designSystems\": [{\"namespace\": \"demo\"}],",
        1,
    );
    std::fs::write(&canvas, text).unwrap();
    write_preview(repo.path(), PAGE);
    repo
}

fn write_preview(repo: &Path, page: &str) {
    let preview = repo
        .join(boards::preview::COMPONENTS)
        .join("MacRow")
        .join("preview.html");
    std::fs::create_dir_all(preview.parent().unwrap()).unwrap();
    std::fs::write(preview, page).unwrap();
}

fn versions(boards: &str) -> CheckerVersions {
    CheckerVersions {
        boards: boards.to_string(),
        mac: String::new(),
        ios: String::new(),
        android: String::new(),
        gpui: String::new(),
        web: String::new(),
        comparison: String::new(),
    }
}

/// What `measure` keeps a drawing of the scene under, as the comparison keys
/// the drawing of a board.
fn hash_of(root: &Path, folders: &boards::Folders, version: &str, settings: &Settings) -> String {
    let name = Name::parse(SCENE, &settings.apps).unwrap();
    let scales: Scales = [(name.clone(), crate::shot_scale(name.platform()))].into();
    let runtime = runtime::check(root).unwrap();
    let design = DesignSystem::of(root, folders).unwrap();
    let previews = Previews::of(root).unwrap();
    render::hashes(
        root,
        &scales,
        &previews,
        &design,
        runtime.copy.sha256,
        version,
        settings,
    )
    .unwrap()[&name]
        .clone()
}

/// Writes into <out> a drawing of the scene whose size is 7 by 9, as the
/// drawing program writes it.
fn write_drawing(out: &Path, settings: &Settings) {
    let name = Name::parse(SCENE, &settings.apps).unwrap();
    let list = ElementList {
        board: SCENE.to_string(),
        platform: name.platform(),
        size: Size {
            width: 7.0,
            height: 9.0,
        },
        scale: 1.0,
        elements: Vec::new(),
        unshot: Vec::<Bounds>::new(),
        animated: Vec::new(),
        pictures: Vec::new(),
        slots: Vec::new(),
        window: None,
        states_selection: false,
        clips: Vec::new(),
        materials: Vec::new(),
    };
    std::fs::write(out.join(format!("{SCENE}.png")), "png").unwrap();
    std::fs::write(
        out.join(format!("{SCENE}.json")),
        serde_json::to_vec(&list).unwrap(),
    )
    .unwrap();
}

fn measured(
    root: &Path,
    scene: &str,
    boards: Boards,
    settings: &Settings,
) -> Result<BTreeMap<Name, Size>, String> {
    let folders = folders();
    let versions = versions("v1");
    let checker = Checker {
        versions: &versions,
        folders: &folders,
    };
    let name = Name::parse(scene, &settings.apps).unwrap();
    measure(root, &checker, settings, &[name], boards)
}

#[test]
fn a_component_scene_the_drawing_program_drew_is_measured_without_drawing() {
    let repo = repo();
    let settings = Settings::default();
    let empty = tempfile::tempdir().unwrap();
    let drawn = tempfile::tempdir().unwrap();
    write_drawing(drawn.path(), &settings);
    // The size is the drawn one, from the folder that holds it.
    let folders = [empty.path().to_path_buf(), drawn.path().to_path_buf()];
    let sizes = measured(repo.path(), SCENE, Boards::Drawn(&folders), &settings).unwrap();
    let entries = entries(&sizes);
    assert_eq!(entries, format!("{SCENE}@7x9"));
}

/// A component scene whose preview has no row of its state has no board, so
/// it has no size and needs no drawing.
#[test]
fn a_component_scene_with_no_board_has_no_size() {
    let repo = repo();
    let settings = Settings::default();
    let empty = tempfile::tempdir().unwrap();
    let folders = [empty.path().to_path_buf()];
    let gone = "mac.component.row.gone";
    let sizes = measured(repo.path(), gone, Boards::Drawn(&folders), &settings).unwrap();
    assert!(sizes.is_empty(), "{sizes:?}");
}

#[test]
fn a_preview_that_cannot_be_read_fails_the_sizes() {
    let repo = repo();
    let preview = repo
        .path()
        .join(boards::preview::COMPONENTS)
        .join("MacRow/preview.html");
    // Bytes that are no UTF-8, which no user can read as text.
    std::fs::write(preview, [0xff, 0xfe]).unwrap();
    let settings = Settings::default();
    let error = measured(repo.path(), SCENE, Boards::Drawn(&[]), &settings).unwrap_err();
    assert!(
        error.contains("cannot read design/system/components/MacRow/preview.html"),
        "{error}"
    );
}

#[test]
fn a_component_scene_is_measured_at_the_scale_of_its_platforms_shots() {
    let repo = repo();
    write_preview(repo.path(), HAIRLINE_PAGE);
    // Drawing a component needs the classes that mark its preview's rows.
    let settings = Settings::parse("shots-preview .row .name .cell").unwrap();
    let sizes = measured(repo.path(), SCENE, Boards::Draw, &settings).unwrap();
    let name = Name::parse(SCENE, &settings.apps).unwrap();
    assert_eq!(sizes[&name].height, 20.5);
}

#[test]
fn a_new_checker_version_keys_the_scene_differently() {
    let repo = repo();
    let settings = Settings::default();
    assert_ne!(
        hash_of(repo.path(), &folders(), "v1", &settings),
        hash_of(repo.path(), &folders(), "v2", &settings),
    );
}

#[test]
fn a_changed_preview_keys_the_scene_differently() {
    let repo = repo();
    let settings = Settings::default();
    let before = hash_of(repo.path(), &folders(), "v1", &settings);
    write_preview(repo.path(), &format!("{PAGE}<!-- changed -->"));
    assert_ne!(before, hash_of(repo.path(), &folders(), "v1", &settings));
}

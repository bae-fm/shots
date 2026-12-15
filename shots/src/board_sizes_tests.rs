use super::*;
use crate::CheckerVersions;
use crate::pictures::Pictures;
use crate::shots::{Bounds, ElementList};

const SCENE: &str = "mac.component.row.rest";
const PAGE: &str = "<html><head></head><body><p>a row</p></body></html>";

fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            // Not `fs::copy`, which keeps the source's permissions: Bazel's
            // files are read-only.
            std::fs::write(target, std::fs::read(entry.path()).unwrap()).unwrap();
        }
    }
}

/// A copy of the repo's own design files, with a one-row preview of `MacRow`.
fn repo() -> tempfile::TempDir {
    let here = Path::new(&std::env::var("CARGO_MANIFEST_DIR").expect("the test run sets it"))
        .join("../../design");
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

fn folders() -> boards::Folders {
    boards::Folders {
        cache: crate::render::fixture::cache(),
        fonts: None,
        volume: crate::render::fixture::volume(),
    }
}

fn versions(boards: &str) -> CheckerVersions {
    CheckerVersions {
        boards: boards.to_string(),
        mac: String::new(),
        ios: String::new(),
        android: String::new(),
        web: String::new(),
        comparison: String::new(),
    }
}

/// What `measure` keeps a drawing of the scene under, as the comparison keys
/// the drawing of a board.
fn hash_of(root: &Path, folders: &boards::Folders, version: &str, settings: &Settings) -> String {
    let name = Name::parse(SCENE, &settings.apps).unwrap();
    let scales: Scales = [(name.clone(), 1.0)].into();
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

/// Keeps a drawing of the scene whose size is 7 by 9 under <hash>.
fn keep_drawing(pictures: &Pictures, hash: &str, settings: &Settings) {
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
        slots: Vec::new(),
        window: None,
        clips: Vec::new(),
        materials: Vec::new(),
    };
    let out = tempfile::tempdir().unwrap();
    std::fs::write(out.path().join(format!("{SCENE}.png")), "png").unwrap();
    std::fs::write(
        out.path().join(format!("{SCENE}.json")),
        serde_json::to_vec(&list).unwrap(),
    )
    .unwrap();
    pictures.keep_board(hash, SCENE, out.path()).unwrap();
}

fn measured(
    root: &Path,
    version: &str,
    pictures: &Pictures,
    settings: &Settings,
) -> Result<BTreeMap<Name, Size>, String> {
    let folders = folders();
    let versions = versions(version);
    let checker = Checker {
        versions: &versions,
        folders: &folders,
    };
    let name = Name::parse(SCENE, &settings.apps).unwrap();
    measure(root, &checker, settings, &[name], Some(pictures))
}

#[test]
fn a_component_scene_whose_drawing_is_kept_is_measured_without_drawing() {
    let repo = repo();
    let settings = Settings::default();
    let folder = tempfile::tempdir().unwrap();
    let pictures = Pictures::new(folder.path().to_path_buf(), std::time::SystemTime::now());
    keep_drawing(
        &pictures,
        &hash_of(repo.path(), &folders(), "v1", &settings),
        &settings,
    );
    // The page has no row, so a drawing of it would fail: the size is the
    // kept one.
    let sizes = measured(repo.path(), "v1", &pictures, &settings).unwrap();
    let entries = entries(&sizes);
    assert_eq!(entries, format!("{SCENE}@7x9"));
}

#[test]
fn a_changed_preview_or_checker_version_draws_the_scene_again() {
    let repo = repo();
    let settings = Settings::default();
    let folder = tempfile::tempdir().unwrap();
    let pictures = Pictures::new(folder.path().to_path_buf(), std::time::SystemTime::now());
    keep_drawing(
        &pictures,
        &hash_of(repo.path(), &folders(), "v1", &settings),
        &settings,
    );
    let other_version = measured(repo.path(), "v2", &pictures, &settings);
    assert!(other_version.is_err(), "a new checker version draws again");
    write_preview(repo.path(), &format!("{PAGE}<!-- changed -->"));
    let changed = measured(repo.path(), "v1", &pictures, &settings);
    assert!(changed.is_err(), "a changed preview draws again");
}

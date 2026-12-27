use super::*;
use crate::shots::tests::png_of;
use drawing::render::fixture::copy_tree;
use std::process::Command;

fn git(dir: &Path, args: &[&str]) {
    let ran = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.name=t", "-c", "user.email=t@t"])
        .args(args)
        .output()
        .unwrap();
    assert!(ran.status.success(), "git {args:?}: {ran:?}");
}

/// The git the tests start, found once.
fn test_git() -> boards::Git {
    static GIT: std::sync::OnceLock<boards::Git> = std::sync::OnceLock::new();
    GIT.get_or_init(|| boards::Git::find().unwrap()).clone()
}

/// The checker's cache folder, and no fonts folder, as on a host that is not
/// a Mac.
fn folders() -> boards::Folders {
    boards::Folders {
        cache: drawing::render::fixture::cache(),
        fonts: None,
        volume: drawing::render::fixture::volume(),
    }
}

/// The request of `builds-next shots draws` for the drawings named in <boards>
/// and <components> at <at> and <against>.
fn args(at: &str, against: &str, boards: &[String], components: &[String]) -> DrawsArgs {
    DrawsArgs {
        at: at.to_string(),
        against: against.to_string(),
        boards: boards.to_vec(),
        components: components.to_vec(),
    }
}

const BOARD: &str = "web.dashboard.designs-publish";

/// A board that no commit of a history changes.
const UNCHANGED_BOARD: &str = "web.dashboard.designs-publish-waiting";

/// A shared board's name, which starts with no platform.
const SHARED_BOARD: &str = "dashboard.publish-dialog";

/// The repo's own design system with `BOARD` and `UNCHANGED_BOARD` as commit
/// `a`, then `b`, which changes bytes only (a board position in canvas.json
/// and a comment in a board's file), and `c`, which changes the board's
/// padding.
fn history() -> tempfile::TempDir {
    history_of(BOARD)
}

/// `history()` with its changes made to the board <name>, a copy of `BOARD`
/// under that name in each commit when it is another name.
fn history_of(name: &str) -> tempfile::TempDir {
    let here = Path::new(&std::env::var("CARGO_MANIFEST_DIR").expect("the test run sets it"))
        .join("tests/design");
    let repo = tempfile::tempdir().unwrap();
    copy_tree(&here, &repo.path().join("design"));
    // The design system the boards load, which the repo's own canvas.json
    // does not name.
    let canvas = repo.path().join("design/mocks/canvas.json");
    let text = std::fs::read_to_string(&canvas).unwrap();
    let text = text.replacen(
        "\"attachments\": {},",
        "\"attachments\": {}, \"designSystems\": [{\"namespace\": \"demo\"}],",
        1,
    );
    std::fs::write(&canvas, text).unwrap();
    // A comparison with no selectors draws each board of the repo at both
    // revisions.
    for other in design::frames(repo.path()).unwrap().keys() {
        if other != BOARD && other != UNCHANGED_BOARD {
            delete_board(repo.path(), other);
        }
    }
    if name != BOARD {
        copy_board(repo.path(), name);
    }
    git(repo.path(), &["init", "-q", "-b", "main"]);
    git(repo.path(), &["add", "-A"]);
    git(repo.path(), &["commit", "-q", "-m", "a"]);
    git(repo.path(), &["tag", "a"]);
    let mut index: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&canvas).unwrap()).unwrap();
    index["boards"][format!("{name}{}", boards::BOARD_SUFFIX)]["x"] = 9000.into();
    std::fs::write(&canvas, serde_json::to_vec(&index).unwrap()).unwrap();
    let board = repo.path().join(boards::board_path(name));
    let html = std::fs::read_to_string(&board).unwrap();
    std::fs::write(&board, format!("{html}\n<!-- merged from main -->\n")).unwrap();
    git(repo.path(), &["commit", "-q", "-am", "b"]);
    git(repo.path(), &["tag", "b"]);
    let html = std::fs::read_to_string(&board).unwrap();
    assert!(html.contains("padding:24px"));
    std::fs::write(&board, html.replacen("padding:24px", "padding:40px", 1)).unwrap();
    git(repo.path(), &["commit", "-q", "-am", "c"]);
    git(repo.path(), &["tag", "c"]);
    repo
}

/// Copies `BOARD`'s file and canvas.json entry in <repo> under <name>.
fn copy_board(repo: &Path, name: &str) {
    let entry = |board: &str| format!("{board}{}", boards::BOARD_SUFFIX);
    let canvas = repo.join("design/mocks/canvas.json");
    let mut index: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&canvas).unwrap()).unwrap();
    index["boards"][entry(name)] = index["boards"][entry(BOARD)].clone();
    std::fs::write(&canvas, serde_json::to_vec(&index).unwrap()).unwrap();
    std::fs::copy(
        repo.join(boards::board_path(BOARD)),
        repo.join(boards::board_path(name)),
    )
    .unwrap();
}

#[test]
fn a_board_whose_bytes_change_and_drawing_does_not_draws_alike_and_a_redrawn_one_differs() {
    let repo = history();
    let boards = vec![BOARD.to_string()];
    let same = lines(
        &test_git(),
        repo.path(),
        &args("a", "b", &boards, &[]),
        &folders(),
        VERSION,
    )
    .unwrap();
    assert_eq!(same, vec![format!("alike board {BOARD}")]);
    let moved = lines(
        &test_git(),
        repo.path(),
        &args("b", "c", &boards, &[]),
        &folders(),
        VERSION,
    )
    .unwrap();
    assert_eq!(moved, vec![format!("differs board {BOARD}")]);
}

#[test]
fn a_board_draws_at_the_device_scale_of_a_shot() {
    let repo = history();
    let drawn = read(
        &test_git(),
        repo.path(),
        "a",
        &folders(),
        Selection::Named {
            boards: &[BOARD.to_string()],
            components: &[],
        },
        VERSION,
    )
    .unwrap();
    let picture = decode(&drawn[&format!("board {BOARD}")].as_ref().unwrap().png).unwrap();
    let frame = design::frames(repo.path()).unwrap()[BOARD];
    assert_eq!(
        (picture.width, picture.height),
        (frame.w * 2, frame.h * 2),
        "the picture holds 2 pixels to the point"
    );
}

#[test]
fn a_preview_draws_at_rest_even_when_a_rule_marks_an_animation_important() {
    let repo = history();
    let component = "Welcome";
    let path = boards::preview::preview_path(component);
    let preview = repo.path().join(&path);
    std::fs::create_dir_all(preview.parent().unwrap()).unwrap();
    for (revision, stylesheet, inline) in [
        ("at-rest", "", ""),
        (
            "stylesheet-bob",
            ".logo { animation: bob 3s ease-in-out infinite !important }",
            "",
        ),
        (
            "inline-bob",
            "",
            "animation: bob 3s ease-in-out infinite !important",
        ),
    ] {
        std::fs::write(
            &preview,
            format!(
                "<!doctype html><html><head><style>\
                 @keyframes bob {{ from {{ translate: 0 24px }} to {{ translate: 0 40px }} }}\
                 {stylesheet}</style></head>\
                 <body><button class='logo' style='{inline}'>Welcome</button>\
                 <script>\
                 for (const animation of document.getAnimations()) {{\
                   animation.finished.catch(() => {{\
                     document.querySelector('button').textContent = 'Animation interrupted';\
                   }});\
                 }}\
                 </script></body></html>"
            ),
        )
        .unwrap();
        git(repo.path(), &["add", "--", &path]);
        git(repo.path(), &["commit", "-q", "-m", revision]);
        git(repo.path(), &["tag", revision]);
    }
    for revision in ["stylesheet-bob", "inline-bob"] {
        let drawings = lines(
            &test_git(),
            repo.path(),
            &args(revision, "at-rest", &[], &[component.to_string()]),
            &folders(),
            VERSION,
        )
        .unwrap();
        assert_eq!(drawings, ["alike component Welcome"], "{revision}");
    }
}

#[test]
fn a_label_below_the_viewport_changes_the_full_preview_drawing() {
    let repo = history();
    let component = "MacRow";
    let path = boards::preview::preview_path(component);
    let preview = repo.path().join(&path);
    std::fs::create_dir_all(preview.parent().unwrap()).unwrap();
    for (revision, label) in [
        ("before-label", "Open album"),
        ("after-label", "Open artist"),
    ] {
        std::fs::write(
            &preview,
            format!("<html><head></head><body><button style='margin-top:1200px' aria-label='{label}'>Open</button></body></html>"),
        )
        .unwrap();
        git(repo.path(), &["add", "--", &path]);
        git(repo.path(), &["commit", "-q", "-m", revision]);
        git(repo.path(), &["tag", revision]);
    }
    let drawings = lines(
        &test_git(),
        repo.path(),
        &args("before-label", "after-label", &[], &[component.to_string()]),
        &folders(),
        VERSION,
    )
    .unwrap();
    assert_eq!(drawings, ["differs component MacRow"]);
}

/// `history()` plus commit `p`, which adds the preview of a component, and
/// commit `d`, which deletes that preview and the board's file, and commit
/// `e`, which deletes them on a branch from `p`.
fn history_with_deletions() -> (tempfile::TempDir, String) {
    let repo = history();
    let component = "MacRow".to_string();
    let preview = repo
        .path()
        .join(boards::preview::COMPONENTS)
        .join(&component)
        .join("preview.html");
    std::fs::create_dir_all(preview.parent().unwrap()).unwrap();
    std::fs::write(
        &preview,
        "<html><head></head><body><p>a row</p></body></html>",
    )
    .unwrap();
    git(repo.path(), &["add", "-A"]);
    git(repo.path(), &["commit", "-q", "-m", "p"]);
    git(repo.path(), &["tag", "p"]);
    std::fs::remove_file(&preview).unwrap();
    delete_board(repo.path(), BOARD);
    git(repo.path(), &["commit", "-q", "-am", "d"]);
    git(repo.path(), &["tag", "d"]);
    // `e` also deletes both, on a branch of its own from `p`.
    git(repo.path(), &["checkout", "-q", "-b", "other", "p"]);
    std::fs::remove_file(&preview).unwrap();
    delete_board(repo.path(), BOARD);
    std::fs::write(repo.path().join("marker"), "e").unwrap();
    git(repo.path(), &["add", "-A"]);
    git(repo.path(), &["commit", "-q", "-m", "e"]);
    git(repo.path(), &["tag", "e"]);
    (repo, component)
}

/// Deletes the file and the canvas.json entry of the board <name> in <repo>.
fn delete_board(repo: &Path, name: &str) {
    std::fs::remove_file(repo.join(boards::board_path(name))).unwrap();
    let canvas = repo.join(boards::CANVAS);
    let mut index: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&canvas).unwrap()).unwrap();
    index["boards"]
        .as_object_mut()
        .unwrap()
        .remove(&format!("{name}{}", boards::BOARD_SUFFIX))
        .unwrap();
    std::fs::write(canvas, serde_json::to_vec(&index).unwrap()).unwrap();
}

#[test]
fn a_board_or_component_that_neither_revision_draws_draws_alike_when_their_merge_base_holds_it() {
    let (repo, component) = history_with_deletions();
    let boards = vec![BOARD.to_string()];
    let components = vec![component.clone()];
    let both_gone = lines(
        &test_git(),
        repo.path(),
        &args("d", "e", &boards, &components),
        &folders(),
        VERSION,
    )
    .unwrap();
    assert_eq!(
        both_gone,
        vec![
            format!("alike board {BOARD}"),
            format!("alike component {component}"),
        ]
    );
}

#[test]
fn a_board_or_component_that_no_revision_holds_is_an_error() {
    let (repo, _) = history_with_deletions();
    let missing = vec!["no-such-board".to_string()];
    let error = lines(
        &test_git(),
        repo.path(),
        &args("d", "e", &missing, &[]),
        &folders(),
        VERSION,
    )
    .unwrap_err();
    assert!(
        error.contains("board no-such-board exists at neither"),
        "{error}"
    );
    let missing = vec!["NoSuchComponent".to_string()];
    let error = lines(
        &test_git(),
        repo.path(),
        &args("d", "e", &[], &missing),
        &folders(),
        VERSION,
    )
    .unwrap_err();
    assert!(
        error.contains("component NoSuchComponent exists at neither"),
        "{error}"
    );
}

#[test]
fn a_board_or_component_that_exists_at_one_revision_only_differs() {
    let (repo, component) = history_with_deletions();
    let boards = vec![BOARD.to_string()];
    let components = vec![component.clone()];
    for (at, against) in [("p", "d"), ("d", "p")] {
        let changed = lines(
            &test_git(),
            repo.path(),
            &args(at, against, &boards, &components),
            &folders(),
            VERSION,
        )
        .unwrap();
        assert_eq!(
            changed,
            vec![
                format!("differs board {BOARD}"),
                format!("differs component {component}"),
            ],
            "{at} against {against}"
        );
    }
}

/// Compares <at> with <against>, of which one is `p` and the other `d`, with
/// no selectors.
fn assert_without_selectors_compares_both(at: &str, against: &str) {
    let (repo, component) = history_with_deletions();
    let drawings = lines(
        &test_git(),
        repo.path(),
        &args(at, against, &[], &[]),
        &folders(),
        VERSION,
    )
    .unwrap();
    assert_eq!(
        drawings,
        [
            format!("differs board {BOARD}"),
            format!("alike board {UNCHANGED_BOARD}"),
            format!("differs component {component}"),
        ]
    );
}

#[test]
fn without_selectors_draws_compares_the_boards_and_previews_the_first_revision_alone_holds() {
    assert_without_selectors_compares_both("p", "d");
}

#[test]
fn without_selectors_draws_compares_the_boards_and_previews_the_second_revision_alone_holds() {
    assert_without_selectors_compares_both("d", "p");
}

#[test]
fn without_selectors_draws_reports_a_canvas_entry_whose_file_is_missing() {
    let repo = history();
    std::fs::remove_file(repo.path().join(boards::board_path(BOARD))).unwrap();
    git(repo.path(), &["commit", "-q", "-am", "missing board"]);
    let error = lines(
        &test_git(),
        repo.path(),
        &args("HEAD", "c", &[], &[]),
        &folders(),
        VERSION,
    )
    .unwrap_err();
    assert!(
        error.starts_with("HEAD:") && error.contains(&boards::board_path(BOARD)),
        "{error}"
    );
}

fn drawing(png: &[u8]) -> Picture {
    Picture::of(png, &[]).unwrap()
}

#[test]
fn pictures_whose_pixels_differ_by_the_renderers_noise_draw_alike() {
    let base = png_of(40, 30, |_, _| [90, 120, 200, 255]);
    let noisy = png_of(40, 30, |x, y| {
        if (x + y) % 7 == 0 {
            [92, 118, 202, 255]
        } else {
            [90, 120, 200, 255]
        }
    });
    assert_ne!(base, noisy);
    assert!(drawing(&base).draws_like(&drawing(&noisy)).unwrap());
}

#[test]
fn pictures_with_a_pixel_further_apart_than_the_noise_or_another_size_differ() {
    let base = png_of(40, 30, |_, _| [90, 120, 200, 255]);
    let recoloured = png_of(40, 30, |x, y| {
        if (x, y) == (3, 4) {
            [93, 120, 200, 255]
        } else {
            [90, 120, 200, 255]
        }
    });
    assert!(!drawing(&base).draws_like(&drawing(&recoloured)).unwrap());
    let taller = png_of(40, 31, |_, _| [90, 120, 200, 255]);
    assert!(!drawing(&base).draws_like(&drawing(&taller)).unwrap());
}

#[test]
fn drawings_with_other_element_lists_differ_whatever_their_pictures() {
    let base = png_of(4, 4, |_, _| [1, 2, 3, 255]);
    let one = Picture {
        png: base.clone(),
        elements: "[{\"label\":\"Play\"}]".to_string(),
    };
    let two = Picture {
        png: base,
        elements: "[{\"label\":\"Pause\"}]".to_string(),
    };
    assert!(!one.draws_like(&two).unwrap());
}

const VERSION: &str = "c0c0c0c0c0c0c0c0";

const SHOT_BOARD: &str = "mac.dash.board";

/// `history()`'s repo with the board also under a shot name: commit `s1`, then
/// `s2`, which adds a comment to the file and so changes the board hash.
fn history_with_shot_board() -> tempfile::TempDir {
    let repo = history();
    copy_board(repo.path(), SHOT_BOARD);
    let board = repo.path().join(boards::board_path(SHOT_BOARD));
    git(repo.path(), &["add", "-A"]);
    git(repo.path(), &["commit", "-q", "-m", "s1"]);
    git(repo.path(), &["tag", "s1"]);
    let html = std::fs::read_to_string(&board).unwrap();
    std::fs::write(&board, format!("{html}\n<!-- a comment -->\n")).unwrap();
    git(repo.path(), &["commit", "-q", "-am", "s2"]);
    git(repo.path(), &["tag", "s2"]);
    repo
}

/// A shared board is drawn in the browser, and a change of its bytes alone
/// draws alike.
#[test]
fn a_shared_board_whose_bytes_alone_change_draws_alike() {
    let repo = history_of(SHARED_BOARD);
    let boards = vec![SHARED_BOARD.to_string()];
    let found = lines(
        &test_git(),
        repo.path(),
        &args("a", "b", &boards, &[]),
        &folders(),
        VERSION,
    )
    .unwrap();
    assert_eq!(found, vec![format!("alike board {SHARED_BOARD}")]);
}

/// A screen board is drawn as a shots run draws it, so a comment added to
/// its file draws alike.
#[test]
fn a_screen_board_whose_file_gains_a_comment_draws_alike() {
    let repo = history_with_shot_board();
    let boards = vec![SHOT_BOARD.to_string()];
    let found = lines(
        &test_git(),
        repo.path(),
        &args("s1", "s2", &boards, &[]),
        &folders(),
        VERSION,
    )
    .unwrap();
    assert_eq!(found, vec![format!("alike board {SHOT_BOARD}")]);
}

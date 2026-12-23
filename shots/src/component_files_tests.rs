use super::*;

const MAC: &str = "app/Shots";
const ANDROID: &str = "app/shots";

fn write(root: &Path, path: &str, text: &str) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn settings() -> Settings {
    Settings::parse(&format!(
        "shots-declared mac {MAC}\nshots-declared android {ANDROID}\nshots-preview-calls N W\n"
    ))
    .unwrap()
}

/// A repo whose components and harnesses hold one of each case: a component
/// whose capture file declares every row (AndroidRow), one whose file declares
/// some rows while a theme file declares the rest (MacRow), a shared
/// component with no capture file on either platform (Artwork), a web
/// component the repo has no web harness for (WebBox), and two capture files
/// with no preview on their platform.
fn repo() -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    let root_path = root.path();
    write(
        root_path,
        "design/system/components/MacRow/preview.html",
        "W('Label', a), W('Nested, off', b)",
    );
    write(
        root_path,
        "design/system/components/AndroidRow/preview.html",
        "<p>no rows</p>",
    );
    write(
        root_path,
        "design/system/components/Artwork/preview.html",
        "N('Square', a)",
    );
    write(
        root_path,
        "design/system/components/WebBox/preview.html",
        "N('Plain', a)",
    );
    write(
        root_path,
        &format!("{MAC}/Components/MacRow.swift"),
        r#"ShotScene(id: "mac.component.row.label") { }"#,
    );
    write(
        root_path,
        &format!("{MAC}/ShotScenes.swift"),
        r#"ShotScene(id: "mac.component.row.nested-off") { }
           ShotScene(id: "mac.component.artwork.square") { }"#,
    );
    write(root_path, &format!("{MAC}/Components/MacGone.swift"), "");
    write(root_path, &format!("{MAC}/Components/AndroidRow.swift"), "");
    write(root_path, &format!("{MAC}/Components/Notes.txt"), "");
    write(
        root_path,
        &format!("{MAC}/Components/MacRowTests.swift"),
        "",
    );
    write(
        root_path,
        "design/system/components/row-old/preview.html",
        "N('Plain', a)",
    );
    write(
        root_path,
        &format!("{ANDROID}/Components/AndroidRow.kt"),
        r#"fun a() = component("android.component.row.default") {}"#,
    );
    root
}

fn listing(root: &Path) -> Listing {
    let settings = settings();
    let declared = crate::declared::read(root, &settings.declared).unwrap();
    list(root, &Previews::of(root).unwrap(), &settings, &declared).unwrap()
}

#[test]
fn each_component_with_a_preview_has_a_capture_file_on_each_platform_that_draws_it() {
    let root = repo();
    let found = listing(root.path());
    let summary: Vec<(String, App, Option<PathBuf>)> = found
        .components
        .iter()
        .map(|c| (c.name.clone(), c.app.clone(), c.file.clone()))
        .collect();
    assert_eq!(
        summary,
        [
            (
                "AndroidRow".to_string(),
                App::named_for(Platform::Android),
                Some(PathBuf::from("app/shots/Components/AndroidRow.kt"))
            ),
            ("Artwork".to_string(), App::named_for(Platform::Mac), None),
            (
                "Artwork".to_string(),
                App::named_for(Platform::Android),
                None
            ),
            (
                "MacRow".to_string(),
                App::named_for(Platform::Mac),
                Some(PathBuf::from("app/Shots/Components/MacRow.swift"))
            ),
        ]
    );
}

#[test]
fn a_preview_row_counts_as_shot_only_when_its_components_capture_file_declares_it() {
    let root = repo();
    let found = listing(root.path());
    let rows = |name: &str, platform| -> Vec<(String, Place)> {
        found
            .components
            .iter()
            .find(|c| c.name == name && c.app == platform)
            .unwrap()
            .rows
            .iter()
            .map(|r| (r.shot.to_string(), r.place.clone()))
            .collect()
    };
    assert_eq!(
        rows("MacRow", App::named_for(Platform::Mac)),
        [
            ("mac.component.row.label".to_string(), Place::File),
            (
                "mac.component.row.nested-off".to_string(),
                Place::Elsewhere(PathBuf::from("app/Shots/ShotScenes.swift"))
            ),
        ]
    );
    assert_eq!(
        rows("AndroidRow", App::named_for(Platform::Android)),
        [("android.component.row.default".to_string(), Place::File)]
    );
    assert_eq!(
        rows("Artwork", App::named_for(Platform::Android)),
        [(
            "android.component.artwork.square".to_string(),
            Place::Nowhere
        )]
    );
}

#[test]
fn a_capture_file_whose_component_has_no_preview_on_its_platform_is_listed() {
    let root = repo();
    let found = listing(root.path());
    let strays: Vec<(PathBuf, String)> = found
        .strays
        .iter()
        .map(|s| (s.file.clone(), s.why.clone()))
        .collect();
    assert_eq!(
        strays,
        [
            (
                PathBuf::from("app/Shots/Components/AndroidRow.swift"),
                "AndroidRow is a component of android, not of mac".to_string()
            ),
            (
                PathBuf::from("app/Shots/Components/MacGone.swift"),
                "no folder design/system/components/MacGone holds a preview.html".to_string()
            ),
        ]
    );
}

#[test]
fn the_listing_names_each_gap_under_its_component_and_ends_with_the_counts() {
    let root = repo();
    let text = lines(&listing(root.path()), &[]);
    assert_eq!(
        text,
        [
            "Artwork on mac: no Components/Artwork.swift in app/Shots",
            "  mac.component.artwork.square: app/Shots/ShotScenes.swift declares it, not this file",
            "Artwork on android: no Components/Artwork.kt in app/shots",
            "  android.component.artwork.square: no harness file declares it",
            "MacRow on mac: app/Shots/Components/MacRow.swift",
            "  mac.component.row.nested-off: app/Shots/ShotScenes.swift declares it, not this file",
            "Capture files with no preview:",
            "  app/Shots/Components/AndroidRow.swift: AndroidRow is a component of android, not of mac",
            "  app/Shots/Components/MacGone.swift: no folder design/system/components/MacGone holds a preview.html",
            "Preview folders whose name is no component name, so no capture file can be named for them:",
            "  design/system/components/row-old",
            "3 preview rows of 3 components have no shot in their capture files, 2 capture files have no preview, and 1 preview folder has no component name.",
        ]
    );
}

fn listing_with(root: &Path, extra: &str) -> Result<Listing, String> {
    let settings = Settings::parse(&format!(
        "shots-declared mac {MAC}\nshots-declared android {ANDROID}\nshots-preview-calls N W\n{extra}"
    ))
    .unwrap();
    let declared = crate::declared::read(root, &settings.declared).unwrap();
    list(root, &Previews::of(root).unwrap(), &settings, &declared)
}

/// A component the design draws that the app has no view for has no shot to
/// keep: the listing leaves it out on that platform and says how many it left
/// out.
#[test]
fn a_design_only_component_is_left_out_of_the_listing_and_counted() {
    let root = repo();
    let found = listing_with(
        root.path(),
        "shots-design-only mac Artwork\nshots-design-only android Artwork\n",
    )
    .unwrap();
    assert!(found.components.iter().all(|c| c.name != "Artwork"));
    assert_eq!(found.design_only, 2);
    let text = lines(&found, &[]);
    assert!(
        !text.iter().any(|line| line.contains("Artwork")),
        "{text:?}"
    );
    assert_eq!(
        text.last().unwrap(),
        "1 preview row of 1 component has no shot in its capture file, 2 capture files have no preview, and 1 preview folder has no component name. 2 components draw for the design only and have no shots."
    );
    // On one platform only: the component stays listed on the other.
    let one = listing_with(root.path(), "shots-design-only android Artwork\n").unwrap();
    assert_eq!(one.design_only, 1);
    assert!(
        one.components
            .iter()
            .any(|c| c.name == "Artwork" && c.app == App::named_for(Platform::Mac))
    );
}

#[test]
fn a_design_only_line_for_a_component_with_no_preview_there_is_refused() {
    let root = repo();
    for line in [
        "shots-design-only mac Missing",
        "shots-design-only mac AndroidRow",
    ] {
        let error = listing_with(root.path(), &format!("{line}\n")).unwrap_err();
        assert!(error.contains("has no preview"), "{line}: {error}");
    }
}

#[test]
fn every_design_only_line_that_names_a_lost_component_or_row_is_reported() {
    let root = repo();
    let settings = Settings::parse(&format!(
        "shots-declared mac {MAC}\nshots-preview-calls N W\n\
         shots-design-only mac Cover MacRow.label MacRow.gone Artwork\n"
    ))
    .unwrap();
    let previews = Previews::of(root.path()).unwrap();
    let problems = design_only_problems(root.path(), &previews, &settings).unwrap();
    assert_eq!(problems.len(), 2, "{problems:?}");
    assert!(problems[0].contains("Cover") && problems[0].contains("no preview"));
    assert!(problems[1].contains("MacRow.gone") && problems[1].contains("no row"));
}

/// A platform that draws only some rows of a component marks the others as
/// design only: those rows have no shot to keep, the component's other rows
/// still need theirs, and the listing counts the rows it left out.
#[test]
fn a_design_only_row_is_left_out_of_its_components_rows_and_counted() {
    let root = repo();
    let found = listing_with(root.path(), "shots-design-only mac MacRow.nested-off\n").unwrap();
    assert_eq!(found.design_only, 0);
    assert_eq!(found.design_only_rows, 1);
    let row = found
        .components
        .iter()
        .find(|c| c.name == "MacRow")
        .unwrap();
    let shots: Vec<String> = row.rows.iter().map(|r| r.shot.to_string()).collect();
    assert_eq!(shots, ["mac.component.row.label"]);
    let text = lines(&found, &[]);
    assert!(
        !text.iter().any(|line| line.contains("nested-off")),
        "{text:?}"
    );
    assert_eq!(
        text.last().unwrap(),
        "2 preview rows of 2 components have no shot in their capture files, 2 capture files have no preview, and 1 preview folder has no component name. 1 preview row draws for the design only and has no shot."
    );
    // The row stays on the other platform's components and in the rest of
    // the component's rows: AndroidRow has one row, which stays.
    let other = listing_with(root.path(), "shots-design-only android MacRow.nested-off\n");
    assert!(other.unwrap_err().contains("has no preview there"));
}

#[test]
fn a_design_only_row_that_is_no_row_of_its_component_is_refused() {
    let root = repo();
    for (line, why) in [
        (
            "shots-design-only mac MacRow.nested",
            "is no row of MacRow's preview",
        ),
        (
            "shots-design-only mac MacRow.Label",
            "is no row of MacRow's preview",
        ),
        ("shots-design-only mac Missing.label", "has no preview"),
        ("shots-design-only mac AndroidRow.default", "has no preview"),
        (
            "shots-design-only android AndroidRow.label",
            "is no row of AndroidRow's preview",
        ),
    ] {
        let error = listing_with(root.path(), &format!("{line}\n")).unwrap_err();
        assert!(error.contains(why), "{line}: {error}");
    }
}

#[test]
fn a_named_component_shows_every_row_whether_its_file_declares_it_or_not() {
    let root = repo();
    let found = listing(root.path());
    assert_eq!(
        lines(&found, &["MacRow".to_string(), "AndroidRow".to_string()]),
        [
            "AndroidRow on android: app/shots/Components/AndroidRow.kt",
            "  android.component.row.default: this file declares it",
            "MacRow on mac: app/Shots/Components/MacRow.swift",
            "  mac.component.row.label: this file declares it",
            "  mac.component.row.nested-off: app/Shots/ShotScenes.swift declares it, not this file",
            "Capture files with no preview:",
            "  app/Shots/Components/AndroidRow.swift: AndroidRow is a component of android, not of mac",
            "1 preview row of 1 component has no shot in its capture file, and 1 capture file has no preview.",
        ]
    );
    assert_eq!(
        lines(&found, &["MacGone".to_string()]),
        [
            "Capture files with no preview:",
            "  app/Shots/Components/MacGone.swift: no folder design/system/components/MacGone holds a preview.html",
            "1 capture file has no preview.",
        ]
    );
    assert_eq!(
        lines(&found, &["Artwork".to_string()]).last().unwrap(),
        "2 preview rows of 2 components have no shot in their capture files."
    );
    assert!(check_names(&found, &["MacRow".to_string(), "MacGone".to_string()]).is_ok());
    let unknown = check_names(&found, &["MacNothing".to_string()]).unwrap_err();
    assert!(unknown.contains("MacNothing"), "{unknown}");
}

#[test]
fn a_repo_with_no_component_shots_to_keep_says_so() {
    let root = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(root.path().join(MAC)).unwrap();
    std::fs::create_dir_all(root.path().join(ANDROID)).unwrap();
    let found = listing(root.path());
    assert!(found.components.is_empty() && found.strays.is_empty() && found.unnamed.is_empty());
    assert_eq!(
        lines(&found, &[]),
        ["Each preview row has its shot in its component's capture file."]
    );
}

fn gpui_capture_sources(root: &Path, source: &str) -> Settings {
    write(
        root,
        "app/shots/src/lib.rs",
        r#"fn scenes() { shot("gpui.library.albums", albums); }"#,
    );
    write(root, "app/component-shots/src/gpui_window.rs", source);
    write(
        root,
        "design/system/components/GpuiWindow/preview.html",
        "W('Window', frame)",
    );
    Settings::parse(
        "shots-declared gpui app/shots/src app/component-shots/src\nshots-preview-calls W\n",
    )
    .unwrap()
}

#[test]
fn gpui_capture_reads_both_crates_and_finds_the_window_row() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let settings = gpui_capture_sources(
        root,
        r##"
        fn scenes() -> Vec<Scene> {
            /* component("gpui.component.window.hidden", frame) */
            vec![component(
                "gpui.component.window.window",
                frame,
            )] // component("gpui.component.window.comment", frame)
        }
        #[cfg(test)] mod tests { fn helper() { component("bad"); } }
        #[test] fn test_scene() { component("bad"); }
    "##,
    );
    write(root, "app/component-shots/src/lib.rs", "mod gpui_window;");
    write(
        root,
        "app/component-shots/src/helper.rs",
        r##"const EXAMPLE: &str = r#"component("bad")"#;"##,
    );
    write(
        root,
        "app/component-shots/src/window_tests.rs",
        "fn fake() { component(name); }",
    );
    write(root, "app/src/lib.rs", "fn helper() { shot(name); }");
    let declared = declared::read(root, &settings.declared).unwrap();
    assert_eq!(declared.len(), 2);
    let screen = declared
        .iter()
        .find(|d| matches!(d.name, Name::Screen(_)))
        .unwrap();
    assert_eq!(screen.name.to_string(), "gpui.library.albums");
    let found = list(root, &Previews::of(root).unwrap(), &settings, &declared).unwrap();
    assert!(!found.has_gaps(), "{found:?}");
    let [window] = &found.components[..] else {
        panic!("{found:?}")
    };
    assert_eq!(
        window.file.as_deref(),
        Some(Path::new("app/component-shots/src/gpui_window.rs"))
    );
    assert_eq!(window.rows[0].place, Place::File);
    assert_eq!(
        window.rows[0].shot.file_name("png"),
        "gpui.component.window.window@gpui.png"
    );
}

#[test]
fn gpui_capture_lists_a_missing_row() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let settings = gpui_capture_sources(root, "");
    let declared = declared::read(root, &settings.declared).unwrap();
    let found = list(root, &Previews::of(root).unwrap(), &settings, &declared).unwrap();
    assert_eq!(found.components[0].rows[0].place, Place::Nowhere);
}

#[test]
fn gpui_capture_rejects_a_repeat_in_one_file() {
    let temp = tempfile::tempdir().unwrap();
    let settings = gpui_capture_sources(
        temp.path(),
        r#"fn scenes() {
        component("gpui.component.window.window", frame);
        component("gpui.component.window.window", frame);
    }"#,
    );
    assert!(matches!(
        declared::read(temp.path(), &settings.declared),
        Err(declared::DeclaredError::Twice { .. })
    ));
}

#[test]
fn gpui_capture_reports_the_file_of_a_nonliteral_declaration() {
    let temp = tempfile::tempdir().unwrap();
    let settings = gpui_capture_sources(temp.path(), "fn scenes() { component(id, frame); }");
    let error = declared::read(temp.path(), &settings.declared)
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("gpui_window.rs") && error.contains("literal"),
        "{error}"
    );
}

#[test]
fn gpui_capture_reads_scene_calls_in_macro_arguments() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let settings = gpui_capture_sources(
        root,
        r#"fn scenes() {
            register!(rows => [component("gpui.component.window.window", frame)]);
            trace!(log.component(name), "shot(bad)");
            vec![component("gpui.component.window.maximized", frame); 1];
        }"#,
    );
    let scenes = declared::read(root, &settings.declared).unwrap();
    let names: Vec<_> = scenes.iter().map(|scene| scene.name.to_string()).collect();
    assert!(names.contains(&"gpui.component.window.window".to_owned()));
    assert!(names.contains(&"gpui.component.window.maximized".to_owned()));
}

#[test]
fn gpui_capture_finds_nested_screen_and_component_modules() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let settings = gpui_capture_sources(root, "");
    std::fs::remove_file(root.join("app/component-shots/src/gpui_window.rs")).unwrap();
    write(root, "app/component-shots/src/lib.rs", "mod controls;");
    write(
        root,
        "app/component-shots/src/controls/mod.rs",
        "mod gpui_window;",
    );
    let window = "app/component-shots/src/controls/gpui_window.rs";
    write(
        root,
        window,
        r#"fn scenes() { component("gpui.component.window.window", frame); }"#,
    );
    write(
        root,
        "app/shots/src/lib.rs",
        "mod library; #[cfg(test)] mod tests;",
    );
    write(
        root,
        "app/shots/src/tests/mod.rs",
        "fn fake() { shot(name); }",
    );
    write(root, "app/shots/src/library/mod.rs", "mod albums;");
    let albums = "app/shots/src/library/albums.rs";
    write(
        root,
        albums,
        r#"fn scenes() { shot("gpui.library.albums", albums); }"#,
    );
    let scenes = declared::read(root, &settings.declared).unwrap();
    assert!(scenes.iter().any(|scene| scene.file == root.join(albums)));
    let found = list(root, &Previews::of(root).unwrap(), &settings, &scenes).unwrap();
    assert!(!found.has_gaps(), "{found:?}");
    assert_eq!(found.components[0].file.as_deref(), Some(Path::new(window)));
}

#[test]
fn gpui_capture_names_both_modules_when_two_files_split_a_components_rows() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let settings = gpui_capture_sources(
        root,
        r#"fn scenes() { component("gpui.component.window.window", frame); }"#,
    );
    write(
        root,
        "app/component-shots/src/controls/gpui_window.rs",
        r#"fn scenes() { component("gpui.component.window.maximized", frame); }"#,
    );
    let scenes = declared::read(root, &settings.declared).unwrap();
    let error = list(root, &Previews::of(root).unwrap(), &settings, &scenes).unwrap_err();
    assert!(
        error.contains("src/gpui_window.rs") && error.contains("src/controls/gpui_window.rs"),
        "{error}"
    );
}

#[test]
fn gpui_capture_lists_the_empty_module_under_its_actual_path() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let settings = gpui_capture_sources(root, "");
    std::fs::remove_file(root.join("app/component-shots/src/gpui_window.rs")).unwrap();
    let window = "app/component-shots/src/controls/gpui_window.rs";
    write(root, window, "");
    let scenes = declared::read(root, &settings.declared).unwrap();
    let found = list(root, &Previews::of(root).unwrap(), &settings, &scenes).unwrap();
    assert_eq!(found.components[0].file.as_deref(), Some(Path::new(window)));
    assert_eq!(found.components[0].rows[0].place, Place::Nowhere);
}

#[test]
fn gpui_capture_finds_a_stray_module_by_component_name() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let settings = gpui_capture_sources(root, "");
    write(
        root,
        "app/component-shots/src/gpui_qr_scanner.rs",
        r#"fn scenes() { component("gpui.component.qr-scanner.ready", scanner); }"#,
    );
    let scenes = declared::read(root, &settings.declared).unwrap();
    let found = list(root, &Previews::of(root).unwrap(), &settings, &scenes).unwrap();
    let requested = ["GpuiQRScanner".to_string()];
    check_names(&found, &requested).unwrap();
    let output = lines(&found, &requested);
    assert!(
        output
            .iter()
            .any(|line| line.contains("gpui_qr_scanner.rs"))
    );
}

#[test]
fn gpui_capture_lists_no_stray_for_a_screen_file() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let settings = gpui_capture_sources(root, "");
    write(
        root,
        "app/shots/src/welcome_opening.rs",
        r#"fn scenes() { shot("gpui.welcome.opening", opening); }"#,
    );
    let scenes = declared::read(root, &settings.declared).unwrap();
    let found = list(root, &Previews::of(root).unwrap(), &settings, &scenes).unwrap();
    assert_eq!(found.strays, []);
}

#[test]
fn gpui_capture_names_the_folders_of_a_missing_module() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let settings = gpui_capture_sources(root, "");
    std::fs::remove_file(root.join("app/component-shots/src/gpui_window.rs")).unwrap();
    write(root, "app/component-shots/src/lib.rs", "");
    let scenes = declared::read(root, &settings.declared).unwrap();
    let found = list(root, &Previews::of(root).unwrap(), &settings, &scenes).unwrap();
    assert_eq!(
        lines(&found, &[])[0],
        "GpuiWindow on gpui: no gpui_window.rs in app/shots/src, app/component-shots/src"
    );
}

#[test]
fn gpui_capture_reads_one_folder_with_its_subfolders() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let folders = gpui_capture_sources(
        root,
        r#"fn scenes() { component("gpui.component.window.window", frame); }"#,
    );
    write(
        root,
        "app/shots/src/library/artists.rs",
        r#"fn scenes() { shot("gpui.library.artists", artists); }"#,
    );
    let names = |settings: &Settings| -> Vec<String> {
        let scenes = declared::read(root, &settings.declared).unwrap();
        scenes.iter().map(|scene| scene.name.to_string()).collect()
    };
    let one = Settings::parse("shots-declared gpui app\n").unwrap();
    assert_eq!(names(&one), names(&folders));
    assert_eq!(names(&one).len(), 3);
}

#[test]
fn gpui_capture_reads_a_file_once_when_two_folders_hold_it() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    gpui_capture_sources(
        root,
        r#"fn scenes() { component("gpui.component.window.window", frame); }"#,
    );
    let settings =
        Settings::parse("shots-declared gpui app app/component-shots/src\nshots-preview-calls W\n")
            .unwrap();
    let scenes = declared::read(root, &settings.declared).unwrap();
    // The fixture's screen and its component, though two folders hold the latter.
    assert_eq!(scenes.len(), 2);
    let found = list(root, &Previews::of(root).unwrap(), &settings, &scenes).unwrap();
    assert!(!found.has_gaps(), "{found:?}");
}

#[test]
fn two_folders_with_one_components_file_are_refused_by_name() {
    let root = repo();
    write(root.path(), "app/More/Components/MacRow.swift", "");
    let settings = Settings::parse(&format!(
        "shots-declared mac {MAC} app/More\nshots-preview-calls N W\n"
    ))
    .unwrap();
    let scenes = declared::read(root.path(), &settings.declared).unwrap();
    let previews = Previews::of(root.path()).unwrap();
    let error = list(root.path(), &previews, &settings, &scenes).unwrap_err();
    assert!(
        error.contains("app/More/Components/MacRow.swift")
            && error.contains("app/Shots/Components/MacRow.swift"),
        "{error}"
    );
}

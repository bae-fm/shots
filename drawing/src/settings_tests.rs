use super::*;
use crate::failing::WarningKind;
use crate::names::Platform;

const SHOTS_FILE: &str = "\
mac build ./run.sh
shots mac builds shots run --app mac --select {select}
app-shots mac //mac:compared_shots
shots-declared mac mac/Shots
shots-declared android android/shots
shots-preview .row .row-name .row-cell
shots-preview-calls N W
shots-unshot .keyboard .other
shots-animated .spinner .throbber
shots-picture .cover
shots-picture .artwork
";

#[test]
fn the_shots_lines_are_read_and_the_others_skipped() {
    let settings = Settings::parse(SHOTS_FILE).unwrap();
    assert_eq!(
        settings.declaring_apps(),
        [
            App::named_for(Platform::Mac),
            App::named_for(Platform::Android)
        ]
    );
    assert_eq!(
        settings.declared,
        [
            (App::named_for(Platform::Mac), vec!["mac/Shots".to_string()]),
            (
                App::named_for(Platform::Android),
                vec!["android/shots".to_string()]
            )
        ]
    );
    let preview = settings.preview("MacRow").unwrap();
    assert_eq!(
        (preview.row.as_str(), preview.name.as_str()),
        (".row", ".row-name")
    );
    assert_eq!(preview.cell, ".row-cell");
    assert_eq!(settings.preview_calls, ["N", "W"]);
    assert_eq!(settings.unshot, [".keyboard", ".other"]);
    assert_eq!(settings.animated, [".spinner", ".throbber"]);
    assert_eq!(settings.pictures, [".cover", ".artwork"]);
    assert_eq!(
        settings.tests,
        [(
            App::named_for(Platform::Mac),
            "//mac:compared_shots".to_string()
        )]
    );
}

#[test]
fn a_marker_lines_selector_is_the_rest_of_the_line() {
    let settings = Settings::parse(
        "shots-slot  .pane .slot \n\
         shots-glyph svg.glyph\n\
         shots-window mac .window, .main > .sheet\n\
         shots-window android .dialog\n\
         shots-body-class android preview-android\n",
    )
    .unwrap();
    let mac = settings.markers(&App::named_for(Platform::Mac));
    assert_eq!(
        (mac.slot, mac.glyph, mac.window, mac.body_class),
        (
            Some(".pane .slot"),
            Some("svg.glyph"),
            Some(".window, .main > .sheet"),
            None
        )
    );
    let android = settings.markers(&App::named_for(Platform::Android));
    assert_eq!(
        (android.slot, android.window, android.body_class),
        (
            Some(".pane .slot"),
            Some(".dialog"),
            Some("preview-android")
        )
    );
}

#[test]
fn an_apps_focus_and_selection_selectors_mark_its_boards_alone() {
    let settings = Settings::parse(
        "shots-focus mac .bae-m-input-focused\n\
         shots-selection mac .bae-m-selection\n",
    )
    .unwrap();
    let mac = settings.markers(&App::named_for(Platform::Mac));
    assert_eq!(
        (mac.focus, mac.selection),
        (Some(".bae-m-input-focused"), Some(".bae-m-selection"))
    );
    let ios = settings.markers(&App::named_for(Platform::Ios));
    assert_eq!((ios.focus, ios.selection), (None, None));
    let repeated = Settings::parse("shots-focus mac .a\nshots-focus mac .b\n").unwrap_err();
    assert!(
        repeated.to_string().contains("second focus selector"),
        "{repeated}"
    );
}

#[test]
fn a_window_selector_may_hold_its_apps_name() {
    let settings = Settings::parse("shots-window mac mac-window, .mac\n").unwrap();
    assert_eq!(
        settings.markers(&App::named_for(Platform::Mac)).window,
        Some("mac-window, .mac")
    );
}

#[test]
fn a_repo_with_no_shots_lines_has_no_settings() {
    let settings = Settings::parse("mac build ./run.sh\n").unwrap();
    assert_eq!(settings, Settings::default());
    assert!(
        settings
            .preview("MacRow")
            .unwrap_err()
            .to_string()
            .contains("no shots-preview line")
    );
}

#[test]
fn a_design_only_line_names_the_components_a_platform_draws_for_the_design_alone() {
    let settings = Settings::parse(
        "shots-design-only mac AppIcon Sym\nshots-design-only android AppIcon ImportSheep\n",
    )
    .unwrap();
    assert_eq!(
        settings.design_only,
        [
            (App::named_for(Platform::Mac), "AppIcon".to_string()),
            (App::named_for(Platform::Mac), "Sym".to_string()),
            (App::named_for(Platform::Android), "AppIcon".to_string()),
            (App::named_for(Platform::Android), "ImportSheep".to_string()),
        ]
    );
}

#[test]
fn a_design_only_line_names_single_rows_as_component_dot_row() {
    let settings =
        Settings::parse("shots-design-only android Logo.inline Logo.sheep Sym\n").unwrap();
    assert_eq!(
        settings.design_only,
        [
            (App::named_for(Platform::Android), "Logo.inline".to_string()),
            (App::named_for(Platform::Android), "Logo.sheep".to_string()),
            (App::named_for(Platform::Android), "Sym".to_string()),
        ]
    );
}

#[test]
fn a_shots_line_it_cannot_read_is_refused() {
    for (line, why) in [
        ("shots-stage", "names no app"),
        ("shots-stage tv ./x.sh", "names no app"),
        ("shots-stage web", "nothing else"),
        ("shots-capture mac ./x.sh", "no line builds shots knows"),
        ("shots-declared mac ../out", "outside the repo"),
        ("shots-preview .row .name", "selectors"),
        ("shots-unshot", "names nothing"),
        ("shots-slot", "names nothing"),
        ("shots-glyph  ", "names nothing"),
        ("shots-slot .a\nshots-slot .b", "repeats shots-slot"),
        ("shots-glyph .a\nshots-glyph .b", "repeats shots-glyph"),
        ("shots-window", "names no app"),
        ("shots-window .window", "names no app"),
        ("shots-window mac", "nothing else"),
        (
            "shots-window mac .a\nshots-window mac .b",
            "second window selector",
        ),
        ("shots-body-class tv a", "names no app"),
        ("shots-body-class android", "nothing else"),
        ("shots-body-class android a b", "more than one class"),
        (
            "shots-body-class android .a",
            "a selector where a class's name goes",
        ),
        (
            "shots-body-class android a\nshots-body-class android b",
            "second body class",
        ),
        ("shots-design-only", "names no app"),
        ("shots-design-only mac", "names no component"),
        ("shots-design-only tv Sym", "names no app"),
        ("shots-design-only android Logo.", "names no row"),
        ("shots-design-only android .inline", "names no component"),
        ("shots-failing", "names no app"),
        ("shots-failing tv moved", "names no app"),
        ("shots-failing android", "names no warning kind"),
        (
            "shots-failing android moved movd",
            "names \"movd\", which is no warning kind",
        ),
        ("shots-failing android missing", "which is no warning kind"),
        ("shots-guess x", "no line builds shots knows"),
        ("shots-source app-shots", "no line builds shots knows"),
        ("app-shots mac", "needs an app and its test"),
        ("app-shots tv //a:shots", "names no app"),
        (
            "app windows web\napp-shots windows //a:shots",
            "no test compares",
        ),
        ("app-shots web //a:shots", "no test compares"),
        (
            "app-shots mac //a:shots\napp-shots mac //b:shots",
            "a second test",
        ),
    ] {
        let error = Settings::parse(line).unwrap_err().to_string();
        assert!(error.contains(why), "{line}: {error}");
    }
}

#[test]
fn shots_animated_requires_a_selector() {
    assert_eq!(
        Settings::parse("shots-animated").unwrap_err(),
        SettingsError::Line("shots-animated".to_string(), "names nothing")
    );
}

#[test]
fn shots_picture_requires_a_selector() {
    assert_eq!(
        Settings::parse("shots-picture").unwrap_err(),
        SettingsError::Line("shots-picture".to_string(), "names nothing")
    );
}

#[test]
fn app_lines_name_the_apps_the_other_lines_are_keyed_by() {
    let settings = Settings::parse(
        "app windows web\napp linux web\n\
         shots-stage windows ./windows.sh {shot}\nshots-stage linux ./linux.sh {shot}\n\
         shots-declared windows app/windows\nshots-declared linux app/linux\n\
         shots-design-only linux Sym\n",
    )
    .unwrap();
    let windows = settings.app("windows").unwrap();
    let linux = settings.app("linux").unwrap();
    assert_eq!(
        (windows.platform, linux.platform),
        (Platform::Web, Platform::Web)
    );
    assert_eq!(settings.declaring_apps(), [linux.clone(), windows.clone()]);
    assert_eq!(
        settings.declared,
        [
            (windows, vec!["app/windows".to_string()]),
            (linux.clone(), vec!["app/linux".to_string()])
        ]
    );
    assert_eq!(settings.design_only, [(linux, "Sym".to_string())]);
}

#[test]
fn a_stage_gives_its_app_one_command() {
    let line = "shots-stage web ./serve.sh {shot}";
    let settings = Settings::parse(line).unwrap();
    assert_eq!(
        settings.stage,
        [(
            settings.app("web").unwrap(),
            Stage {
                line: line.to_string(),
                command: vec!["./serve.sh".to_string(), "{shot}".to_string()]
            }
        )]
    );
    let error = Settings::parse("shots-stage web a\nshots-stage web b\n")
        .unwrap_err()
        .to_string();
    assert!(error.contains("second command"), "{error}");
}

#[test]
fn a_line_that_names_an_app_no_line_gives_is_refused() {
    for line in [
        "shots-stage windows ./x.sh",
        "shots-declared windows app/x",
        "shots-design-only windows Sym",
    ] {
        let error = Settings::parse(line).unwrap_err().to_string();
        assert!(error.contains("names no app"), "{line}: {error}");
    }
    assert!(Settings::parse("app windows avalonia\n").is_err());
}

#[test]
fn a_shots_failing_line_names_an_app_s_failing_warning_kinds() {
    let settings = Settings::parse(
        "shots-failing android moved resized\nshots-failing ios moved\n\
         shots-failing android font-size\n",
    )
    .unwrap();
    assert_eq!(
        settings.failing.of("android"),
        [
            WarningKind::Moved,
            WarningKind::Resized,
            WarningKind::FontSize
        ]
        .into()
    );
    assert_eq!(settings.failing.of("ios"), [WarningKind::Moved].into());
    assert!(settings.failing.of("mac").is_empty());
}

#[test]
fn the_lines_a_drawing_reads_give_its_boards_the_markers_of_the_whole_file() {
    let text = "shots-preview .row .row-name .row-cell\n\
         shots-unshot .keyboard\n\
         shots-animated .spinner\n\
         shots-picture .cover\n\
         shots-slot .slot\n\
         shots-glyph svg.glyph\n\
         shots-window mac .window\n\
         shots-focus mac .focused\n\
         shots-selection mac .selected\n\
         shots-body-class mac on-mac\n\
         shots-window android .dialog\n";
    let mac = App::named_for(Platform::Mac);
    let all = |list: &str| Some(list.to_string());
    let lines = drawing_lines(text, &BTreeSet::from([&mac]), all);
    assert!(!lines.contains("android"), "{lines}");
    let whole = Settings::parse(text).unwrap();
    let drawn = Settings::parse(&lines).unwrap();
    assert_eq!(drawn.markers(&mac), whole.markers(&mac));
    assert_eq!(drawn.preview, whole.preview);
    let edited = format!("# A comment.\n{}", text.replace(".dialog", ".popup"));
    assert_eq!(drawing_lines(&edited, &BTreeSet::from([&mac]), all), lines);
}

#[test]
fn a_marker_line_has_the_selectors_that_a_drawing_keeps() {
    let text = "shots-unshot .keyboard .caret\n\
         shots-picture .cover\n\
         shots-slot .slot\n\
         shots-glyph svg.glyph\n";
    let mac = App::named_for(Platform::Mac);
    let kept = |list: &str| (list == ".caret" || list == "svg.glyph").then(|| list.to_string());
    let lines = drawing_lines(text, &BTreeSet::from([&mac]), kept);
    assert_eq!(lines, "shots-unshot .caret\nshots-glyph svg.glyph\n");
    let drawn = Settings::parse(text).unwrap().matching(kept);
    assert_eq!(Settings::parse(&lines).unwrap(), drawn);
}

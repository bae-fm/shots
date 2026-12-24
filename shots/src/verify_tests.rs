use super::*;
use crate::compare::regions::Region;
use crate::compare::{at, painted};
use drawing::failing::WarningKind;
use drawing::names::Apps;

fn name(text: &str) -> Name {
    Name::parse(text, &Apps::default()).unwrap()
}

#[test]
fn a_mac_window_compares_content_inside_its_corners() {
    let pair = compare_window(
        "mac.welcome.a",
        window_picture(1, 16, [255, 255, 255, 255], false),
        window_picture(2, 16, [0, 0, 0, 0], false),
    );
    assert!(pair.warnings.is_empty(), "{:?}", pair.warnings);
}

#[test]
fn a_different_window_shape_reports_one_warning() {
    for (board, shot) in [(24, 16), (16, 24)] {
        let pair = compare_window_cut(
            "mac.welcome.a",
            f64::from(board),
            window_picture(2, board, [255, 255, 255, 255], false),
            window_picture(2, shot, [0, 0, 0, 0], false),
        );
        assert_eq!(pair.warnings, [Warning::WindowCorners]);
    }
}

#[test]
fn a_board_whose_window_fill_matches_its_backdrop_compares_by_its_window_element() {
    let backdrop = [40, 40, 40, 255];
    let same = compare_window(
        "mac.welcome.a",
        window_picture(2, 16, backdrop, false),
        window_picture(2, 16, [0, 0, 0, 0], false),
    );
    assert!(same.warnings.is_empty(), "{:?}", same.warnings);
    let other = compare_window_cut(
        "mac.welcome.a",
        24.0,
        window_picture(2, 24, backdrop, false),
        window_picture(2, 16, [0, 0, 0, 0], false),
    );
    assert_eq!(other.warnings, [Warning::WindowCorners]);
}

#[test]
fn a_board_whose_page_draws_no_window_element_has_square_corners() {
    let pair = compare_window_cut(
        "mac.welcome.a",
        0.0,
        window_picture(2, 0, [255, 255, 255, 255], false),
        window_picture(2, 16, [0, 0, 0, 0], false),
    );
    assert_eq!(pair.warnings, [Warning::WindowCorners]);
}

#[test]
fn a_component_that_draws_a_window_compares_nothing_outside_its_corners() {
    // mac.component.alert.suppression: the board draws the preview page's
    // #222230 outside the window's corners, and the shot leaves them clear.
    let pair = compare_window(
        "mac.component.alert.suppression",
        window_picture(2, 16, [34, 34, 48, 255], false),
        window_picture(2, 16, [0, 0, 0, 14], false),
    );
    assert!(pair.warnings.is_empty(), "{:?}", pair.warnings);
}

#[test]
fn a_component_whose_board_draws_no_window_compares_its_corners() {
    let pair = compare_with_window(
        "mac.component.card.plain",
        None,
        window_picture(2, 0, [255, 255, 255, 255], false),
        window_picture(2, 16, [0, 0, 0, 0], false),
    );
    // The pictures differ at the corners, which the region check marks.
    assert!(!pair.warnings.contains(&Warning::WindowCorners));
    assert_eq!(pair.warnings.len(), 4, "{:?}", pair.warnings);
}

#[test]
fn a_board_with_no_window_read_has_no_corners_to_compare() {
    let pair = compare_with_window(
        "mac.welcome.a",
        None,
        window_picture(2, 0, [255, 255, 255, 255], false),
        window_picture(2, 16, [0, 0, 0, 0], false),
    );
    // The pictures still differ at the corners, which the region check marks.
    assert!(!pair.warnings.contains(&Warning::WindowCorners));
    assert_eq!(pair.warnings.len(), 4, "{:?}", pair.warnings);
}

#[test]
fn a_one_pixel_shift_in_the_window_outline_draws_no_warning() {
    let pair = compare_window_cut(
        "mac.welcome.a",
        18.0,
        window_picture(1, 18, [255, 255, 255, 255], false),
        window_picture(1, 16, [0, 0, 0, 0], false),
    );
    assert!(pair.warnings.is_empty(), "{:?}", pair.warnings);
}

#[test]
fn a_difference_inside_a_mac_window_corner_still_marks_its_region() {
    let pair = compare_window(
        "mac.welcome.a",
        window_picture(2, 16, [255, 255, 255, 255], true),
        window_picture(2, 16, [0, 0, 0, 0], false),
    );
    let [Warning::Region(Region { bounds, .. })] = &pair.warnings[..] else {
        panic!("expected one picture region, found {:?}", pair.warnings);
    };
    assert_eq!((bounds.x, bounds.y), (0.0, 0.0));
}

#[test]
fn an_android_picture_compares_its_corners() {
    let pair = compare_window(
        "android.welcome.a",
        window_picture(1, 16, [255, 255, 255, 255], false),
        window_picture(1, 16, [0, 0, 0, 0], false),
    );
    assert_eq!(pair.warnings.len(), 4);
    assert!(
        pair.warnings
            .iter()
            .all(|w| matches!(w, Warning::Region(_)))
    );
}

#[test]
fn window_buttons_at_the_same_places_in_the_same_colours_compare_equal() {
    // mac.settings.people.invite-waiting: both sides draw coloured buttons.
    let pair = compare_window(
        "mac.welcome.a",
        with_buttons(
            window_picture(2, 16, [255, 255, 255, 255], false),
            2,
            &BOARD_BUTTONS,
        ),
        with_buttons(window_picture(2, 16, [0, 0, 0, 0], false), 2, &SHOT_BUTTONS),
    );
    assert!(pair.warnings.is_empty(), "{:?}", pair.warnings);
}

#[test]
fn grey_window_buttons_where_the_board_draws_coloured_ones_warn() {
    // mac.welcome.add-this-device.waiting: the shot's window is not key, so
    // its buttons are grey where the board's are red, yellow and green.
    let grey = SHOT_BUTTONS.map(|(x, y, _)| (x, y, [179, 179, 179]));
    let pair = compare_window(
        "mac.welcome.a",
        with_buttons(
            window_picture(2, 16, [255, 255, 255, 255], false),
            2,
            &BOARD_BUTTONS,
        ),
        with_buttons(window_picture(2, 16, [0, 0, 0, 0], false), 2, &grey),
    );
    let [warning @ Warning::WindowButtons(_)] = &pair.warnings[..] else {
        panic!(
            "expected one window buttons warning, found {:?}",
            pair.warnings
        );
    };
    assert_eq!(
        warning.sentence(),
        "The window buttons are #F45348, #FDBA01 and #00BD00 on the board and #B3B3B3, #B3B3B3 and #B3B3B3 in the shot"
    );
}

#[test]
fn a_window_button_in_another_place_marks_the_area() {
    let mut moved = SHOT_BUTTONS;
    moved[1].0 += 4.0;
    let pair = compare_window(
        "mac.welcome.a",
        with_buttons(
            window_picture(2, 16, [255, 255, 255, 255], false),
            2,
            &BOARD_BUTTONS,
        ),
        with_buttons(window_picture(2, 16, [0, 0, 0, 0], false), 2, &moved),
    );
    assert!(
        matches!(&pair.warnings[..], [Warning::Region(_), ..]),
        "{:?}",
        pair.warnings
    );
}

#[test]
fn a_missing_window_button_marks_the_area() {
    let pair = compare_window(
        "mac.welcome.a",
        with_buttons(
            window_picture(2, 16, [255, 255, 255, 255], false),
            2,
            &BOARD_BUTTONS,
        ),
        with_buttons(
            window_picture(2, 16, [0, 0, 0, 0], false),
            2,
            &SHOT_BUTTONS[..2],
        ),
    );
    assert!(
        matches!(&pair.warnings[..], [Warning::Region(_), ..]),
        "{:?}",
        pair.warnings
    );
}

#[test]
fn a_difference_beside_the_window_buttons_still_marks_its_region() {
    let mut shot = with_buttons(window_picture(2, 16, [0, 0, 0, 0], false), 2, &SHOT_BUTTONS);
    paint_disc(&mut shot, 2, (56.0, 30.0), 5.0, [255, 255, 255]);
    let pair = compare_window(
        "mac.welcome.a",
        with_buttons(
            window_picture(2, 16, [255, 255, 255, 255], false),
            2,
            &BOARD_BUTTONS,
        ),
        shot,
    );
    assert!(
        matches!(&pair.warnings[..], [Warning::Region(_)]),
        "{:?}",
        pair.warnings
    );
}

/// Where a 10 pt button's middle sits, in points, and its colour.
type Button = (f64, f64, [u8; 3]);
const BOARD_BUTTONS: [Button; 3] = [
    (17.0, 20.0, [244, 83, 72]),
    (31.0, 20.0, [253, 186, 1]),
    (45.0, 20.0, [0, 189, 0]),
];
/// The system's buttons: the same places, in colours a level or a few off.
const SHOT_BUTTONS: [Button; 3] = [
    (17.0, 20.0, [244, 82, 72]),
    (31.0, 20.0, [252, 182, 0]),
    (45.0, 20.0, [0, 188, 0]),
];

fn with_buttons(mut picture: Picture, scale: u32, buttons: &[Button]) -> Picture {
    for (x, y, colour) in buttons {
        paint_disc(&mut picture, scale, (*x, *y), 5.0, *colour);
    }
    picture
}

fn paint_disc(picture: &mut Picture, scale: u32, middle: (f64, f64), radius: f64, colour: [u8; 3]) {
    let scale = f64::from(scale);
    for y in 0..picture.height {
        for x in 0..picture.width {
            let (px, py) = ((f64::from(x) + 0.5) / scale, (f64::from(y) + 0.5) / scale);
            if (px - middle.0).hypot(py - middle.1) <= radius {
                let at = (y * picture.width + x) as usize * 4;
                picture.pixels[at..at + 3].copy_from_slice(&colour);
            }
        }
    }
}

#[test]
fn a_run_records_the_elements_as_the_comparison_read_them() {
    use crate::compare::normalize::tests::element;
    use drawing::element_list::Role;

    let scene = name("android.welcome.a");
    let list = |elements| ElementList {
        board: scene.to_string(),
        platform: scene.platform(),
        size: drawing::element_list::Size {
            width: 64.0,
            height: 64.0,
        },
        scale: 1.0,
        elements,
        slots: Vec::new(),
        unshot: Vec::new(),
        animated: Vec::new(),
        pictures: Vec::new(),
        window: None,
        states_selection: false,
        clips: Vec::new(),
        materials: Vec::new(),
    };
    let pair = compare_pair(
        &scene,
        Drawn {
            board: Board {
                list: list(vec![
                    element(Role::Field, Some("Name"), None),
                    element(Role::Text, Some("Required"), None),
                ]),
                png: PathBuf::new(),
                hash: String::new(),
            },
            picture: window_picture(1, 0, [0, 0, 0, 0], false),
        },
        &Shot {
            list: list(vec![element(Role::Field, Some("Name Required"), None)]),
            picture: window_picture(1, 0, [0, 0, 0, 0], false),
        },
        PathBuf::new(),
        &Default::default(),
    );
    let [_, _, (_, seen), _] = crate::findings_file::rechecked("v1", &[pair], Vec::new());
    let field = serde_json::json!([{"role": "field", "words": "Name Required"}]);
    assert_eq!(
        seen["android.welcome.a"],
        serde_json::json!({"board": field, "shot": field})
    );
}

/// Compares a board whose window cuts its corners 16 pt with a shot.
fn compare_window(scene: &str, board: Picture, shot: Picture) -> Analysis {
    compare_window_cut(scene, 16.0, board, shot)
}

/// Compares a board whose window element cuts each corner `cut` pt straight
/// with a shot.
fn compare_window_cut(scene: &str, cut: f64, board: Picture, shot: Picture) -> Analysis {
    compare_with_window(scene, Some(cut), board, shot)
}

/// Compares a board whose list holds a window with the corner cut `cut` (none
/// when no one read the window) with a shot.
fn compare_with_window(scene: &str, cut: Option<f64>, board: Picture, shot: Picture) -> Analysis {
    let scene = name(scene);
    let size = drawing::element_list::Size {
        width: 64.0,
        height: 64.0,
    };
    let list = |width, window| ElementList {
        board: scene.to_string(),
        platform: scene.platform(),
        size,
        scale: f64::from(width) / size.width,
        elements: Vec::new(),
        slots: Vec::new(),
        unshot: Vec::new(),
        animated: Vec::new(),
        pictures: Vec::new(),
        window,
        states_selection: false,
        clips: Vec::new(),
        materials: Vec::new(),
    };
    let window = cut.map(|radius| drawing::element_list::WindowShape {
        frame: drawing::element_list::Bounds {
            x: 0.0,
            y: 0.0,
            width: size.width,
            height: size.height,
        },
        radius,
        exponent: 1.0,
    });
    analyze(
        &scene,
        &list(board.width, window),
        &board,
        &Shot {
            list: list(shot.width, None),
            picture: shot,
        },
    )
}

#[test]
fn a_window_rim_drawn_in_another_colour_marks_no_region() {
    // mac.import.lightbox: the board draws the window's 1 pt rim in
    // (29, 29, 30) and the shot in (7, 7, 9); the system draws the rim.
    let rimmed = |outside: [u8; 4], rim: [u8; 4]| {
        let mut picture = window_picture(2, 16, outside, false);
        let width = picture.width;
        for y in 0..width {
            for x in 0..width {
                let inside = x.min(width - 1 - x) + y.min(width - 1 - y) >= 32;
                let edge = x < 2 || y < 2 || x >= width - 2 || y >= width - 2;
                if inside && edge {
                    let at = ((y * width + x) * 4) as usize;
                    picture.pixels[at..at + 4].copy_from_slice(&rim);
                }
            }
        }
        picture
    };
    let pair = compare_window(
        "mac.welcome.a",
        rimmed([34, 34, 48, 255], [80, 80, 86, 255]),
        rimmed([0, 0, 0, 0], [40, 40, 40, 255]),
    );
    assert!(pair.warnings.is_empty(), "{:?}", pair.warnings);
}

/// A flat 64 pt picture with four diagonal cuts and an optional white mark.
fn window_picture(scale: u32, cut: u32, outside: [u8; 4], mark: bool) -> Picture {
    let width = 64 * scale;
    let mut pixels = Vec::new();
    for y in 0..width {
        for x in 0..width {
            let corner_x = x.min(width - 1 - x);
            let corner_y = y.min(width - 1 - y);
            pixels.extend(if corner_x + corner_y < cut * scale {
                outside
            } else if mark
                && (9 * scale..15 * scale).contains(&x)
                && (9 * scale..15 * scale).contains(&y)
            {
                [255, 255, 255, 255]
            } else {
                [40, 40, 40, 255]
            });
        }
    }
    Picture {
        width,
        height: width,
        pixels,
    }
}

fn outcome(checked: Vec<Checked>) -> Outcome {
    Outcome {
        runtime: String::new(),
        checked,
        problems: Vec::new(),
        lists: Lists::default(),
        not_taken: Vec::new(),
        failed: Vec::new(),
        components: crate::component_files::Listing::default(),
    }
}

#[test]
fn a_run_passes_without_findings_or_problems() {
    let mut outcome = outcome(Vec::new());
    outcome.components = crate::component_files::Listing {
        components: Vec::new(),
        strays: vec![crate::component_files::Stray {
            file: "app/Shots/Components/MacGone.swift".into(),
            platform: drawing::names::Platform::Mac,
            why: "no preview".to_string(),
        }],
        unnamed: Vec::new(),
        design_only: 0,
        design_only_rows: 0,
    };
    assert!(
        outcome.passed(),
        "a capture file with no preview fails nothing"
    );
    outcome.problems.push(Problem {
        name: "x".into(),
        sentence: "s".into(),
    });
    assert!(!outcome.passed());
}

/// A pair with one finding, standing <against> the before run.
fn pair_with_finding(against: Option<Against>) -> Checked {
    let finding = Finding::Missing(crate::compare::normalize::Entry {
        index: 0,
        folded: Vec::new(),
        kind: drawing::element_list::Role::Text,
        words: "x".into(),
        value: String::new(),
        enabled: None,
        selected: false,
        focused: None,
        selection: None,
    });
    let list = drawing::element_list::ElementList::parse(crate::shots::tests::LIST).unwrap();
    Checked {
        name: name("mac.welcome.a"),
        board: Board {
            list: list.clone(),
            png: PathBuf::new(),
            hash: String::new(),
        },
        shot: list,
        shot_png: PathBuf::new(),
        analysis: crate::verify::Analysis {
            seen: crate::shots::tests::list_seen(),
            pairs: Vec::new(),
            findings: vec![finding],
            warnings: Vec::new(),
            unread_glass: Vec::new(),
        },
        against,
        failing: Default::default(),
    }
}

#[test]
fn a_pair_with_a_finding_fails_a_run_with_no_before_run() {
    let outcome = outcome(vec![pair_with_finding(None)]);
    assert!(!outcome.passed());
    assert_eq!(outcome.failing().count(), 1);
}

#[test]
fn a_worse_pair_with_a_finding_fails_the_run() {
    let outcome = outcome(vec![pair_with_finding(Some(worse_by_finding()))]);
    assert!(!outcome.passed());
    assert_eq!(outcome.failing().count(), 1);
}

#[test]
fn a_pair_the_base_did_not_check_lists_its_findings_and_fails_nothing() {
    let outcome = outcome(vec![pair_with_finding(Some(Against::New))]);
    assert!(
        outcome.passed(),
        "a scene with no run to compare with shows its findings for the first time"
    );
    assert_eq!(outcome.failing().count(), 0);
    assert_eq!(outcome.listed().count(), 1);
}

#[test]
fn a_pair_the_branch_adds_with_a_finding_fails_the_run() {
    let outcome = outcome(vec![pair_with_finding(Some(Against::Added))]);
    assert!(!outcome.passed());
    assert_eq!(outcome.failing_scenes(), ["mac.welcome.a"]);
}

#[test]
fn a_pair_the_branch_adds_fails_on_a_warning_of_a_failing_kind() {
    let mut pair = pair_with_finding(Some(Against::Added));
    pair.analysis.findings.clear();
    pair.analysis.warnings = vec![Warning::WindowCorners];
    pair.failing = std::collections::BTreeSet::from([WarningKind::WindowCorners]);
    assert!(!outcome(vec![pair]).passed());
}

#[test]
fn a_pair_the_branch_adds_lists_its_other_warnings_and_fails_nothing() {
    let mut pair = pair_with_finding(Some(Against::Added));
    pair.analysis.findings.clear();
    pair.analysis.warnings = vec![Warning::WindowCorners];
    assert!(outcome(vec![pair]).passed());
}

#[test]
fn a_new_pair_still_fails_the_run_when_a_shot_has_no_board_or_a_capture_failed() {
    let mut without_board = outcome(vec![pair_with_finding(Some(Against::New))]);
    without_board.problems.push(Problem {
        name: "mac.new.scene".to_string(),
        sentence: "its shot has no board".to_string(),
    });
    assert!(!without_board.passed());
    let mut failed = outcome(vec![pair_with_finding(Some(Against::New))]);
    failed.failed.push(Failed {
        name: name("mac.new.scene"),
        why: "the capture wrote no picture".to_string(),
    });
    assert!(!failed.passed());
}

#[test]
fn a_pair_that_holds_only_the_before_runs_findings_is_only_listed() {
    let outcome = outcome(vec![pair_with_finding(Some(Against::Held {
        old_board: false,
    }))]);
    assert!(outcome.passed());
    assert_eq!(outcome.listed().count(), 1);
}

#[test]
fn a_new_pair_without_findings_passes() {
    let mut pair = pair_with_finding(Some(Against::New));
    pair.analysis.findings.clear();
    assert!(outcome(vec![pair]).passed());
}

#[test]
fn a_pair_the_base_never_rendered_lists_its_findings_and_fails_nothing() {
    let mut without = pair_with_finding(Some(unrendered()));
    without.analysis.findings.clear();
    let outcome = outcome(vec![pair_with_finding(Some(unrendered())), without]);
    assert!(outcome.passed());
    assert_eq!(outcome.failing().count(), 0);
    assert_eq!(outcome.listed().count(), 1);
    assert_eq!(outcome.unrendered().count(), 2);
}

#[test]
fn the_run_of_the_merge_base_lists_every_finding_and_fails_no_pair() {
    let outcome = outcome(vec![
        pair_with_finding(Some(Against::Base)),
        pair_with_finding(Some(Against::Base)),
    ]);
    assert!(
        outcome.passed(),
        "a run with no base fails no pair for lack of one"
    );
    assert_eq!(outcome.failing().count(), 0);
    assert_eq!(outcome.listed().count(), 2);
    assert_eq!(mark(Some(&Against::Base)), " (the merge base's own run)");
    let without = pair_with_finding(None);
    assert!(
        !outcome_of(without).passed(),
        "a run with no base and no --base fails each pair with a finding"
    );
}

fn outcome_of(pair: Checked) -> Outcome {
    outcome(vec![pair])
}

#[test]
fn a_problem_fails_a_run_whose_pairs_hold() {
    let mut outcome = outcome(vec![pair_with_finding(Some(Against::Held {
        old_board: false,
    }))]);
    outcome.problems.push(Problem {
        name: "x".into(),
        sentence: "s".into(),
    });
    assert!(!outcome.passed());
}

#[test]
fn a_line_names_how_its_pair_stands_against_the_base() {
    assert_eq!(mark(Some(&Against::New)), " (new against the base)");
    assert_eq!(mark(Some(&Against::Added)), " (added by the branch)");
    assert_eq!(mark(Some(&worse_by_finding())), " (worse than the base)");
    assert_eq!(mark(Some(&unrendered())), " (the base never rendered it)");
    assert_eq!(mark(Some(&Against::Held { old_board: false })), "");
    assert_eq!(mark(None), "");
}

fn worse_by_finding() -> Against {
    Against::Worse {
        findings: true,
        warnings: Vec::new(),
        old_board: false,
    }
}

fn unrendered() -> Against {
    Against::Unrendered {
        why: "the ios shots-capture command failed (exit status: 65)".to_string(),
    }
}

#[test]
fn a_pair_the_base_never_rendered_says_why_the_base_has_no_shot_of_it() {
    let pair = pair_with_finding(Some(unrendered()));
    assert_eq!(
        unrendered_line(&pair).as_deref(),
        Some(
            "mac.welcome.a: the base never rendered it: the ios shots-capture command failed (exit status: 65)"
        )
    );
    assert_eq!(
        unrendered_line(&pair_with_finding(Some(Against::New))),
        None
    );
}

#[test]
fn the_failing_scenes_are_the_pairs_that_fail_the_capture_failures_and_the_problems() {
    let mut run = outcome(vec![
        pair_with_finding(Some(worse_by_finding())),
        pair_with_finding(Some(Against::Held { old_board: false })),
    ]);
    run.checked[1].name = name("mac.held.scene");
    run.failed.push(Failed {
        name: name("mac.new.scene"),
        why: "the capture wrote no picture".to_string(),
    });
    run.problems.push(Problem {
        name: "mac.no.board".into(),
        sentence: "s".into(),
    });
    let worse = run.checked[0].name.to_string();
    let mut expected = vec![
        worse,
        "mac.new.scene".to_string(),
        "mac.no.board".to_string(),
    ];
    expected.sort();
    assert_eq!(run.failing_scenes(), expected);
    assert!(outcome(Vec::new()).failing_scenes().is_empty());
}

#[test]
fn a_pair_that_is_worse_by_a_warning_alone_fails_the_run() {
    let mut pair = pair_with_finding(Some(Against::Worse {
        findings: false,
        warnings: vec![0],
        old_board: false,
    }));
    pair.analysis.findings.clear();
    pair.analysis.warnings = vec![Warning::WindowCorners];
    let outcome = outcome(vec![pair]);
    assert!(!outcome.passed());
    assert_eq!(outcome.failing_scenes(), ["mac.welcome.a"]);
}

#[test]
fn a_new_warning_s_lines_name_its_scene_kind_sentence_and_base_and_how_to_call_it() {
    const CELL: drawing::element_list::Bounds = drawing::element_list::Bounds {
        x: 0.0,
        y: 0.0,
        width: 16.0,
        height: 16.0,
    };
    let mut pair = pair_with_finding(Some(Against::Worse {
        findings: false,
        warnings: vec![1],
        old_board: false,
    }));
    pair.analysis.warnings = vec![
        Warning::Region(Region {
            bounds: CELL,
            shot: CELL,
            moved: None,
            delta: 9.0,
            cells: vec![(0, 0)],
        }),
        Warning::WindowCorners,
    ];
    assert!(!pair.findings_fail(), "the base has the pair's finding");
    let lines = new_warning_lines(std::slice::from_ref(&pair), "0a1b2c3d4", "abc123def");
    assert_eq!(
        lines[0],
        format!(
            "FAIL mac.welcome.a: new warning (window-corners), which the run of the base 0a1b2c3d4 lacks: {}",
            Warning::WindowCorners.sentence()
        )
    );
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert!(
        lines[1].contains(
            "`builds shots warning-call <repo> abc123def <scene> <kind> real|noise --why TEXT`"
        ),
        "{}",
        lines[1]
    );
    pair.against = Some(Against::Held { old_board: false });
    assert!(new_warning_lines(&[pair], "0a1b2c3d4", "abc123def").is_empty());
}

/// A flat grey picture of 64 pt square, one pixel to the point, with white
/// blocks of 16 pt square at the grid cells <blocks>.
fn blocks_picture(blocks: &[(u32, u32)]) -> Picture {
    let pixels = (0..64 * 64)
        .flat_map(|at| {
            let cell = (at % 64 / 16, at / 64 / 16);
            if blocks.contains(&cell) {
                [255, 255, 255, 255]
            } else {
                [40, 40, 40, 255]
            }
        })
        .collect();
    Picture {
        width: 64,
        height: 64,
        pixels,
    }
}

const GREY: [u8; 4] = [40, 40, 40, 255];
const WHITE: [u8; 4] = [255, 255, 255, 255];

/// A picture of 64 pt square, one pixel to the point, in <background>, with
/// an 8 pt square in <mark> in the middle of each grid cell of <marks>: what a
/// text of `cells_list` draws there.
fn marks_picture(background: [u8; 4], mark: [u8; 4], marks: &[(u32, u32)]) -> Picture {
    let pixels = (0..64 * 64)
        .flat_map(|at| {
            let (x, y) = (at % 64, at / 64);
            let middle = |pixel: u32| (4..12).contains(&(pixel % 16));
            if marks.contains(&(x / 16, y / 16)) && middle(x) && middle(y) {
                mark
            } else {
                background
            }
        })
        .collect();
    Picture {
        width: 64,
        height: 64,
        pixels,
    }
}

/// The element list of a 64 pt square screen with a text at each grid cell of
/// <texts>.
fn cells_list(texts: &[(u32, u32)]) -> ElementList {
    let elements: Vec<serde_json::Value> = texts
        .iter()
        .map(|(column, row)| {
            serde_json::json!({"role": "text", "native": "AXStaticText", "label": "Caption",
                "value": null, "enabled": true, "selected": null, "parent": null,
                "bounds": {"x": column * 16 + 2, "y": row * 16 + 2, "width": 12, "height": 12}})
        })
        .collect();
    let mut list = ElementList::parse(crate::shots::tests::LIST).unwrap();
    list.size = drawing::element_list::Size {
        width: 64.0,
        height: 64.0,
    };
    list.scale = 1.0;
    list.elements = serde_json::from_value(elements.into()).unwrap();
    list.slots.clear();
    list.unshot.clear();
    list.window = None;
    list
}

#[test]
fn the_comparison_keeps_elements_with_area_inside_their_picture() {
    use crate::compare::normalize::tests::element;
    use drawing::element_list::Role;

    let mut play = element(Role::Button, Some("Play"), None);
    play.bounds.width = 0.0;
    play.bounds.height = 0.0;
    let mut above = element(Role::Text, Some("Glass Weather"), None);
    above.bounds.y = -19.3;
    above.bounds.height = 18.8;
    let mut visible = element(Role::Button, Some("Links"), None);
    visible.bounds.y = 60.0;
    let mut list = cells_list(&[]);
    list.elements = vec![play, above, visible];
    let shot = Shot {
        list,
        picture: blank().0,
    };
    // The board is shorter. Links still shows at the foot of the shot.
    let mut board = cells_list(&[]);
    board.size.height = 60.0;
    let picture = blank_picture(60);
    let result = analyze(&name("android.library.person"), &board, &picture, &shot);
    assert_eq!(
        result
            .findings
            .iter()
            .map(Finding::sentence)
            .collect::<Vec<_>>(),
        ["Shot has the button “Links”, which the board does not"]
    );
}

/// A picture of a 64 pt square screen and the grid cells of its texts.
type Screen<'a> = (Picture, &'a [(u32, u32)]);

/// A board with nothing on it.
fn blank() -> Screen<'static> {
    (blank_picture(64), &[])
}

fn blank_picture(height: u32) -> Picture {
    Picture {
        width: 64,
        height,
        pixels: GREY.repeat(64 * height as usize),
    }
}

/// The pair of the board <board>, whose hash is <hash>, and a shot of <shot>,
/// compared in <dir>, with its shot.
fn blocks_pair(dir: &std::path::Path, board: Screen, hash: &str, shot: Screen) -> (Checked, Shot) {
    std::fs::create_dir_all(dir).unwrap();
    let board_png = dir.join("board.png");
    write_png(&board_png, &board.0);
    let shot = Shot {
        list: cells_list(shot.1),
        picture: shot.0,
    };
    let pair = compare_pair(
        &name("mac.welcome.a"),
        Drawn {
            board: Board {
                list: cells_list(board.1),
                png: board_png,
                hash: hash.to_string(),
            },
            picture: board.0,
        },
        &shot,
        dir.join("shot.png"),
        &Default::default(),
    );
    (pair, shot)
}

fn write_png(path: &std::path::Path, picture: &Picture) {
    image::save_buffer(
        path,
        &picture.pixels,
        picture.width,
        picture.height,
        image::ColorType::Rgba8,
    )
    .unwrap();
}

/// The report in <dir> of a base run that compared <base> with <board>.
fn base_report(dir: &std::path::Path, board: Screen, base: Screen) -> std::path::PathBuf {
    let (base_pair, base_shot) = blocks_pair(&dir.join("base"), board, "board", base);
    let report = dir.join("report");
    std::fs::create_dir_all(report.join("img")).unwrap();
    write_png(
        &report.join(crate::report::shot_picture("mac.welcome.a")),
        &base_shot.picture,
    );
    std::fs::write(
        report.join(crate::report::shot_list("mac.welcome.a")),
        serde_json::to_string(&base_shot.list).unwrap(),
    )
    .unwrap();
    std::fs::write(
        report.join(crate::findings_file::FILE),
        crate::findings_file::text(
            "v1",
            "c1",
            "abc",
            &[base_pair],
            &[],
            &Listing::default(),
            Default::default(),
        ),
    )
    .unwrap();
    report
}

/// The branch's pair of <now> with the board <board>, whose hash is <hash>,
/// judged against the base run whose report is <report>.
fn judged(
    dir: &std::path::Path,
    report: &std::path::Path,
    board: Screen,
    hash: &str,
    now: Screen,
) -> Checked {
    let before = Before::load(&report.join(crate::findings_file::FILE), "v1").unwrap();
    let (mut pair, shot) = blocks_pair(&dir.join("branch"), board, hash, now);
    write_png(&pair.shot_png, &shot.picture);
    pair.against = Some(against(&before, &pair).unwrap());
    pair
}

/// Where the branch's pair of <now> stands against the report of a base run
/// of <base>, both with a board that has nothing on it.
fn blocks_against(base: Screen, now: Screen) -> (Checked, Against) {
    let dir = tempfile::tempdir().unwrap();
    let report = base_report(dir.path(), blank(), base);
    let pair = judged(dir.path(), &report, blank(), "board", now);
    let against = pair.against.clone().unwrap();
    (pair, against)
}

fn regions_of(pair: &Checked) -> usize {
    pair.analysis
        .warnings
        .iter()
        .filter(|w| matches!(w, Warning::Region(_)))
        .count()
}

/// Whether a region warning of the pair is new.
fn a_region_is_new(pair: &mut Checked, against: Against) -> bool {
    pair.against = Some(against);
    pair.new_warnings().any(|w| matches!(w, Warning::Region(_)))
}

#[test]
fn a_cached_region_at_the_board_edge_has_no_pixels() {
    let dir = tempfile::tempdir().unwrap();
    let marked: Screen = (blocks_picture(&[(3, 3)]), &[]);
    let (mut pair, _) = blocks_pair(dir.path(), blank(), "board", marked);
    let Warning::Region(Region { cells, .. }) = &mut pair.analysis.warnings[0] else {
        panic!("expected a marked region");
    };
    cells[0] = (4, 3);
    let error = pair
        .analysis
        .validate(&pair.name, &pair.board.list, &pair.board.png, &pair.shot)
        .unwrap_err();
    assert!(error.contains("outside its board"), "{error}");
}

#[test]
fn a_region_whose_outline_grows_over_pixels_that_did_not_change_is_held() {
    // The base's text leaves the second block out of its region, so the
    // region of a branch without the text reaches farther.
    let both = || blocks_picture(&[(1, 1), (2, 1)]);
    let (mut pair, against) = blocks_against((both(), &[(2, 1)]), (both(), &[]));
    assert_eq!(regions_of(&pair), 1);
    assert!(!a_region_is_new(&mut pair, against));
}

#[test]
fn a_region_whose_shot_moved_by_one_pixel_is_held() {
    // The difference from the board is the base's, one pixel to the right.
    let mut moved = blocks_picture(&[(1, 1)]);
    for row in moved.pixels.chunks_mut(64 * 4) {
        row.rotate_right(4);
    }
    let (mut pair, against) = blocks_against((blocks_picture(&[(1, 1)]), &[]), (moved, &[]));
    assert_eq!(regions_of(&pair), 1);
    assert!(!a_region_is_new(&mut pair, against));
}

#[test]
fn a_region_with_pixels_that_differ_where_the_base_s_shot_matched_the_board_is_new() {
    let (mut pair, against) = blocks_against(
        (blocks_picture(&[(1, 1)]), &[]),
        (blocks_picture(&[(1, 1), (2, 1)]), &[]),
    );
    assert!(a_region_is_new(&mut pair, against));
    // Inside the outline of a base region too: the base's blocks ring the
    // one the branch adds.
    let ring = [(0, 0), (1, 0), (2, 0), (0, 1), (0, 2), (1, 2), (2, 2)];
    let mut filled = ring.to_vec();
    filled.push((1, 1));
    let (mut pair, against) =
        blocks_against((blocks_picture(&ring), &[]), (blocks_picture(&filled), &[]));
    assert!(a_region_is_new(&mut pair, against));
}

/// A redrawn board, which has a block and a text that the blank board lacks.
fn redrawn() -> Screen<'static> {
    (blocks_picture(&[(1, 1)]), &[(3, 3)])
}

#[test]
fn a_difference_the_base_s_shot_has_against_the_redrawn_board_too_is_held() {
    let dir = tempfile::tempdir().unwrap();
    let report = base_report(dir.path(), blank(), blank());
    let pair = judged(dir.path(), &report, redrawn(), "redrawn", blank());
    assert!(!pair.analysis.findings.is_empty());
    assert_eq!(regions_of(&pair), 1);
    assert_eq!(pair.against, Some(Against::Held { old_board: false }));
}

#[test]
fn a_difference_only_the_branch_s_shot_has_against_the_redrawn_board_fails() {
    let dir = tempfile::tempdir().unwrap();
    let report = base_report(dir.path(), blank(), redrawn());
    let mut pair = judged(dir.path(), &report, redrawn(), "redrawn", blank());
    assert!(pair.findings_fail());
    let against = pair.against.clone().unwrap();
    assert!(a_region_is_new(&mut pair, against));
}

#[test]
fn a_redrawn_board_with_no_picture_of_the_base_s_shot_is_judged_by_the_base_s_findings() {
    let dir = tempfile::tempdir().unwrap();
    let report = base_report(dir.path(), blank(), blank());
    std::fs::remove_file(report.join(crate::report::shot_picture("mac.welcome.a"))).unwrap();
    let mut pair = judged(dir.path(), &report, redrawn(), "redrawn", blank());
    // The base found no area on the old board, so the area is new, though
    // its shot has it against the redrawn board too.
    let against = pair.against.clone().unwrap();
    assert!(a_region_is_new(&mut pair, against));
    assert_eq!(
        old_board_line(&pair).unwrap(),
        "mac.welcome.a: the branch changes its board and the base's run keeps no picture of its shot, so it is compared with what the base found on the old board"
    );
}

#[test]
fn pixels_that_stayed_in_place_are_held_when_the_texts_around_them_moved() {
    // The base's texts sit one cell below the board's and the branch's do
    // not, while the block stays where it was.
    let board = || (blank().0, &[(0, 0), (0, 1)][..]);
    let block = || blocks_picture(&[(2, 1)]);
    let dir = tempfile::tempdir().unwrap();
    let report = base_report(dir.path(), board(), (block(), &[(0, 1), (0, 2)]));
    let mut pair = judged(
        dir.path(),
        &report,
        board(),
        "board",
        (block(), &[(0, 0), (0, 1)]),
    );
    assert_eq!(regions_of(&pair), 1);
    let against = pair.against.clone().unwrap();
    assert!(!a_region_is_new(&mut pair, against));
}

/// Whether a moved element of the branch's pair is new: a board with three
/// texts, a base that has each of them one cell low, and a branch whose
/// first two texts are where the board has them and whose third is at
/// <third>. The third text draws its mark in its cell on the board, at (2, 2)
/// in the base, and at <mark> in the branch. The result is whether the
/// branch's pair has a moved element, and whether one is new.
fn a_move_is_new(third: (u32, u32), mark: (u32, u32)) -> (bool, bool) {
    let board = || {
        (
            marks_picture(GREY, WHITE, &[(2, 1)]),
            &[(0, 0), (0, 1), (2, 1)][..],
        )
    };
    let dir = tempfile::tempdir().unwrap();
    let report = base_report(
        dir.path(),
        board(),
        (
            marks_picture(GREY, WHITE, &[(2, 2)]),
            &[(0, 1), (0, 2), (2, 2)],
        ),
    );
    let shot = [(0, 0), (0, 1), third];
    let pair = judged(
        dir.path(),
        &report,
        board(),
        "board",
        (marks_picture(GREY, WHITE, &[mark]), &shot),
    );
    let moved = |w: &Warning| matches!(w, Warning::Moved { .. });
    (
        pair.analysis.warnings.iter().any(moved),
        pair.new_warnings().any(moved),
    )
}

#[test]
fn an_element_that_stayed_in_the_window_has_no_new_move_when_the_others_moved_back() {
    assert_eq!(a_move_is_new((2, 2), (2, 2)), (true, false));
}

#[test]
fn an_element_that_moved_in_the_window_away_from_the_board_has_a_new_move() {
    assert_eq!(a_move_is_new((2, 3), (2, 3)), (true, true));
}

#[test]
fn an_element_whose_box_moved_off_its_unchanged_drawing_has_no_new_move() {
    // The element's box moves and its mark stays, as for one under a sheet:
    // its new box draws nothing.
    assert!(!a_move_is_new((2, 3), (2, 2)).1);
}

/// The warnings of a screen with three texts, whose shot draws in grey on
/// white what the board draws in white on grey and has the third text a cell
/// lower, with the system's material in <materials>.
fn warnings_with_material(materials: Vec<drawing::element_list::Bounds>) -> Vec<Warning> {
    let (board, shot) = ([(0, 0), (0, 1), (2, 1)], [(0, 0), (0, 1), (2, 2)]);
    let mut list = cells_list(&shot);
    list.materials = materials;
    let shot = Shot {
        list,
        picture: marks_picture(WHITE, GREY, &shot),
    };
    compare_pair(
        &name("ios.welcome.a"),
        Drawn {
            board: Board {
                list: cells_list(&board),
                png: "board.png".into(),
                hash: "board".to_string(),
            },
            picture: marks_picture(GREY, WHITE, &board),
        },
        &shot,
        "shot.png".into(),
        &Default::default(),
    )
    .analysis
    .warnings
}

#[test]
fn no_colour_or_area_inside_the_system_s_material_warns_and_a_moved_row_still_does() {
    let colours_or_areas = |warnings: &[Warning]| {
        warnings
            .iter()
            .filter(|w| !matches!(w, Warning::Moved { .. }))
            .count()
    };
    let without = warnings_with_material(Vec::new());
    assert!(colours_or_areas(&without) > 0);
    let within = warnings_with_material(vec![drawing::element_list::Bounds {
        x: 0.0,
        y: 0.0,
        width: 64.0,
        height: 64.0,
    }]);
    assert_eq!(colours_or_areas(&within), 0, "{within:?}");
    assert!(within.iter().any(|w| matches!(w, Warning::Moved { .. })));
}

#[test]
fn gpui_capture_compares_the_window_corners() {
    let pair = compare_window(
        "gpui.component.window.window",
        window_picture(2, 16, [255, 255, 255, 255], false),
        window_picture(2, 24, [0, 0, 0, 0], false),
    );
    assert_eq!(pair.warnings, [Warning::WindowCorners]);
}

#[test]
fn gpui_capture_reports_a_square_corner_on_a_rounded_window() {
    let pair = compare_window(
        "gpui.component.window.window",
        window_picture(2, 16, [255, 255, 255, 255], false),
        window_picture(2, 0, [0, 0, 0, 0], false),
    );
    assert!(pair.warnings.contains(&Warning::WindowCorners));
}

#[test]
fn gpui_capture_compares_an_inset_window_on_an_opaque_background() {
    let scene = name("gpui.component.window.window");
    let mut list = cells_list(&[]);
    list.board = scene.to_string();
    list.platform = scene.platform();
    let picture = window_picture(1, 0, [40, 40, 40, 255], false);
    let shot = Shot {
        list: list.clone(),
        picture,
    };
    list.window = Some(drawing::element_list::WindowShape {
        frame: drawing::element_list::Bounds {
            x: 4.0,
            y: 4.0,
            width: 56.0,
            height: 56.0,
        },
        radius: 8.0,
        exponent: 2.0,
    });
    let pair = analyze(&scene, &list, &shot.picture, &shot);
    assert!(pair.warnings.is_empty(), "{:?}", pair.warnings);
}

/// The sentences of the warnings of a 1000 by 420 pt pair at 2 pixels to the
/// point, after the recorded pair of gpui.component.import-window: the board
/// states stand-ins <board> pt wide and the shot <shot>, the app draws its
/// divider at x 420, and the board draws it when <drawn>.
fn stand_in_warnings(board: &[f64], shot: &[f64], drawn: bool) -> Vec<String> {
    let list = |widths: &[f64]| {
        let mut list = ElementList::parse(crate::shots::tests::LIST).unwrap();
        list.size = drawing::element_list::Size {
            width: 1000.0,
            height: 420.0,
        };
        list.scale = 2.0;
        list.elements = Vec::new();
        list.window = None;
        list.slots = widths
            .iter()
            .map(|&width| at(0.0, 0.0, width, 420.0))
            .collect();
        list
    };
    let picture = |divider: bool| {
        let mut shapes = vec![(at(0.0, 0.0, 1000.0, 420.0), [0x22, 0x22, 0x30])];
        if divider {
            shapes.push((at(420.0, 0.0, 1.0, 420.0), [0x39, 0x39, 0x45]));
        }
        painted(1000.0, 420.0, 2.0, &shapes)
    };
    let shot = Shot {
        list: list(shot),
        picture: picture(true),
    };
    analyze(&name("mac.welcome.a"), &list(board), &picture(drawn), &shot)
        .warnings
        .iter()
        .map(Warning::sentence)
        .collect()
}

#[test]
fn a_slot_wider_than_the_apps_warns() {
    assert_eq!(
        stand_in_warnings(&[421.0], &[420.0], false),
        ["The shot's stand-in at (0, 0) has its right edge 1 pt left of the board's"]
    );
}

#[test]
fn a_slot_two_thirds_of_a_point_off_does_not_warn() {
    let found = stand_in_warnings(&[420.0], &[420.67], true);
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn a_slot_the_shot_does_not_state_is_left_out_on_both_sides() {
    let found = stand_in_warnings(&[421.0], &[], false);
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn a_slot_the_board_lacks_is_compared() {
    let found = stand_in_warnings(&[], &[421.0], false);
    assert_eq!(
        found,
        ["The pictures differ in the area 16 pt wide and 416 pt high at (416, 0)"]
    );
}

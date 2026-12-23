use super::*;
use crate::compare::normalize::{Entry, enabled_state};
use crate::compare::regions::Region;
use crate::compare::{Aspect, Finding, Part, Warning};
use crate::component_files::{Component, Listing, Place, Row};
use crate::shots::tests::LIST;
use crate::verify::Checked;
use drawing::element_list::{Bounds, ElementList, Role};
use drawing::names::Apps;
use drawing::names::{App, Name, Platform};

/// The checker version the tests write and read files of.
const VERSION: &str = "v1";
/// The capture version the tests write files under.
const CAPTURE: &str = "c1";

fn entry(words: &str, kind: Role) -> Entry {
    Entry {
        index: 2,
        folded: Vec::new(),
        kind,
        words: words.to_string(),
        value: String::new(),
        enabled: enabled_state(kind, true),
        selected: false,
        focused: None,
        selection: None,
    }
}

/// A checked pair whose board draws its element 2 with the component MacRow.
fn checked(name: &str, findings: Vec<Finding>, warnings: Vec<Warning>) -> Checked {
    let mut board = ElementList::parse(LIST).unwrap();
    board.elements[2].component = Some("MacRow".to_string());
    Checked {
        name: Name::parse(name, &Apps::default()).unwrap(),
        analysis: crate::verify::Analysis {
            seen: crate::shots::tests::list_seen(),
            pairs: Vec::new(),
            findings,
            warnings,
            unread_glass: Vec::new(),
        },
        against: None,
        failing: Default::default(),
        board: crate::verify::Board {
            list: board,
            png: "board.png".into(),
            hash: format!("hash-of-{name}"),
        },
        shot: ElementList::parse(LIST).unwrap(),
        shot_png: "shot.png".into(),
    }
}

#[test]
fn each_finding_and_warning_is_a_record_with_its_kind_component_element_and_numbers() {
    let mut on = entry("Sync", Role::Toggle);
    on.value = "on".to_string();
    let mut off = on.clone();
    off.value = "off".to_string();
    let checked = vec![
        checked(
            "mac.welcome.a",
            vec![
                Finding::Missing(entry("Set up", Role::Button)),
                Finding::RoleDiffers {
                    board: entry("Done", Role::Text),
                    shot: entry("Done", Role::Button),
                },
                Finding::StateDiffers {
                    board: on,
                    shot: off,
                    aspect: Aspect::Value,
                },
            ],
            vec![Warning::Colour {
                entry: entry("", Role::Image),
                part: Part::Background,
                board: [0x22, 0x22, 0x30],
                shot: [0x1E, 0x1E, 0x1E],
                delta: 4.25,
            }],
        ),
        checked(
            "mac.welcome.b",
            Vec::new(),
            vec![
                Warning::Moved {
                    entry: entry("Library", Role::Text),
                    dx: 40.08,
                    dy: 0.0,
                },
                Warning::Region(Region {
                    bounds: Bounds {
                        x: 16.0,
                        y: 32.0,
                        width: 80.0,
                        height: 16.0,
                    },
                    shot: Bounds {
                        x: 16.0,
                        y: 32.0,
                        width: 80.0,
                        height: 16.0,
                    },
                    moved: None,
                    delta: 9.0,
                    cells: (1..6).map(|column| (column, 2)).collect(),
                }),
                Warning::WindowCorners,
            ],
        ),
    ];
    let json: serde_json::Value = serde_json::from_str(&text(
        VERSION,
        CAPTURE,
        "abc123",
        &checked,
        &[],
        &Listing::default(),
        Verdict::default(),
    ))
    .unwrap();
    // The elements of the checked() pairs' board and shot, which are alike.
    let seen_elements = serde_json::json!([
        {"role": "text", "words": "Enter code"},
        {"role": "field", "words": "Restore code or invite"},
        {"role": "button", "words": "Continue"},
    ]);
    let seen = serde_json::json!({"board": seen_elements, "shot": seen_elements});
    let expected = serde_json::json!({
        "version": VERSION,
        "capture_version": CAPTURE,
        "commit": "abc123",
        "scenes": ["mac.welcome.a", "mac.welcome.b"],
        "boards": {"mac.welcome.a": "hash-of-mac.welcome.a", "mac.welcome.b": "hash-of-mac.welcome.b"},
        "failed": [],
        "problems": 0,
        "failing": [],
        "seen": {
            "mac.welcome.a": seen,
            "mac.welcome.b": seen,
        },
        "sizes": {
            "mac.welcome.a": {"board": checked[0].board.list.size, "shot": checked[0].shot.size},
            "mac.welcome.b": {"board": checked[1].board.list.size, "shot": checked[1].shot.size},
        },
        "components": [],
        "findings": [
            {"scene": "mac.welcome.a", "level": "finding", "kind": "missing", "component": "MacRow",
             "element": {"role": "button", "words": "Set up"},
             "sentence": "Shot is missing the button “Set up”"},
            {"scene": "mac.welcome.a", "level": "finding", "kind": "role-differs", "component": "MacRow",
             "element": {"role": "text", "words": "Done"}, "shot_role": "button",
             "sentence": "“Done” is a text on the board and a button in the shot"},
            {"scene": "mac.welcome.a", "level": "finding", "kind": "state-differs", "component": "MacRow",
             "element": {"role": "toggle", "words": "Sync"}, "aspect": "value",
             "board": "on", "shot": "off",
             "sentence": "The toggle “Sync” has the value “on” on the board and “off” in the shot"},
            {"scene": "mac.welcome.a", "level": "warning", "kind": "colour", "component": "MacRow",
             "element": {"role": "image", "words": ""}, "part": "background",
             "board": "#222230", "shot": "#1E1E1E", "delta": 4.25,
             "sentence": "The background of the unlabelled image is #222230 on the board and #1E1E1E in the shot"},
            {"scene": "mac.welcome.b", "level": "warning", "kind": "moved", "component": "MacRow",
             "element": {"role": "text", "words": "Library"}, "dx": 40.1, "dy": 0.0,
             "sentence": "“Library” moved 40.1 pt right in the shot"},
            {"scene": "mac.welcome.b", "level": "warning", "kind": "region",
             "x": 16.0, "y": 32.0, "width": 80.0, "height": 16.0, "delta": 9.0,
             "sentence": "The pictures differ in the area 80 pt wide and 16 pt high at (16, 32)"},
            {"scene": "mac.welcome.b", "level": "warning", "kind": "window-corners",
             "sentence": "The board and shot show different window corner shapes"},
        ],
    });
    assert_eq!(json, expected);
}

#[test]
fn a_region_s_move_is_its_record_s_dx_and_dy_and_reads_back() {
    let region = |moved| {
        crate::findings_file::What::from(&Warning::Region(Region {
            bounds: Bounds {
                x: 96.0,
                y: 80.0,
                width: 32.0,
                height: 16.0,
            },
            shot: Bounds {
                x: 96.0,
                y: 72.0,
                width: 32.0,
                height: 16.0,
            },
            moved,
            delta: 9.0,
            cells: vec![(6, 5), (7, 5)],
        }))
    };
    let moved = serde_json::to_value(region(Some((0.0, -8.04)))).unwrap();
    assert_eq!(
        (&moved["dx"], &moved["dy"]),
        (&serde_json::json!(0.0), &serde_json::json!(-8.0))
    );
    let unmoved = serde_json::to_value(region(None)).unwrap();
    assert!(unmoved.get("dx").is_none() && unmoved.get("dy").is_none());
    for record in [moved, unmoved] {
        let read: crate::findings_file::What = serde_json::from_value(record.clone()).unwrap();
        assert_eq!(serde_json::to_value(read).unwrap(), record);
    }
}

#[test]
fn a_spaces_record_gives_its_gap_s_fields_and_reads_back() {
    let record = serde_json::to_value(crate::findings_file::What::from(&Warning::Spaces {
        entry: entry("Mara  Quill", Role::Text),
        gap: crate::compare::spaces::Gap {
            after: "Mara".to_string(),
            board: 1,
            shot: 2,
        },
    }))
    .unwrap();
    assert_eq!(
        (&record["after"], &record["board"], &record["shot"]),
        (
            &serde_json::json!("Mara"),
            &serde_json::json!(1),
            &serde_json::json!(2)
        )
    );
    let read: crate::findings_file::What = serde_json::from_value(record.clone()).unwrap();
    assert_eq!(serde_json::to_value(read).unwrap(), record);
}

#[test]
fn the_file_is_written_beside_the_report() {
    let dir = tempfile::tempdir().unwrap();
    let checked = vec![checked(
        "mac.welcome.a",
        vec![Finding::Extra(entry("Beta", Role::Text))],
        Vec::new(),
    )];
    let outcome = Outcome {
        runtime: String::new(),
        checked,
        problems: Vec::new(),
        lists: Default::default(),
        not_taken: Vec::new(),
        failed: Vec::new(),
        components: Listing::default(),
    };
    write(dir.path(), VERSION, CAPTURE, "abc123", &outcome).unwrap();
    let json: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(dir.path().join(FILE)).unwrap()).unwrap();
    assert_eq!(json["findings"][0]["kind"], "extra");
    assert_eq!(
        json["findings"][0].get("component"),
        None,
        "an element only the shot has has no component"
    );
    assert_eq!(json["scenes"], serde_json::json!(["mac.welcome.a"]));
}

#[test]
fn a_later_run_compares_with_the_file_as_its_before_run() {
    let beta = Finding::Extra(entry("Beta", Role::Text));
    let checked = vec![checked(
        "mac.welcome.a",
        vec![beta.clone()],
        vec![Warning::WindowCorners],
    )];
    let before = crate::before::Before::parse(
        &text(
            VERSION,
            CAPTURE,
            "abc123",
            &checked,
            &[],
            &Listing::default(),
            Verdict::default(),
        ),
        "findings.json",
        VERSION,
    )
    .unwrap();
    assert_eq!(before.commit(), "abc123");
    let against = |findings: &[Finding]| {
        let whats: Vec<crate::findings_file::What> = findings
            .iter()
            .map(crate::findings_file::What::from)
            .collect();
        before.against("mac.welcome.a", &whats, &[], None)
    };
    assert_eq!(
        against(&[beta]),
        crate::before::Against::Held { old_board: false }
    );
    assert_eq!(
        against(&[Finding::Missing(entry("Continue", Role::Button))]),
        crate::before::Against::Worse {
            findings: true,
            warnings: Vec::new(),
            old_board: false,
        },
        "the base compared Continue and had no finding on it"
    );
    assert_eq!(
        against(&[Finding::Missing(entry("Set up", Role::Button))]),
        crate::before::Against::Held { old_board: false },
        "neither side of the base's pair held Set up, so its finding is a first observation"
    );
}

#[test]
fn the_file_names_each_component_s_preview_rows_by_their_shots_in_the_preview_s_order() {
    let row = |name: &str, place| Row {
        shot: Name::parse(name, &Apps::default()).unwrap(),
        place,
    };
    let listing = Listing {
        components: vec![Component {
            name: "MacCheckbox".to_string(),
            app: App::named_for(Platform::Mac),
            file: None,
            folders: vec!["baeShots".to_string()],
            rows: vec![
                row(
                    "mac.component.checkbox.on",
                    Place::Elsewhere("baeShots/Settings.swift".into()),
                ),
                row("mac.component.checkbox.off", Place::Nowhere),
            ],
        }],
        strays: Vec::new(),
        unnamed: Vec::new(),
        design_only: 0,
        design_only_rows: 0,
    };
    let json: serde_json::Value = serde_json::from_str(&text(
        VERSION,
        CAPTURE,
        "abc123",
        &[],
        &[],
        &listing,
        Verdict::default(),
    ))
    .unwrap();
    assert_eq!(
        json["components"],
        serde_json::json!([{
            "name": "MacCheckbox",
            "platform": "mac",
            "rows": ["mac.component.checkbox.on", "mac.component.checkbox.off"],
        }])
    );
}

#[test]
fn the_file_gives_each_pair_s_board_and_shot_sizes_in_points() {
    let mut pair = checked("mac.welcome.a", Vec::new(), Vec::new());
    pair.board.list.size.width = 110.5;
    pair.board.list.size.height = 16.0;
    pair.shot.size.width = 396.0;
    pair.shot.size.height = 40.0;
    let json: serde_json::Value = serde_json::from_str(&text(
        VERSION,
        CAPTURE,
        "abc123",
        &[pair],
        &[],
        &Listing::default(),
        Verdict::default(),
    ))
    .unwrap();
    assert_eq!(
        json["sizes"],
        serde_json::json!({"mac.welcome.a": {
            "board": {"width": 110.5, "height": 16.0},
            "shot": {"width": 396.0, "height": 40.0},
        }})
    );
}

#[test]
fn the_file_names_the_scenes_the_branch_adds_and_a_later_run_reads_it() {
    let mut added = checked("mac.welcome.a", Vec::new(), Vec::new());
    added.against = Some(crate::before::Against::Added);
    let checked = [added, checked("mac.welcome.b", Vec::new(), Vec::new())];
    let written = text(
        VERSION,
        CAPTURE,
        "abc123",
        &checked,
        &[],
        &Listing::default(),
        Verdict::default(),
    );
    let json: serde_json::Value = serde_json::from_str(&written).unwrap();
    assert_eq!(json["added"], serde_json::json!(["mac.welcome.a"]));
    crate::before::Before::parse(&written, "findings.json", VERSION).unwrap();
}

#[test]
fn a_pair_the_base_failed_to_capture_is_unrendered_against_it_and_one_it_never_selected_is_new() {
    let failed = vec![crate::capture::Failed {
        name: Name::parse("mac.welcome.crashed", &Apps::default()).unwrap(),
        why: "the capture crashed".to_string(),
    }];
    let before = crate::before::Before::parse(
        &text(
            VERSION,
            CAPTURE,
            "abc123",
            &[],
            &failed,
            &Listing::default(),
            Verdict::default(),
        ),
        "findings.json",
        VERSION,
    )
    .unwrap();
    let missing = [crate::findings_file::What::from(&Finding::Missing(entry(
        "Set up",
        Role::Button,
    )))];
    assert_eq!(
        before.against("mac.welcome.crashed", &missing, &[], None),
        crate::before::Against::Unrendered {
            why: "the capture crashed".to_string()
        }
    );
    assert_eq!(
        before.against("mac.welcome.added", &missing, &[], None),
        crate::before::Against::New
    );
}

/// A pair of the mac app with a moved and a resized warning, where moved
/// warnings fail the app's scenes.
fn moved_fails() -> Checked {
    let mut pair = checked(
        "mac.welcome.a",
        Vec::new(),
        vec![
            Warning::Resized {
                entry: entry("Library", Role::Text),
                dw: 4.0,
                dh: 0.0,
            },
            Warning::Moved {
                entry: entry("Library", Role::Text),
                dx: 40.0,
                dy: 0.0,
            },
        ],
    );
    pair.failing = [drawing::failing::WarningKind::Moved].into();
    pair
}

#[test]
fn a_warning_of_a_failing_kind_is_a_finding_that_fails_the_run() {
    let pair = moved_fails();
    assert!(pair.findings_fail());
    assert!(crate::verify::Outcome::gated(&pair));
    assert_eq!(pair.finding_sentences().len(), 1);
    assert_eq!(pair.plain_warnings().count(), 1);
    let records = records(&[pair]);
    let levels: Vec<_> = records
        .iter()
        .map(|record| (record.what.kind(), record.level))
        .collect();
    assert_eq!(
        levels,
        [
            ("moved".to_string(), Level::Finding),
            ("resized".to_string(), Level::Warning { new: false }),
        ]
    );
}

#[test]
fn a_failing_warning_the_base_has_too_is_listed_and_a_new_one_fails() {
    let text = text(
        VERSION,
        CAPTURE,
        "abc123",
        &[moved_fails()],
        &[],
        &Listing::default(),
        Verdict::default(),
    );
    let before = crate::before::Before::parse(&text, "findings.json", VERSION).unwrap();
    let mut pair = moved_fails();
    let warned: Vec<What> = pair.analysis.warnings.iter().map(What::from).collect();
    pair.against = Some(before.against("mac.welcome.a", &[], &warned, None));
    assert_eq!(
        pair.against,
        Some(crate::before::Against::Held { old_board: false }),
        "the base's record of the move is a finding, and still covers the warning"
    );
    assert!(!pair.findings_fail());
    pair.against = Some(crate::before::Against::Worse {
        findings: false,
        warnings: vec![1],
        old_board: false,
    });
    assert!(pair.findings_fail());
    assert_eq!(pair.new_warnings().count(), 0);
}

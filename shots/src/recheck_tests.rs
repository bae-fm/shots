use super::*;
use crate::CheckerVersions;
use crate::lists::Lists;
use crate::report::{Header, write};
use crate::shots::tests::{LIST, png};
use crate::shots::{Picture, Shot};
use crate::verify::Outcome;
use boards::app_build::Harnesses;
use drawing::names::Apps;
use std::sync::LazyLock;

const SCENE: &str = "mac.component.welcome.a";

/// The apps that the `shots-declared` lines of <text>, a `.shots` file,
/// declare.
fn declared_apps(text: &str) -> Harnesses {
    Harnesses::read(text, &Apps::read(text).unwrap()).unwrap()
}

/// A report that `write` made of one pair whose shot lacks the board's
/// button: the board is `LIST` and the shot's list has no "Continue".
fn report_of_a_pair_missing_a_button(dir: &Path) -> std::path::PathBuf {
    // Keep the generated files in memory. Each test can edit its own copy.
    static FILES: LazyLock<Vec<(String, Vec<u8>)>> = LazyLock::new(|| {
        let source = tempfile::tempdir().unwrap();
        let report = report_of_a_pair(source.path(), true);
        ReportInputs::pair_files(SCENE)
            .into_iter()
            .chain([FILE.to_owned()])
            .map(|file| {
                let bytes = std::fs::read(report.join(&file)).unwrap();
                (file, bytes)
            })
            .collect()
    });
    let report = dir.join("report");
    std::fs::create_dir_all(report.join("img")).unwrap();
    for (file, bytes) in FILES.iter() {
        std::fs::write(report.join(file), bytes).unwrap();
    }
    report
}

/// A report of one pair whose shot lacks the board's button when <missing>,
/// and is the board's own list otherwise.
fn report_of_a_pair(dir: &Path, missing: bool) -> std::path::PathBuf {
    report_of_a_shot_list(dir, |shot| {
        if missing {
            shot.elements.pop();
        }
    })
}

/// A report of one pair whose shot's list is the board's own after <change>,
/// which leaves a finding or a warning unless it changes nothing.
fn report_of_a_shot_list(dir: &Path, change: impl FnOnce(&mut ElementList)) -> std::path::PathBuf {
    let name = Name::parse(SCENE, &Apps::default()).unwrap();
    let pictures = dir.join("in");
    std::fs::create_dir_all(&pictures).unwrap();
    let mut board_list = ElementList::parse(LIST).unwrap();
    board_list.board = SCENE.to_owned();
    let mut shot_list = board_list.clone();
    change(&mut shot_list);
    let png = png(800, 380);
    std::fs::write(pictures.join("board.png"), &png).unwrap();
    std::fs::write(pictures.join("shot.png"), &png).unwrap();
    std::fs::write(
        pictures.join("board.json"),
        serde_json::to_vec(&board_list).unwrap(),
    )
    .unwrap();
    std::fs::write(
        pictures.join("shot.json"),
        serde_json::to_string(&shot_list).unwrap(),
    )
    .unwrap();
    let pair = verify::compare_pair(
        &name,
        Drawn {
            board: verify::Board {
                list: board_list,
                png: pictures.join("board.png"),
                hash: "b0a2".to_string(),
            },
            picture: Picture::decode(&png).unwrap(),
        },
        &Shot {
            list: shot_list,
            picture: Picture::decode(&png).unwrap(),
        },
        pictures.join("shot.png"),
        &Default::default(),
    );
    let outcome = Outcome {
        runtime: String::new(),
        checked: vec![pair],
        problems: Vec::new(),
        lists: Lists::default(),
        not_taken: Vec::new(),
        failed: Vec::new(),
        components: Default::default(),
    };
    let report = dir.join("report");
    write(
        &report,
        &outcome,
        &Header {
            capture_version: "capture".to_string(),
            version: "old".to_string(),
            commit: "abc123def".to_string(),
            base: None,
            runtime: String::new(),
            chrome: String::new(),
        },
    )
    .unwrap();
    report
}

fn records(text: &str) -> serde_json::Value {
    let file: serde_json::Value = serde_json::from_str(text).unwrap();
    file["findings"].clone()
}

/// The report in <report> compared again by the version "new", with no
/// warning kind failing.
fn again(report: &Path) -> Result<String, String> {
    findings_file(report, "new", &Default::default())
}

/// A base run compared again keeps what its file records of the pictures,
/// such as the commit and the board hashes, and takes this checker's
/// version, findings, elements read and failing scenes, so that a run can
/// compare with it beside the base's pictures.
#[test]
fn a_report_is_compared_again_to_the_findings_it_holds_under_the_new_version() {
    let dir = tempfile::tempdir().unwrap();
    let report = report_of_a_pair_missing_a_button(dir.path());
    let written = std::fs::read_to_string(report.join(FILE)).unwrap();
    let text = again(&report).unwrap();
    assert_eq!(records(&text), records(&written));
    assert_ne!(records(&text), serde_json::json!([]));
    let file: serde_json::Value = serde_json::from_str(&text).unwrap();
    let source: serde_json::Value = serde_json::from_str(&written).unwrap();
    assert_eq!(file["version"], "new");
    assert_eq!(
        file["failing"],
        serde_json::json!([SCENE]),
        "the pair with a finding fails the run, with no before run"
    );
    assert_eq!(
        file["capture_version"], "capture",
        "the pictures keep the capture version of the checker that made them"
    );
    assert_eq!(file["commit"], source["commit"]);
    assert_eq!(
        file["boards"],
        serde_json::json!({(SCENE): "b0a2"}),
        "the pictures keep the hash of the board they were drawn from"
    );
    let path = dir.path().join("rechecked.json");
    std::fs::write(&path, &text).unwrap();
    let before = crate::before::Before::load_with_pictures(&path, &report, "new").unwrap();
    assert_eq!(before.drawn(SCENE), Some(("b0a2", report.as_path())));
}

#[test]
fn a_pair_whose_files_load_has_no_problem() {
    let dir = tempfile::tempdir().unwrap();
    let report = report_of_a_pair_missing_a_button(dir.path());
    assert_eq!(ReportInputs::pair_problem(&report, SCENE).unwrap(), None);
}

/// The problem of the pair whose file <file> holds <bytes>.
fn problem_of_a_pair_with(file: &str, bytes: &[u8]) -> String {
    let dir = tempfile::tempdir().unwrap();
    let report = report_of_a_pair_missing_a_button(dir.path());
    std::fs::write(report.join(file), bytes).unwrap();
    ReportInputs::pair_problem(&report, SCENE)
        .unwrap()
        .expect("the pair does not load")
}

#[test]
fn a_truncated_picture_does_not_load() {
    let [_, shot, _, _] = ReportInputs::pair_files(SCENE);
    let whole = png(800, 380);
    let problem = problem_of_a_pair_with(&shot, &whole[..whole.len() / 2]);
    assert!(problem.contains(&shot), "{problem}");
}

#[test]
fn a_malformed_element_list_does_not_load() {
    let [_, _, board, _] = ReportInputs::pair_files(SCENE);
    let problem = problem_of_a_pair_with(&board, b"{");
    assert!(problem.contains(&board), "{problem}");
}

#[test]
fn a_missing_pair_file_is_named() {
    let dir = tempfile::tempdir().unwrap();
    let report = report_of_a_pair_missing_a_button(dir.path());
    let [board, ..] = ReportInputs::pair_files(SCENE);
    std::fs::remove_file(report.join(&board)).unwrap();
    assert_eq!(
        ReportInputs::pair_problem(&report, SCENE).unwrap(),
        Some(format!("the report lacks {board}"))
    );
}

/// A failed capture takes no pair out of the report, so a reader gets the
/// scenes that failed apart from what is wrong with the pairs.
#[test]
fn a_report_with_a_failed_capture_names_the_scene_and_its_pairs_have_no_problem() {
    let dir = tempfile::tempdir().unwrap();
    let report = report_of_a_pair_missing_a_button(dir.path());
    let mut file: Value =
        serde_json::from_slice(&std::fs::read(report.join(FILE)).unwrap()).unwrap();
    file["failed"] = serde_json::json!([
        {"scene": "mac.welcome.b", "platform": "macos", "error": "the scene did not settle"},
    ]);
    let inputs: ReportInputs = serde_json::from_value(file).unwrap();
    assert_eq!(inputs.failed().collect::<Vec<_>>(), ["mac.welcome.b"]);
    let declared = declared_apps("shots-declared mac mac/Shots");
    assert_eq!(inputs.problem(&BTreeSet::from([SCENE]), &declared), None);
}

#[test]
fn a_component_listed_for_a_platform_with_no_declared_app_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let report = report_of_a_pair_missing_a_button(dir.path());
    let path = report.join(FILE);
    let mut file: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    file["components"] = serde_json::json!([
        {"name":"MacWelcome","platform":"mac","rows":[SCENE]},
    ]);
    let report_inputs: ReportInputs = serde_json::from_value(file).unwrap();
    let declared = declared_apps("app phone ios\nshots-declared phone ios/Shots");
    let problem = report_inputs.problem(&BTreeSet::from([SCENE]), &declared);
    assert!(
        problem
            .as_deref()
            .is_some_and(|p| p.contains("unknown app")),
        "{problem:?}"
    );
}

#[test]
fn a_staged_reference_keeps_the_compared_row_of_a_component() {
    let dir = tempfile::tempdir().unwrap();
    let report = report_of_a_pair_missing_a_button(dir.path());
    let path = report.join(FILE);
    let mut file: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    file["components"] = serde_json::json!([
        {"name":"MacWelcome","platform":"mac","rows":[SCENE, "mac.component.welcome.b"]},
        {"name":"Artwork","platform":"phone","rows":["phone.component.artwork.resting"]},
    ]);
    let report_inputs: ReportInputs = serde_json::from_value(file.clone()).unwrap();
    let compared = BTreeSet::from([SCENE]);
    let declared = declared_apps(
        "app phone ios\nshots-declared mac macos/Shots\nshots-declared phone ios/Shots",
    );
    assert_eq!(report_inputs.problem(&compared, &declared), None);
    assert!(
        report_inputs
            .problem(&compared, &Harnesses::default())
            .unwrap()
            .contains("unknown app")
    );
    std::fs::write(path, file.to_string()).unwrap();
    let into = dir.path().join("subset");
    let reference = ReferenceReport::read(&report).unwrap();
    reference
        .stage(&into, &BTreeSet::from([SCENE.to_owned()]))
        .unwrap();
    let staged: Value = serde_json::from_slice(&std::fs::read(into.join(FILE)).unwrap()).unwrap();
    assert_eq!(
        staged["components"],
        serde_json::json!([
            {"name":"MacWelcome","platform":"mac","rows":[SCENE]}
        ])
    );
}

/// One read report stages each selection of its pairs whole, whatever it
/// staged before.
#[test]
fn a_read_report_stages_each_selection_in_turn() {
    let dir = tempfile::tempdir().unwrap();
    let report = report_of_a_pair_missing_a_button(dir.path());
    let reference = ReferenceReport::read(&report).unwrap();
    let none = dir.path().join("none");
    reference.stage(&none, &BTreeSet::new()).unwrap();
    let one = dir.path().join("one");
    reference
        .stage(&one, &BTreeSet::from([SCENE.to_owned()]))
        .unwrap();
    assert_eq!(
        records(&again(&one).unwrap()),
        records(&again(&report).unwrap())
    );
    assert_eq!(records(&again(&none).unwrap()), serde_json::json!([]));
}

#[test]
fn a_comparison_again_reads_pairs_without_the_dashboard_catalog_or_sizes() {
    let dir = tempfile::tempdir().unwrap();
    let report = report_of_a_pair_missing_a_button(dir.path());
    let path = report.join(FILE);
    let original = std::fs::read_to_string(&path).unwrap();
    let mut file: Value = serde_json::from_str(&original).unwrap();
    let fields = file.as_object_mut().unwrap();
    fields.remove("sizes").unwrap();
    fields.remove("components").unwrap();
    std::fs::write(path, file.to_string()).unwrap();
    assert_eq!(records(&again(&report).unwrap()), records(&original));
}

#[test]
fn a_report_without_element_lists_is_refused_naming_the_missing_file() {
    let dir = tempfile::tempdir().unwrap();
    let report = report_of_a_pair_missing_a_button(dir.path());
    std::fs::remove_file(report.join(crate::report::shot_list(SCENE))).unwrap();
    let error = again(&report).unwrap_err();
    assert!(error.contains(&crate::report::shot_list(SCENE)), "{error}");
}

/// A failed capture is in no pair, so a comparison again leaves it failing.
#[test]
fn a_scene_the_capture_failed_stays_failing_though_the_pairs_hold() {
    let dir = tempfile::tempdir().unwrap();
    let report = report_of_a_pair(dir.path(), false);
    let failing = |report: &Path| {
        let file: serde_json::Value = serde_json::from_str(&again(report).unwrap()).unwrap();
        file["failing"].clone()
    };
    assert_eq!(failing(&report), serde_json::json!([]));
    let path = report.join(FILE);
    let mut file: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    file["failed"] = serde_json::json!([{"scene": "mac.welcome.b", "platform": "macos", "error": "the capture crashed"}]);
    std::fs::write(&path, file.to_string()).unwrap();
    assert_eq!(failing(&report), serde_json::json!(["mac.welcome.b"]));
}

/// The comparing program compares a report again with the warning kinds that
/// `--failing` names, so that a warning of one is a finding, as in the run
/// that wrote the report with them.
#[test]
fn the_recheck_step_makes_a_warning_of_a_failing_kind_a_finding() {
    let dir = tempfile::tempdir().unwrap();
    let report = report_of_a_shot_list(dir.path(), |shot| {
        shot.elements[0].text.as_mut().expect("a styled text").size = Some(15.0);
    });
    let into = dir.path().join("rechecked.json");
    let versions = CheckerVersions {
        boards: String::new(),
        mac: String::new(),
        ios: String::new(),
        android: String::new(),
        gpui: String::new(),
        web: String::new(),
        comparison: "new".to_string(),
    };
    let args: Vec<String> = [
        "recheck",
        "--report",
        report.to_str().unwrap(),
        "--into",
        into.to_str().unwrap(),
        "--failing",
        "mac:font-size",
    ]
    .map(String::from)
    .to_vec();
    crate::compare_program::run(dir.path(), &versions, &args).unwrap();
    let again = std::fs::read_to_string(&into).unwrap();
    assert_eq!(records(&again)[0]["level"], "finding", "{again}");
    let file: serde_json::Value = serde_json::from_str(&again).unwrap();
    assert_eq!(file["failing"], serde_json::json!([SCENE]));
}

#[test]
fn a_file_is_linked_on_one_device_and_copied_on_two() {
    use std::os::unix::fs::MetadataExt;
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("source.png");
    std::fs::write(&source, "picture").unwrap();
    let linked = dir.path().join("linked.png");
    place(&source, &linked, device_of).unwrap();
    assert_eq!(std::fs::metadata(&linked).unwrap().nlink(), 2);
    let copied = dir.path().join("copied.png");
    let by_name = |path: &Path| Ok(u64::from(path.ends_with("source.png")));
    place(&source, &copied, by_name).unwrap();
    assert_eq!(std::fs::read_to_string(&copied).unwrap(), "picture");
    assert_eq!(std::fs::metadata(&copied).unwrap().nlink(), 1);
    assert_eq!(std::fs::metadata(&source).unwrap().nlink(), 2);
}

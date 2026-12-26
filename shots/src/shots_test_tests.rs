use super::*;
use crate::shots::tests::{png, png_of};
use drawing::element_list::fixture::LIST;
use image::ImageEncoder;
use serde_json::{Value, json};
use std::ffi::OsStr;
use std::io::{BufRead, BufReader};
use std::os::unix::process::CommandExt;
use std::process::Stdio;

/// The folders a run reads and writes.
struct Bench {
    folder: PathBuf,
}

impl Bench {
    /// A bench in <folder> whose app repo, drawings, captured files and
    /// outputs are empty.
    fn in_folder(folder: &Path) -> Self {
        for sub in ["root", "boards", "captured", "outputs", "scratch"] {
            std::fs::create_dir_all(folder.join(sub)).unwrap();
        }
        Self {
            folder: folder.to_path_buf(),
        }
    }

    fn path(&self, sub: &str) -> PathBuf {
        self.folder.join(sub)
    }

    /// The drawing of the board of <scene>: a flat picture and `LIST`.
    fn board(&self, scene: &str) {
        let boards = self.path("boards");
        std::fs::write(boards.join(format!("{scene}.json")), list(scene)).unwrap();
        std::fs::write(boards.join(format!("{scene}.png")), png(800, 380)).unwrap();
    }

    /// The shot the capture takes of <scene>.
    fn shot(&self, scene: &str, list: &str, picture: &[u8]) {
        let captured = self.path("captured");
        std::fs::write(captured.join(format!("{scene}@macos.json")), list).unwrap();
        std::fs::write(captured.join(format!("{scene}@macos.png")), picture).unwrap();
    }

    /// A scene whose shot is as its board.
    fn alike(&self, scene: &str) {
        self.board(scene);
        self.shot(scene, &list(scene), &png(800, 380));
    }

    /// The app's part of the selection of <scenes>, of which
    /// <without_board> have no board.
    fn select(&self, scenes: &[&str], without_board: &[&str]) {
        let part = json!({ "version": 1, "apps": { "mac": {
            "test": "//mac:compared_shots", "scale": "2", "scenes": scenes,
            "without_board": without_board, "screens": {},
        }}});
        std::fs::write(self.path("part.json"), part.to_string()).unwrap();
    }

    /// A capture that copies the captured files into the outputs it is given,
    /// writes the variables it got into `variables` and ends with <code>.
    fn capture(&self, code: u8) -> Vec<OsString> {
        let script = format!(
            "cp {captured}/* \"$TEST_UNDECLARED_OUTPUTS_DIR/\" 2>/dev/null\n\
             env | grep -E '^(BUILDS_SHOTS|RUNFILES_DIR)' | sort > {variables}\n\
             exit {code}\n",
            captured = self.path("captured").display(),
            variables = self.path("variables").display(),
        );
        shell(&script)
    }

    fn test(&self, index: usize, count: usize) -> Test {
        Test {
            root: self.path("root"),
            outputs: self.path("outputs"),
            scratch: self.path("scratch"),
            runfiles: self.path("runfiles"),
            shard: Shard { index, count },
            shard_status: Some(self.path("shard-status")),
        }
    }

    fn run(&self, capture: &[OsString]) -> Result<Vec<String>, String> {
        run(
            &self.test(0, 1),
            "mac",
            &self.path("part.json"),
            &[self.path("boards")],
            capture,
        )
    }

    fn results(&self) -> Value {
        serde_json::from_slice(&std::fs::read(self.path("outputs").join(RESULTS)).unwrap()).unwrap()
    }

    fn output(&self, file: &str) -> PathBuf {
        self.path("outputs").join(file)
    }
}

fn shell(script: &str) -> Vec<OsString> {
    ["/bin/sh", "-c", script].map(OsString::from).to_vec()
}

/// `LIST` as the list of <scene>.
fn list(scene: &str) -> String {
    LIST.replace("mac.welcome.a", scene)
}

/// A picture as `png(800, 380)` with a block of another colour.
fn marked() -> Vec<u8> {
    png_of(800, 380, |x, y| {
        if (600..700).contains(&x) && (200..260).contains(&y) {
            [240, 80, 80, 255]
        } else {
            [17, 17, 25, 255]
        }
    })
}

/// `png(800, 380)` with the colour profile <profile>.
fn with_profile(profile: &[u8]) -> Vec<u8> {
    let image = image::load_from_memory(&png(800, 380)).unwrap().to_rgba8();
    let mut bytes = Vec::new();
    let mut encoder = image::codecs::png::PngEncoder::new(&mut bytes);
    encoder.set_icc_profile(profile.to_vec()).unwrap();
    image.write_with_encoder(encoder).unwrap();
    bytes
}

#[test]
fn a_run_whose_scenes_are_alike_or_differ_passes_and_says_what_differs() {
    let dir = tempfile::tempdir().unwrap();
    let bench = Bench::in_folder(dir.path());
    bench.alike("mac.welcome.a");
    bench.board("mac.welcome.b");
    bench.shot(
        "mac.welcome.b",
        &list("mac.welcome.b").replace("Continue", "Cancel"),
        &png(800, 380),
    );
    bench.board("mac.welcome.c");
    bench.shot("mac.welcome.c", &list("mac.welcome.c"), &marked());
    bench.select(&["mac.welcome.a", "mac.welcome.b", "mac.welcome.c"], &[]);

    assert_eq!(bench.run(&bench.capture(0)), Ok(Vec::new()));

    let output = |file: String| digest(&bench.output(&file)).unwrap();
    let drawn = |file: String| digest(&bench.path("boards").join(file)).unwrap();
    let board = drawn("mac.welcome.a.png".to_string());
    let shot = |scene: &str| output(format!("{scene}.shot.png"));
    let shot_list = |scene: &str| output(format!("{scene}.shot.json"));
    let board_list = |scene: &str| drawn(format!("{scene}.json"));
    let results = bench.results();
    assert_eq!(
        results,
        json!({ "version": 1, "app": "mac", "scenes": [
            { "name": "mac.welcome.a", "state": "alike", "differences": [],
              "shot": shot("mac.welcome.a"), "board": board,
              "shot_list": shot_list("mac.welcome.a"),
              "board_list": board_list("mac.welcome.a") },
            { "name": "mac.welcome.b", "state": "differs",
              "differences": results["scenes"][1]["differences"].clone(),
              "shot": shot("mac.welcome.b"), "board": board,
              "shot_list": shot_list("mac.welcome.b"),
              "board_list": board_list("mac.welcome.b") },
            { "name": "mac.welcome.c", "state": "differs",
              "differences": results["scenes"][2]["differences"].clone(),
              "shot": shot("mac.welcome.c"), "board": board,
              "shot_list": shot_list("mac.welcome.c"),
              "board_list": board_list("mac.welcome.c") },
        ]})
    );
    assert_eq!(results["scenes"][1]["differences"][0]["level"], "finding");
    assert_eq!(results["scenes"][2]["differences"][0]["level"], "warning");
    assert_eq!(results["scenes"][2]["differences"][0]["kind"], "region");
    for kept in [
        "mac.welcome.a.shot.json",
        "mac.welcome.b.board.png",
        "mac.welcome.b.board.json",
    ] {
        assert!(bench.output(kept).is_file(), "{kept}");
    }
    assert!(!bench.output("mac.welcome.a.board.png").exists());
    assert!(bench.path("shard-status").is_file());

    let variables = std::fs::read_to_string(bench.path("variables")).unwrap();
    assert_eq!(
        variables,
        format!(
            "BUILDS_SHOTS_BOARD_SIZES_MAC=mac.welcome.a@400x190;mac.welcome.b@400x190;mac.welcome.c@400x190\n\
             BUILDS_SHOTS_SELECT_MAC==mac.welcome.a:=mac.welcome.b:=mac.welcome.c\n\
             BUILDS_SHOTS_WINDOWS_MAC=1\n\
             RUNFILES_DIR={}\n",
            bench.path("runfiles").display()
        )
    );

    // This checker finds in the kept pictures what the test found.
    let outputs = bench.path("outputs");
    assert_eq!(
        again(&outputs, |name| compare_kept(&outputs, name)),
        Ok(vec![
            "2 scenes compared again: 0 differences gone, 0 new. \
             1 scenes have no board picture in the folder, and 0 failed in the test."
                .to_string()
        ])
    );
}

/// The entry of `shots.json` for the one scene of a run of <bench>, and the
/// lines that say why the run fails.
fn one_scene(bench: &Bench, capture: &[OsString]) -> (Value, Vec<String>) {
    let lines = bench.run(capture).unwrap();
    (bench.results()["scenes"][0].clone(), lines)
}

#[test]
fn a_scene_the_harness_could_not_take_fails_with_its_reason() {
    let dir = tempfile::tempdir().unwrap();
    let bench = Bench::in_folder(dir.path());
    bench.board("mac.welcome.a");
    std::fs::write(
        bench.path("captured").join("mac.welcome.a@macos.failed"),
        "no window opened",
    )
    .unwrap();
    bench.select(&["mac.welcome.a"], &[]);
    let (scene, lines) = one_scene(&bench, &bench.capture(0));
    assert_eq!(
        scene,
        json!({ "name": "mac.welcome.a", "state": "failed", "why": "no window opened" })
    );
    assert_eq!(lines, ["mac.welcome.a: no window opened"]);
}

#[test]
fn a_scene_with_no_board_that_the_harness_could_not_take_fails_with_its_reason() {
    let dir = tempfile::tempdir().unwrap();
    let bench = Bench::in_folder(dir.path());
    std::fs::write(
        bench.path("captured").join("mac.welcome.a@macos.failed"),
        "no window opened",
    )
    .unwrap();
    bench.select(&["mac.welcome.a"], &["mac.welcome.a"]);
    let (scene, _) = one_scene(&bench, &bench.capture(0));
    assert_eq!(scene["why"], "no window opened");
}

#[test]
fn a_mac_picture_that_is_no_whole_png_fails_its_scene() {
    let dir = tempfile::tempdir().unwrap();
    let bench = Bench::in_folder(dir.path());
    bench.board("mac.welcome.a");
    let mut trailed = png(800, 380);
    trailed.push(0);
    bench.shot("mac.welcome.a", &list("mac.welcome.a"), &trailed);
    bench.select(&["mac.welcome.a"], &[]);
    let (scene, _) = one_scene(&bench, &bench.capture(0));
    assert_eq!(
        scene["why"],
        "mac.welcome.a@macos.png is no sequence of whole PNG chunks"
    );
}

#[test]
fn a_digest_names_a_file_by_its_sha256_and_size() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("abc");
    std::fs::write(&file, "abc").unwrap();
    assert_eq!(
        digest(&file).unwrap(),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad-3"
    );
}

#[test]
fn a_scene_the_capture_never_wrote_fails_with_the_capture_s_code() {
    let dir = tempfile::tempdir().unwrap();
    let bench = Bench::in_folder(dir.path());
    bench.board("mac.welcome.a");
    bench.select(&["mac.welcome.a"], &[]);
    let (scene, lines) = one_scene(&bench, &bench.capture(65));
    let why = "The app's test ended before it drew this scene (exit status: 65).";
    assert_eq!(scene["why"], why);
    assert_eq!(
        lines,
        [
            format!("mac.welcome.a: {why}"),
            "The app's test ended with exit status: 65.".to_string()
        ]
    );
}

#[test]
fn a_scene_with_no_board_fails_and_keeps_its_shot() {
    let dir = tempfile::tempdir().unwrap();
    let bench = Bench::in_folder(dir.path());
    bench.shot("mac.welcome.a", &list("mac.welcome.a"), &png(800, 380));
    bench.select(&["mac.welcome.a"], &["mac.welcome.a"]);
    let (scene, lines) = one_scene(&bench, &bench.capture(0));
    assert_eq!(
        scene,
        json!({ "name": "mac.welcome.a", "state": "failed", "why": NO_BOARD })
    );
    assert_eq!(lines, [format!("mac.welcome.a: {NO_BOARD}")]);
    assert!(bench.output("mac.welcome.a.shot.png").is_file());
}

#[test]
fn a_capture_that_fails_after_it_wrote_each_scene_fails_the_test() {
    let dir = tempfile::tempdir().unwrap();
    let bench = Bench::in_folder(dir.path());
    bench.alike("mac.welcome.a");
    bench.select(&["mac.welcome.a"], &[]);
    let (scene, lines) = one_scene(&bench, &bench.capture(1));
    assert_eq!(scene["state"], "alike");
    assert_eq!(lines, ["The app's test ended with exit status: 1."]);
}

#[test]
fn three_shards_take_seven_scenes_once_each() {
    let dir = tempfile::tempdir().unwrap();
    let bench = Bench::in_folder(dir.path());
    let names: Vec<String> = (0..7).map(|n| format!("mac.welcome.s{n}")).collect();
    let scenes: Vec<&str> = names.iter().map(String::as_str).collect();
    for scene in &scenes {
        bench.alike(scene);
    }
    bench.select(&scenes, &[]);
    let mut taken = Vec::new();
    for index in 0..3 {
        let lines = run(
            &bench.test(index, 3),
            "mac",
            &bench.path("part.json"),
            &[bench.path("boards")],
            &bench.capture(0),
        );
        assert_eq!(lines, Ok(Vec::new()));
        let results = bench.results();
        let shard: Vec<String> = results["scenes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|scene| scene["name"].as_str().unwrap().to_string())
            .collect();
        let variables = std::fs::read_to_string(bench.path("variables")).unwrap();
        let selection = shard.iter().map(|s| format!("={s}")).collect::<Vec<_>>();
        assert!(variables.contains(&format!("SELECT_MAC={}\n", selection.join(":"))));
        taken.extend(shard);
    }
    taken.sort();
    assert_eq!(taken, names);
}

#[test]
fn the_capture_gets_no_shard_of_the_test() {
    let dir = tempfile::tempdir().unwrap();
    let bench = Bench::in_folder(dir.path());
    let scenes = [Scene {
        name: Name::parse("mac.welcome.a", &Apps::default()).unwrap(),
        board: None,
    }];
    let command = capture_command(
        &bench.test(0, 2),
        "mac",
        &scenes,
        dir.path(),
        &shell("true"),
    )
    .unwrap();
    let removed: Vec<&OsStr> = command
        .get_envs()
        .filter(|(_, value)| value.is_none())
        .map(|(name, _)| name)
        .collect();
    assert_eq!(
        removed,
        [
            "TEST_SHARD_INDEX",
            "TEST_SHARD_STATUS_FILE",
            "TEST_TOTAL_SHARDS"
        ]
    );
}

#[test]
fn a_selection_without_the_app_says_which_command_takes_shots() {
    let dir = tempfile::tempdir().unwrap();
    let bench = Bench::in_folder(dir.path());
    std::fs::write(bench.path("part.json"), r#"{ "version": 1, "apps": {} }"#).unwrap();
    assert_eq!(
        bench.run(&shell("exit 1")),
        Err(NOTHING_SELECTED.to_string())
    );
}

#[test]
fn a_mac_picture_is_the_same_file_whatever_its_colour_profile() {
    let [first, second] = [with_profile(b"one display"), with_profile(b"another")];
    assert_ne!(first, second);
    let kept = without_colour_profile(&first).unwrap();
    assert_eq!(Some(&kept), without_colour_profile(&second).as_ref());
    assert_eq!(
        image::load_from_memory(&kept).unwrap().to_rgba8(),
        image::load_from_memory(&first).unwrap().to_rgba8()
    );

    let dir = tempfile::tempdir().unwrap();
    let bench = Bench::in_folder(dir.path());
    bench.board("mac.welcome.a");
    bench.shot("mac.welcome.a", &list("mac.welcome.a"), &first);
    bench.select(&["mac.welcome.a"], &[]);
    bench.run(&bench.capture(0)).unwrap();
    assert_eq!(
        std::fs::read(bench.output("mac.welcome.a.shot.png")).unwrap(),
        kept
    );
}

#[test]
fn again_says_which_differences_are_gone_and_which_are_new() {
    let dir = tempfile::tempdir().unwrap();
    let difference =
        |sentence: &str| json!({ "level": "warning", "kind": "region", "sentence": sentence });
    let compared = |name: &str, state: &str, differences: Vec<Value>| {
        std::fs::write(dir.path().join(format!("{name}.board.png")), "").unwrap();
        json!({ "name": name, "state": state, "differences": differences,
                "shot": "a-1", "board": "b-1", "shot_list": "c-1", "board_list": "d-1" })
    };
    let results = json!({ "version": 1, "app": "mac", "scenes": [
        compared("mac.welcome.fewer", "differs", vec![difference("Kept."), difference("Gone.")]),
        compared("mac.welcome.more", "alike", vec![]),
        { "name": "mac.welcome.failed", "state": "failed", "why": "no window opened" },
    ]});
    std::fs::write(dir.path().join(RESULTS), results.to_string()).unwrap();
    let found = |name: &str| {
        let sentence = match name {
            "mac.welcome.fewer" => "Kept.",
            _ => "New.",
        };
        Ok(vec![
            serde_json::from_value::<Difference>(difference(sentence)).unwrap(),
        ])
    };
    assert_eq!(
        again(dir.path(), found).unwrap(),
        [
            "mac.welcome.fewer: gone: Gone.",
            "mac.welcome.more: new: New.",
            "2 scenes compared again: 1 differences gone, 1 new. \
             0 scenes have no board picture in the folder, and 1 failed in the test.",
        ]
    );
}

/// The variable that makes the test below the process that gets SIGTERM.
const SIGNALLED: &str = "SHOTS_TEST_SIGNALLED";

/// The process group of a test gets SIGTERM when it reaches its time limit.
/// This test runs itself as that test, in a group of its own.
#[test]
fn sigterm_reaches_the_capture_and_the_run_ends_after_it() {
    if let Some(folder) = std::env::var_os(SIGNALLED) {
        let bench = Bench::in_folder(Path::new(&folder));
        // The capture writes its shot only after it got SIGTERM.
        let script = format!(
            "trap 'stopped=1' TERM\n\
             sleep 600 &\n\
             echo capture ready\n\
             wait $!\n\
             [ \"$stopped\" ] && cp {}/* \"$TEST_UNDECLARED_OUTPUTS_DIR/\"\n",
            bench.path("captured").display()
        );
        assert_eq!(bench.run(&shell(&script)), Ok(Vec::new()));
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let bench = Bench::in_folder(dir.path());
    bench.alike("mac.welcome.a");
    bench.select(&["mac.welcome.a"], &[]);
    let mut test = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "--nocapture",
            "shots_test::tests::sigterm_reaches_the_capture_and_the_run_ends_after_it",
        ])
        .env(SIGNALLED, dir.path())
        .process_group(0)
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut lines = BufReader::new(test.stdout.take().unwrap()).lines();
    assert!(
        lines.any(|line| line.unwrap().ends_with("capture ready")),
        "the run ended before its capture was ready"
    );
    let group = format!("-{}", test.id());
    let sent = Command::new("kill")
        .args(["-TERM", "--", &group])
        .status()
        .unwrap();
    assert!(sent.success());
    // Read to the end, so that the test can write what is left.
    for line in lines {
        line.unwrap();
    }
    assert!(test.wait().unwrap().success());
    assert_eq!(bench.results()["scenes"][0]["state"], "alike");
}

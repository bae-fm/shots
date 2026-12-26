//! `shots-test`, the program of the test that draws an app's scenes and
//! compares each with its board (shots_test.bzl):
//!
//! - `select` picks the scenes and writes the selection (selection.rs).
//! - `run` is the test. It runs the app's capture for its shard's scenes,
//!   compares each shot with its board's drawing and writes `shots.json` and
//!   the pictures into the test's undeclared outputs. It passes when it
//!   compared each scene, whether or not a scene differs.
//! - `again` compares the pictures of a folder with this version of the
//!   checker and prints what its `shots.json` says differently.

use crate::findings_file::{self, Difference};
use crate::selection::{self, AppSelection, Part};
use crate::shots::{Picture, Shot};
use crate::{board_sizes, capture, pairs, verify};
use clap::{Parser, Subcommand};
use drawing::element_list::ElementList;
use drawing::failing::Failing;
use drawing::hex::hex;
use drawing::names::{Apps, EXTENSIONS, FAILED, Name, Platform, Prefix};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus};
use tokio::signal::unix::{SignalKind, signal};

/// The version of the format of `shots.json`.
const VERSION: u32 = 1;

/// The file of a test's outputs, and of a folder `again` reads, that says
/// which scenes differ and how.
const RESULTS: &str = "shots.json";

/// The threads that compare a shard's scenes.
const COMPARING: usize = 4;

/// Why a scene that has no board failed.
const NO_BOARD: &str = "The scene has no board.";

/// What `run` says when the selection leaves its app out, as when no
/// selection was given.
const NOTHING_SELECTED: &str = "Take shots with \"builds-next shots <prefix>\".";

#[derive(Parser)]
#[command(name = "shots-test")]
struct Cli {
    #[command(subcommand)]
    command: Action,
}

#[derive(Subcommand)]
enum Action {
    /// Pick the scenes to draw and compare, and write the selection into the
    /// file --into.
    Select {
        #[arg(long)]
        into: PathBuf,
        /// The build volume, whose caches hold the Chrome that draws Mac and
        /// iPhone boards.
        #[arg(long)]
        volume: PathBuf,
        /// Each scene of each app that has a test.
        #[arg(long, conflicts_with = "prefixes")]
        all: bool,
        /// A board-name prefix, such as `mac.welcome.`, or `=` and a whole
        /// name, for that scene alone.
        #[arg(value_parser = Prefix::parse, required_unless_present = "all")]
        prefixes: Vec<Prefix>,
    },
    /// Run the app's capture, and compare what it takes with the boards.
    Run {
        #[arg(long)]
        app: String,
        /// The app's part of the selection.
        #[arg(long)]
        selection: PathBuf,
        /// The folders of the drawings of the boards.
        #[arg(long, num_args = 1..)]
        boards: Vec<PathBuf>,
        /// The capture's program and its arguments.
        #[arg(last = true, required = true)]
        capture: Vec<OsString>,
    },
    /// Compare the pictures of a folder of a test's outputs again with this
    /// checker.
    Again { folder: PathBuf },
}

/// Runs `shots-test <args>`; true when it passed, after it printed why not.
pub fn main(args: &[String]) -> bool {
    let cli = Cli::parse_from(std::iter::once("shots-test").chain(args.iter().map(String::as_str)));
    let done = match cli.command {
        Action::Select {
            into,
            volume,
            all,
            prefixes,
        } => variable("BUILD_WORKSPACE_DIRECTORY").and_then(|root| {
            let root = PathBuf::from(root);
            let selected = selection::select(&root, &volume, all, &prefixes)?;
            selection::write(&selected, &root.join(into))?;
            Ok(true)
        }),
        Action::Run {
            app,
            selection,
            boards,
            capture,
        } => Test::from_environment()
            .and_then(|test| run(&test, &app, &selection, &boards, &capture))
            .map(|failures| {
                for failure in &failures {
                    drawing::log::outcome(failure);
                }
                failures.is_empty()
            }),
        Action::Again { folder } => variable("BUILD_WORKSPACE_DIRECTORY").and_then(|root| {
            let folder = PathBuf::from(root).join(folder);
            let lines = again(&folder, |name| compare_kept(&folder, name))?;
            for line in lines {
                drawing::log::outcome(line);
            }
            Ok(true)
        }),
    };
    done.unwrap_or_else(|message| {
        drawing::log::outcome(message);
        false
    })
}

fn variable(name: &str) -> Result<OsString, String> {
    std::env::var_os(name).ok_or_else(|| format!("{name} is unset"))
}

/// The part of a test's scenes that one run of it takes.
#[derive(Debug, Clone, Copy)]
struct Shard {
    index: usize,
    count: usize,
}

/// What Bazel gives the test that `run` runs as.
struct Test {
    /// The folder of the runfiles' main repository, which has `.shots`.
    root: PathBuf,
    /// The folder whose files Bazel keeps as the test's outputs.
    outputs: PathBuf,
    scratch: PathBuf,
    runfiles: PathBuf,
    shard: Shard,
    /// The file a test touches to tell Bazel that it takes its shard alone.
    shard_status: Option<PathBuf>,
}

impl Test {
    fn from_environment() -> Result<Self, String> {
        let number = |name: &str| {
            let text = variable(name)?;
            text.to_str()
                .and_then(|text| text.parse::<usize>().ok())
                .ok_or_else(|| format!("{name} is no number: {}", text.display()))
        };
        let shard = if std::env::var_os("TEST_TOTAL_SHARDS").is_some() {
            Shard {
                index: number("TEST_SHARD_INDEX")?,
                count: number("TEST_TOTAL_SHARDS")?,
            }
        } else {
            Shard { index: 0, count: 1 }
        };
        Ok(Self {
            root: std::env::current_dir()
                .map_err(|e| format!("cannot read the working directory: {e}"))?,
            outputs: variable("TEST_UNDECLARED_OUTPUTS_DIR")?.into(),
            scratch: variable("TEST_TMPDIR")?.into(),
            runfiles: variable("TEST_SRCDIR")?.into(),
            shard,
            shard_status: std::env::var_os("TEST_SHARD_STATUS_FILE").map(PathBuf::from),
        })
    }
}

/// The test's `shots.json`.
#[derive(Debug, Serialize, Deserialize)]
struct Results {
    version: u32,
    app: String,
    scenes: Vec<SceneResult>,
}

#[derive(Debug, Serialize, Deserialize)]
struct SceneResult {
    name: String,
    #[serde(flatten)]
    found: Found,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "lowercase")]
enum Found {
    Alike(Compared),
    Differs(Compared),
    Failed { why: String },
}

/// A shot that was compared with its board.
#[derive(Debug, Serialize, Deserialize)]
struct Compared {
    differences: Vec<Difference>,
    /// The digests that name the two pictures in the store.
    shot: String,
    board: String,
    /// The digests that name their element lists in the store.
    shot_list: String,
    board_list: String,
}

/// A board's drawing: its folder and its element list.
struct Drawing {
    folder: PathBuf,
    list: ElementList,
}

/// A scene of the shard, with its board's drawing when it has a board.
struct Scene {
    name: Name,
    board: Option<Drawing>,
}

/// Takes the shots of the shard's scenes of <app>, compares each with its
/// board and writes the outputs. Returns a line for each reason the test
/// fails: a scene that was not compared, and a capture that did not end well.
fn run(
    test: &Test,
    app: &str,
    part: &Path,
    boards: &[PathBuf],
    capture: &[OsString],
) -> Result<Vec<String>, String> {
    // A test that reaches its time limit gets SIGTERM, as does the capture,
    // which then writes its results. Catching it keeps this process until the
    // capture ends. A caught signal, unlike an ignored one, is the default
    // again in the capture, which can then catch it too.
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_io()
        .build()
        .map_err(|e| format!("cannot start the runtime: {e}"))?;
    let _entered = runtime.enter();
    let _terminate =
        signal(SignalKind::terminate()).map_err(|e| format!("cannot catch SIGTERM: {e}"))?;

    let text = std::fs::read(part).map_err(|e| format!("cannot read {}: {e}", part.display()))?;
    let part: Part = serde_json::from_slice(&text)
        .map_err(|e| format!("cannot read the selection {}: {e}", part.display()))?;
    let Some(selected) = part.apps.get(app) else {
        return Err(NOTHING_SELECTED.to_string());
    };
    if let Some(status) = &test.shard_status {
        std::fs::File::create(status)
            .map_err(|e| format!("cannot touch {}: {e}", status.display()))?;
    }
    let settings = crate::load_settings(&test.root)?;
    let scenes = scenes(test.shard, selected, &settings.apps, boards)?;

    let taken = test.scratch.join("capture");
    std::fs::create_dir_all(&taken).map_err(|e| format!("cannot make {}: {e}", taken.display()))?;
    // A shard with no scene has nothing for the capture to take.
    let (status, compared) = if scenes.is_empty() {
        (None, Vec::new())
    } else {
        let mut command = capture_command(test, app, &scenes, &taken, capture)?;
        let status = command.status().map_err(|e| {
            format!(
                "cannot run {}: {e}",
                Path::new(command.get_program()).display()
            )
        })?;
        let compared = compare_all(test, &settings.failing, &scenes, &taken, status)?;
        (Some(status), compared)
    };

    let results = Results {
        version: VERSION,
        app: app.to_string(),
        scenes: compared,
    };
    let file = test.outputs.join(RESULTS);
    let text = serde_json::to_vec_pretty(&results)
        .map_err(|e| format!("cannot encode the results: {e}"))?;
    std::fs::write(&file, text).map_err(|e| format!("cannot write {}: {e}", file.display()))?;

    let mut failures: Vec<String> = results
        .scenes
        .iter()
        .filter_map(|scene| match &scene.found {
            Found::Failed { why } => Some(format!("{}: {why}", scene.name)),
            Found::Alike(_) | Found::Differs(_) => None,
        })
        .collect();
    if let Some(status) = status.filter(|status| !status.success()) {
        failures.push(format!("The app's test ended with {status}."));
    }
    Ok(failures)
}

/// The scenes of <selected> that the shard takes: those whose place in the
/// list leaves the shard's index when divided by the number of shards.
fn scenes(
    shard: Shard,
    selected: &AppSelection,
    apps: &Apps,
    boards: &[PathBuf],
) -> Result<Vec<Scene>, String> {
    selected
        .scenes
        .iter()
        .skip(shard.index)
        .step_by(shard.count)
        .map(|text| {
            let name = Name::parse(text, apps).map_err(|e| e.to_string())?;
            let board = if selected.without_board.contains(text) {
                None
            } else {
                let (folder, list) = verify::drawn(boards, &name)?;
                Some(Drawing {
                    folder: folder.to_path_buf(),
                    list,
                })
            };
            Ok(Scene { name, board })
        })
        .collect()
}

/// The command that runs the app's capture for <scenes>, which writes into
/// <taken>.
fn capture_command(
    test: &Test,
    app: &str,
    scenes: &[Scene],
    taken: &Path,
    capture: &[OsString],
) -> Result<Command, String> {
    let (program, arguments) = capture
        .split_first()
        .ok_or_else(|| "the arguments name no capture".to_string())?;
    let platform = app.to_ascii_uppercase();
    let selection: Vec<String> = scenes
        .iter()
        .map(|scene| format!("={}", scene.name))
        .collect();
    let sizes: BTreeMap<_, _> = scenes
        .iter()
        .filter_map(|scene| {
            let board = scene.board.as_ref()?;
            Some((scene.name.clone(), board.list.size))
        })
        .collect();
    let mut command = Command::new(program);
    command
        .args(arguments)
        .env(
            format!("BUILDS_SHOTS_SELECT_{platform}"),
            selection.join(":"),
        )
        .env(
            format!("BUILDS_SHOTS_BOARD_SIZES_{platform}"),
            board_sizes::entries(&sizes),
        )
        .env("TEST_UNDECLARED_OUTPUTS_DIR", taken)
        .env("RUNFILES_DIR", &test.runfiles)
        // The capture takes each scene it is given.
        .env_remove("TEST_TOTAL_SHARDS")
        .env_remove("TEST_SHARD_INDEX")
        .env_remove("TEST_SHARD_STATUS_FILE");
    match scenes[0].name.platform() {
        // GPUI's harness draws in one environment and refuses another.
        Platform::Gpui => {
            command.env("BUILDS_SHOTS_ENVIRONMENT_GPUI", "linux-x86_64");
        }
        // Takes the scenes that take the keyboard focus too.
        Platform::Mac => {
            command.env("BUILDS_SHOTS_WINDOWS_MAC", "1");
        }
        Platform::Ios | Platform::Android | Platform::Web => {}
    }
    Ok(command)
}

/// Compares each of <scenes> with its board on up to `COMPARING` threads, and
/// keeps its pictures among the outputs. The results are in the order of
/// <scenes>.
fn compare_all(
    test: &Test,
    failing: &Failing,
    scenes: &[Scene],
    taken: &Path,
    status: ExitStatus,
) -> Result<Vec<SceneResult>, String> {
    let threads = scenes.len().clamp(1, COMPARING);
    let mut results: Vec<(usize, SceneResult)> = std::thread::scope(|scope| {
        let comparing: Vec<_> = (0..threads)
            .map(|first| {
                scope.spawn(move || {
                    scenes
                        .iter()
                        .enumerate()
                        .skip(first)
                        .step_by(threads)
                        .map(|(at, scene)| Ok((at, result(test, failing, scene, taken, status)?)))
                        .collect::<Result<Vec<_>, String>>()
                })
            })
            .collect();
        comparing
            .into_iter()
            .map(|thread| thread.join().expect("a comparing thread panicked"))
            .collect::<Result<Vec<_>, String>>()
    })?
    .into_iter()
    .flatten()
    .collect();
    results.sort_by_key(|(at, _)| *at);
    Ok(results.into_iter().map(|(_, result)| result).collect())
}

/// What the capture left of <scene>, compared with its board. Keeps the shot,
/// and the board of a scene that differs, among the outputs.
fn result(
    test: &Test,
    failing: &Failing,
    scene: &Scene,
    taken: &Path,
    status: ExitStatus,
) -> Result<SceneResult, String> {
    let name = &scene.name;
    let wrote = EXTENSIONS
        .into_iter()
        .chain([FAILED])
        .any(|extension| taken.join(name.file_name(extension)).exists());
    // The harness's own reason comes before the test's.
    let compared = if wrote {
        capture::read_scene(taken, name)
            .map_err(|problems| problems.join("; "))
            .and_then(|shot| match &scene.board {
                None => Err(NO_BOARD.to_string()),
                Some(board) => {
                    let picture = board.folder.join(format!("{name}.png"));
                    compare(failing, name, &board.list, &picture, &shot).map(|found| (board, found))
                }
            })
    } else {
        Err(format!(
            "The app's test ended before it drew this scene ({status})."
        ))
    };
    let broken = keep_shot(test, name, taken)?;
    let compared = compared.and_then(|compared| match broken {
        None => Ok(compared),
        Some(why) => Err(why),
    });
    let found = match compared {
        Err(why) => Found::Failed { why },
        Ok((board, differences)) => {
            let board_png = board.folder.join(format!("{name}.png"));
            let board_json = board.folder.join(format!("{name}.json"));
            let compared = Compared {
                shot: digest(&test.outputs.join(format!("{name}.shot.png")))?,
                board: digest(&board_png)?,
                shot_list: digest(&test.outputs.join(format!("{name}.shot.json")))?,
                board_list: digest(&board_json)?,
                differences,
            };
            if compared.differences.is_empty() {
                Found::Alike(compared)
            } else {
                for (from, to) in [(board_png, "board.png"), (board_json, "board.json")] {
                    copy(&from, &test.outputs.join(format!("{name}.{to}")))?;
                }
                Found::Differs(compared)
            }
        }
    };
    Ok(SceneResult {
        name: name.to_string(),
        found,
    })
}

/// The differences between a board, whose element list is <board> and whose
/// picture is the file <picture>, and its shot, as findings.json words them.
fn compare(
    failing: &Failing,
    name: &Name,
    board: &ElementList,
    picture: &Path,
    shot: &Shot,
) -> Result<Vec<Difference>, String> {
    let analysis = pairs::analyze(name, board, picture, shot)?;
    Ok(findings_file::differences(
        &name.to_string(),
        &analysis,
        board,
        &failing.of(&name.app().name),
    ))
}

/// Copies the files the capture wrote of the shot of <name> into the outputs,
/// as `<name>.shot.png` and `<name>.shot.json`. A Mac picture is copied
/// without its colour profile, which the comparison does not read and which
/// differs between two runs that draw the same pixels. Returns why the scene
/// fails when a Mac picture is no whole PNG, which is then copied as it is.
fn keep_shot(test: &Test, name: &Name, taken: &Path) -> Result<Option<String>, String> {
    let mut broken = None;
    for extension in EXTENSIONS {
        let from = taken.join(name.file_name(extension));
        let to = test.outputs.join(format!("{name}.shot.{extension}"));
        let bytes = match std::fs::read(&from) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == ErrorKind::NotFound => continue,
            Err(e) => return Err(format!("cannot read {}: {e}", from.display())),
        };
        let bytes = if extension == "png" && name.platform() == Platform::Mac {
            match without_colour_profile(&bytes) {
                Some(without) => without,
                None => {
                    broken = Some(format!(
                        "{} is no sequence of whole PNG chunks",
                        name.file_name(extension)
                    ));
                    bytes
                }
            }
        } else {
            bytes
        };
        std::fs::write(&to, bytes).map_err(|e| format!("cannot write {}: {e}", to.display()))?;
    }
    Ok(broken)
}

/// The PNG <png> without its `iCCP` chunks; None when <png> is no sequence of
/// whole PNG chunks.
fn without_colour_profile(png: &[u8]) -> Option<Vec<u8>> {
    const SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
    // A chunk's length, type and checksum, around its data.
    const AROUND: usize = 12;
    let mut rest = png.strip_prefix(SIGNATURE)?;
    let mut kept = SIGNATURE.to_vec();
    while !rest.is_empty() {
        let length = u32::from_be_bytes(rest.get(..4)?.try_into().ok()?);
        let whole = usize::try_from(length).ok()?.checked_add(AROUND)?;
        let chunk = rest.get(..whole)?;
        if &chunk[4..8] != b"iCCP" {
            kept.extend_from_slice(chunk);
        }
        rest = &rest[whole..];
    }
    Some(kept)
}

fn copy(from: &Path, to: &Path) -> Result<(), String> {
    std::fs::copy(from, to)
        .map(|_| ())
        .map_err(|e| format!("cannot copy {} to {}: {e}", from.display(), to.display()))
}

/// The digest that names the file <file> in the store: `<sha256>-<size>`.
fn digest(file: &Path) -> Result<String, String> {
    let bytes = std::fs::read(file).map_err(|e| format!("cannot read {}: {e}", file.display()))?;
    Ok(format!("{}-{}", hex(&Sha256::digest(&bytes)), bytes.len()))
}

/// The differences of the pair of <name> that <folder> keeps.
fn compare_kept(folder: &Path, name: &str) -> Result<Vec<Difference>, String> {
    let name = Name::parse(name, &Apps::default()).map_err(|e| e.to_string())?;
    let file = |end: &str| folder.join(format!("{name}.{end}"));
    let board = ElementList::load(&file("board.json")).map_err(|e| e.to_string())?;
    let shot = Shot {
        list: ElementList::load(&file("shot.json")).map_err(|e| e.to_string())?,
        picture: Picture::load(&file("shot.png"))?,
    };
    // Which warnings count as findings is the app repo's setting, and only the
    // sentences are compared.
    compare(
        &Failing::default(),
        &name,
        &board,
        &file("board.png"),
        &shot,
    )
}

/// Compares each pair of <folder> again with <compare>, and returns the
/// lines that say what differs from its `shots.json`: the differences that
/// this version of the checker does not find, those that are new, and a
/// count.
fn again(
    folder: &Path,
    compare: impl Fn(&str) -> Result<Vec<Difference>, String>,
) -> Result<Vec<String>, String> {
    let file = folder.join(RESULTS);
    let text = std::fs::read(&file).map_err(|e| format!("cannot read {}: {e}", file.display()))?;
    let results: Results = serde_json::from_slice(&text)
        .map_err(|e| format!("cannot read {}: {e}", file.display()))?;
    let (mut compared, mut gone, mut new, mut left_out, mut failed) = (0, 0, 0, 0, 0);
    let mut lines = Vec::new();
    for scene in results.scenes {
        let before = match scene.found {
            Found::Alike(before) | Found::Differs(before) => before.differences,
            Found::Failed { .. } => {
                failed += 1;
                continue;
            }
        };
        // A test keeps the board of a scene that differs alone.
        if !folder.join(format!("{}.board.png", scene.name)).is_file() {
            left_out += 1;
            continue;
        }
        compared += 1;
        let mut found = compare(&scene.name)?;
        for difference in before {
            let same = found
                .iter()
                .position(|now| now.kind == difference.kind && now.sentence == difference.sentence);
            match same {
                Some(at) => {
                    found.remove(at);
                }
                None => {
                    gone += 1;
                    lines.push(format!("{}: gone: {}", scene.name, difference.sentence));
                }
            }
        }
        for difference in found {
            new += 1;
            lines.push(format!("{}: new: {}", scene.name, difference.sentence));
        }
    }
    lines.push(format!(
        "{compared} scenes compared again: {gone} differences gone, {new} new. {left_out} scenes have no board picture in the folder, and {failed} failed in the test."
    ));
    Ok(lines)
}

#[cfg(test)]
#[path = "shots_test_tests.rs"]
mod tests;

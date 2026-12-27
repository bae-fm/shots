//! The shots a run checks.
//!
//! An app's capture takes the mac, ios and android shots with the harness the
//! checker holds (harness.rs). `shots-test run`, the program of the app's
//! Bazel test, starts the capture, which writes each shot into the folder it
//! is given as `<name>@<file word>.png` and `<name>@<file word>.json`, the
//! file word being the platform's, and the run collects the selected shots
//! from that folder (`collect`). For a scene it could not take, the harness
//! writes why into `<name>@<file word>.failed`.
//!
//! A web app has no harness: its `shots-stage` line names the command that
//! serves each shot's page, and the checker takes the shot itself (web.rs).

pub(crate) mod web;

use crate::declared::Declared;
use crate::shots::Shot;
use drawing::names::{App, Apps, EXTENSIONS, FAILED, Name, Prefix};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

#[derive(Debug, thiserror::Error)]
pub(crate) enum CaptureError {
    #[error("the repo's .shots has no shots-stage line for the app {0}")]
    NoCommand(String),
    #[error("cannot prepare {0}: {1}")]
    Directory(PathBuf, std::io::Error),
    #[error("the prefix '{0}' selects no declared shot")]
    UnknownPrefix(String),
    #[error("the added scene '{0}' names no declared shot")]
    UnknownAdded(String),
    #[error("no declared {0} shot is selected")]
    NothingSelected(String),
    #[error(transparent)]
    Harness(#[from] crate::harness::HarnessError),
    #[error("cannot take shots in Chrome: {0}")]
    Chrome(String),
    #[error("the capture is incomplete:\n{}", .0.join("\n"))]
    Incomplete(Vec<String>),
}

/// The declared shots of `app` a run takes: all of them when no prefix is
/// given, else those a prefix of that app starts. A prefix that starts no
/// declared shot fails the run, except in the run of a merge base (<base>),
/// where the branch may add the shots the prefix names: there it selects
/// none, and the run has no pairs.
pub(crate) fn selected(
    declared: &[Name],
    app: &App,
    prefixes: &[Prefix],
    base: bool,
) -> Result<Vec<Name>, CaptureError> {
    for prefix in prefixes {
        if !declared.iter().any(|name| prefix.matches(name)) {
            if !base {
                return Err(CaptureError::UnknownPrefix(prefix.as_str().to_string()));
            }
            drawing::log::note(format_args!(
                "the prefix '{}' starts no declared shot at the merge base, so the run takes none for it",
                prefix.as_str()
            ));
        }
    }
    let selected: Vec<Name> = declared
        .iter()
        .filter(|name| name.app() == app)
        .filter(|name| prefixes.is_empty() || prefixes.iter().any(|p| p.matches(name)))
        .cloned()
        .collect();
    if selected.is_empty() {
        if !base {
            return Err(CaptureError::NothingSelected(app.name.clone()));
        }
        drawing::log::note(format_args!(
            "no declared {} shot is selected at the merge base, so the run has no pairs",
            app.name
        ));
    }
    Ok(selected)
}

/// Refuses a name of <added>, the scenes the run's caller says the branch adds,
/// that no shot declares. Such a name marks no pair as added, so the scene the
/// caller meant would fail nothing.
pub(crate) fn check_added(
    declared: &[Declared],
    added: &BTreeSet<String>,
) -> Result<(), CaptureError> {
    match added
        .iter()
        .find(|added| !declared.iter().any(|d| d.name.to_string() == **added))
    {
        Some(unknown) => Err(CaptureError::UnknownAdded(unknown.clone())),
        None => Ok(()),
    }
}

/// Why a shot is left out of a run given no `--windows`.
pub(crate) const TAKES_FOCUS: &str = "not taken here (takes the keyboard focus)";

/// The shots of `app` that `prefixes` select, split into those this run
/// takes and those it leaves out because they take the keyboard focus and the
/// run was not given `--windows`.
#[derive(Debug)]
pub(crate) struct Taken {
    /// The shots the run took: for a capture, those that wrote a usable shot.
    pub(crate) names: Vec<Name>,
    pub(crate) not_taken: Vec<Name>,
    /// The shots the harness was to write and wrote no usable shot of, with
    /// why; each fails the run, and the run still checks `names`.
    pub(crate) failed: Vec<Failed>,
}

/// Prints a line for each of the shots <failed>.
pub(crate) fn print_failed(failed: &[Failed]) {
    for failed in failed {
        drawing::log::outcome(format_args!("FAIL {}: {}", failed.name, failed.why));
    }
}

/// A selected shot a capture wrote no usable files of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Failed {
    pub(crate) name: Name,
    pub(crate) why: String,
}

/// Whether a run can take a declaration under its window setting.
pub fn takes_scene(scene: &Declared, windows: bool) -> bool {
    windows || !scene.marks.takes_focus
}

pub(crate) fn taken(
    declared: &[Declared],
    app: &App,
    prefixes: &[Prefix],
    windows: bool,
    base: bool,
) -> Result<Taken, CaptureError> {
    let all: Vec<Name> = declared.iter().map(|d| d.name.clone()).collect();
    let chosen = selected(&all, app, prefixes, base)?;
    let (names, not_taken) = chosen.into_iter().partition(|name| {
        !declared
            .iter()
            .any(|scene| &scene.name == name && !takes_scene(scene, windows))
    });
    Ok(Taken {
        names,
        not_taken,
        failed: Vec::new(),
    })
}

/// The file in which the ios harness's UI test names the scene it shoots
/// (ShotRunner.swift `progressFile`), and which it finds at its start when
/// xcodebuild started it again after its process ended.
pub(crate) const IOS_PROGRESS_FILE: &str = "ios-capture-progress";

/// Empties `out` of `app`'s shot files and of the ios harness's progress
/// file, so a capture starts from nothing and the completeness check sees
/// only what this run wrote. The folder is shared by every branch built in a
/// checkout; what another branch left behind would otherwise read as
/// undeclared, and a progress file a stopped capture left would read as a
/// restart of this one.
pub(crate) fn clear(out: &Path, app: &App, apps: &Apps) -> Result<(), CaptureError> {
    std::fs::create_dir_all(out).map_err(|e| CaptureError::Directory(out.to_path_buf(), e))?;
    let progress = out.join(IOS_PROGRESS_FILE);
    match std::fs::remove_file(&progress) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            return Err(CaptureError::Directory(progress, e));
        }
        _ => {}
    }
    let entries =
        std::fs::read_dir(out).map_err(|e| CaptureError::Directory(out.to_path_buf(), e))?;
    for entry in entries {
        let entry = entry.map_err(|e| CaptureError::Directory(out.to_path_buf(), e))?;
        let file = entry.file_name().to_string_lossy().into_owned();
        if Name::from_file_name(app, apps, &file).is_some() {
            std::fs::remove_file(entry.path())
                .map_err(|e| CaptureError::Directory(entry.path(), e))?;
        }
    }
    Ok(())
}

/// Copies the shots of `app` that `prefixes` select (all when empty) from
/// `from`, the folder the app's shots test wrote, into `out`, which it empties
/// of shots first. Without `windows`, a shot that takes the keyboard focus is
/// left out and said on stderr. Returns the shots collected, those `from`
/// holds no usable files of (each fails the run), and those left out.
#[allow(clippy::too_many_arguments)]
pub(crate) fn collect(
    from: &Path,
    declared: &[Declared],
    app: &App,
    apps: &Apps,
    prefixes: &[Prefix],
    windows: bool,
    base: bool,
    out: &Path,
) -> Result<Taken, CaptureError> {
    let taken = taken(declared, app, prefixes, windows, base)?;
    let captured = inspect(from, declared, app, apps, taken, |name| {
        scene_problems(from, name)
    })?;
    clear(out, app, apps)?;
    for name in &captured.names {
        for extension in EXTENSIONS {
            let file = name.file_name(extension);
            std::fs::copy(from.join(&file), out.join(&file))
                .map_err(|e| CaptureError::Directory(from.join(&file), e))?;
        }
    }
    Ok(captured)
}

/// Reject stray files and count a failed capture against its scene. A Bazel
/// match checks the captured files when it decodes them for comparison.
pub(crate) fn inspect(
    from: &Path,
    declared: &[Declared],
    app: &App,
    apps: &Apps,
    taken: Taken,
    mut problems: impl FnMut(&Name) -> Vec<String>,
) -> Result<Taken, CaptureError> {
    for name in &taken.not_taken {
        drawing::log::note(format_args!("{name}: {TAKES_FOCUS}"));
    }
    let declared_here: Vec<Name> = declared
        .iter()
        .map(|d| d.name.clone())
        .filter(|n| n.app() == app)
        .collect();
    let stray = undeclared_problems(from, app, apps, &declared_here)?;
    if !stray.is_empty() {
        return Err(CaptureError::Incomplete(stray));
    }
    let mut failed = Vec::new();
    let mut names = Vec::new();
    for name in taken.names {
        let problems = problems(&name);
        if !problems.is_empty() {
            let why = problems.join("; ");
            failed.push(Failed { name, why });
            continue;
        }
        names.push(name);
    }
    Ok(Taken {
        names,
        not_taken: taken.not_taken,
        failed,
    })
}

/// Compares what a capture wrote with what it was to write, both ways: every
/// selected shot wrote its PNG and its element list, which read back and agree
/// with each other, and `out` holds no shot file of `app` that no harness
/// declares.
pub(crate) fn check_complete(
    out: &Path,
    app: &App,
    apps: &Apps,
    selected: &[Name],
    declared: &[Name],
) -> Result<(), CaptureError> {
    let mut problems: Vec<String> = selected
        .iter()
        .flat_map(|name| {
            scene_problems(out, name)
                .into_iter()
                .map(move |problem| format!("{name}: {problem}"))
        })
        .collect();
    problems.extend(undeclared_problems(out, app, apps, declared)?);
    problems.sort();
    if problems.is_empty() {
        Ok(())
    } else {
        Err(CaptureError::Incomplete(problems))
    }
}

/// What is wrong with the files `name`'s shot wrote into `out`: the reason
/// the harness gives for a scene it could not take, a file missing, or files
/// that do not read back or disagree. The caller says which scene they
/// are of.
pub(crate) fn scene_problems(out: &Path, name: &Name) -> Vec<String> {
    match read_scene(out, name) {
        Ok(_) => Vec::new(),
        Err(problems) => problems,
    }
}

/// Load a captured pair once for validation and comparison, or say what is
/// wrong with it, as `scene_problems` does.
pub(crate) fn read_scene(out: &Path, name: &Name) -> Result<Shot, Vec<String>> {
    // A capture can fail after it wrote the scene's picture.
    let reason = name.file_name(FAILED);
    match std::fs::read_to_string(out.join(&reason)) {
        Ok(why) => return Err(vec![why]),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(vec![format!("unreadable: {reason}: {e}")]),
    }
    let mut problems = Vec::new();
    for extension in EXTENSIONS {
        let file = name.file_name(extension);
        if !out.join(&file).is_file() {
            problems.push(format!("missing: the harness wrote no {file}"));
        }
    }
    if !problems.is_empty() {
        return Err(problems);
    }
    match Shot::load(out, name) {
        Ok(shot) => {
            problems.extend(
                shot.problems(name)
                    .into_iter()
                    .map(|problem| format!("inconsistent: {problem}")),
            );
            if problems.is_empty() {
                return Ok(shot);
            }
        }
        Err(e) => problems.push(format!("unreadable: {e}")),
    }
    Err(problems)
}

/// The shot files of `app` in `out` that no harness declares.
fn undeclared_problems(
    out: &Path,
    app: &App,
    apps: &Apps,
    declared: &[Name],
) -> Result<Vec<String>, CaptureError> {
    let mut problems = Vec::new();
    let entries =
        std::fs::read_dir(out).map_err(|e| CaptureError::Directory(out.to_path_buf(), e))?;
    for entry in entries {
        let entry = entry.map_err(|e| CaptureError::Directory(out.to_path_buf(), e))?;
        let file = entry.file_name().to_string_lossy().into_owned();
        match Name::from_file_name(app, apps, &file) {
            None => {}
            Some(Ok(name)) if declared.contains(&name) => {}
            Some(_) => problems.push(format!("undeclared: {file} is no declared shot")),
        }
    }
    problems.sort();
    Ok(problems)
}

#[cfg(test)]
#[path = "capture_tests.rs"]
mod tests;

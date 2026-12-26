//! The shots checker: checks an app's shots against its design boards.
//! builds runs it as `builds shots …` (`main`), in the builds program; it
//! reads the repo it runs in, its design files and the `shots-` lines of its
//! `.shots` (drawing/src/settings.rs), and names no app.

mod backend;
mod before;
mod board_sizes;
mod capture;
mod cli;
mod compare;
pub mod compare_program;
mod component_files;
mod declared;
mod designs;
mod draws;
mod failing;
mod findings_file;
mod harness;
mod lint;
mod lists;
mod pairs;
pub mod program;
mod recheck;
mod report;
mod selection;
mod shots;
pub mod shots_test;
mod states;
mod verify;
mod web_picture;

pub use crate::board_sizes::entries as size_entries;
pub use crate::capture::takes_scene;
use crate::cli::{Action, Cli, Selection};
pub use crate::declared::{DeclarationFolders, Declared, declaration_folders, declared_scenes};
pub use crate::recheck::{ReferenceReport, ReportInputs};
pub use crate::report::{board_picture, shot_picture};
pub use crate::web_picture::{
    SETTLE_LIMIT as WEB_SETTLE_LIMIT, WebPage, WebPicture, WebPictureError, picture as web_picture,
};
use clap::Parser;
pub use drawing::element_list::Size;
use drawing::names::{self, App, Platform};
pub use drawing::names::{
    ComponentName, Name, NameError, Prefix, ScreenName, WRITTEN as CAPTURE_EXTENSIONS, selects,
};
pub use drawing::render::slots::CHROME_SLOTS_FOLDER;
pub use drawing::settings::preview_name_selector;
use drawing::settings::{self, Settings, SettingsError};
use drawing::{log, render};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// The pixels per point of <platform>'s shots, the scale at which a take
/// draws the platform's component boards.
pub fn shot_scale(platform: Platform) -> f64 {
    backend::of(platform).shot_scale()
}

/// The two versions of the checker that make a platform's runs. The capture
/// version is a hash of the files that draw a board and take that platform's
/// shots: a run's findings.json names it, so that a run compared again
/// (recheck.rs) keeps naming the version that made its pictures. The
/// comparison version is a hash of the files that compare a shot with its
/// board: a run's findings.json names it, and a run compares only with a run
/// of its own comparison version (before.rs).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Versions {
    pub capture: String,
    pub comparison: String,
}

/// Every version of the checker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckerVersions {
    /// A hash of the files that draw a board, which each board's hash names
    /// (drawing/src/design.rs).
    pub boards: String,
    /// Each platform's capture version.
    pub mac: String,
    pub ios: String,
    pub android: String,
    pub gpui: String,
    pub web: String,
    pub comparison: String,
}

impl CheckerVersions {
    /// The versions that make the runs of <platform>.
    pub fn of(&self, platform: Platform) -> Versions {
        Versions {
            capture: self.capture(platform).to_string(),
            comparison: self.comparison.clone(),
        }
    }

    fn capture(&self, platform: Platform) -> &str {
        match platform {
            Platform::Mac => &self.mac,
            Platform::Ios => &self.ios,
            Platform::Android => &self.android,
            Platform::Gpui => &self.gpui,
            Platform::Web => &self.web,
        }
    }

    /// The capture version a run's findings.json names, when the run's scenes
    /// are those of <platforms>: each platform's, joined by `+`.
    fn capture_of_run(&self, platforms: BTreeSet<Platform>) -> String {
        platforms
            .into_iter()
            .map(|platform| self.capture(platform))
            .collect::<Vec<_>>()
            .join("+")
    }
}

/// The versions of a program that runs a step of the checker on its own
/// (compare_program.rs, program.rs): each is the program's version
/// (`drawing::program_version`).
fn own_versions() -> Result<CheckerVersions, String> {
    let version = drawing::program_version()?;
    Ok(CheckerVersions {
        boards: version.clone(),
        mac: version.clone(),
        ios: version.clone(),
        android: version.clone(),
        gpui: version.clone(),
        web: version.clone(),
        comparison: version,
    })
}

/// The settings of the repo at <root> (`Settings::load`), refused when a
/// `shots-stage` line names an app whose own tests take its shots, which no
/// stage command serves.
fn load_settings(root: &Path) -> Result<Settings, String> {
    let settings = Settings::load(root).map_err(|e| e.to_string())?;
    refuse_stage_of_capturing_apps(&settings).map_err(|e| e.to_string())?;
    Ok(settings)
}

fn refuse_stage_of_capturing_apps(settings: &Settings) -> Result<(), SettingsError> {
    match settings
        .stage
        .iter()
        .find(|(app, _)| backend::of(app.platform).holds_capture_code())
    {
        Some((_, stage)) => Err(SettingsError::Line(
            stage.line.clone(),
            "names an app whose own tests take its shots",
        )),
        None => Ok(()),
    }
}

/// What builds runs the checker with.
pub struct Checker<'a> {
    /// The checker's versions, which builds computes (builds' build.rs).
    pub versions: &'a CheckerVersions,
    /// The cache folder, which builds keeps on its build volume (it holds
    /// pinned Chrome and the scratch folders the design system is built in),
    /// and the folder of the SF Mono files the boards' pages load.
    pub folders: &'a boards::Folders,
}

impl Selection {
    /// The apps the run takes shots of: those named with `--app`, else those
    /// the `--select` prefixes start with, else every app the settings
    /// declare shots of. Fails for a name that is no app of the settings.
    fn apps(&self, settings: &Settings) -> Result<Vec<App>, String> {
        let names: Vec<&str> = if !self.apps.is_empty() {
            self.apps.iter().map(String::as_str).collect()
        } else {
            self.prefixes.iter().map(Prefix::app).collect()
        };
        let mut apps = if names.is_empty() {
            settings.declaring_apps()
        } else {
            names
                .into_iter()
                .map(|name| {
                    settings.app(name).ok_or_else(|| {
                        format!(
                            "{name} is no app: .shots names an app with an `app` line, and mac, ios, android, gpui and web need none"
                        )
                    })
                })
                .collect::<Result<Vec<App>, String>>()?
        };
        apps.sort();
        apps.dedup();
        Ok(apps)
    }
}

fn capture_web(
    root: &Path,
    folders: &boards::Folders,
    settings: &Settings,
    declared: &[Declared],
    selection: &Selection,
    app: &App,
    out: &Path,
) -> Result<capture::Taken, capture::CaptureError> {
    let command = settings::of_app(&settings.stage, app).map(|stage| stage.command.as_slice());
    capture::web::capture(&capture::web::Job {
        root,
        command,
        declared,
        app,
        apps: &settings.apps,
        prefixes: &selection.prefixes,
        base: selection.base,
        out,
        settings,
        folders,
        deadline: render::chrome::DRAW_DEADLINE,
    })
}

/// The shots `selection` selects, each app's collected into the folder
/// `out_for` gives: a web app's from the pages its stage serves, any other's
/// from <taken>, the folder the app's shots test wrote. Returns the declared
/// shots the selection takes, those with no usable files, and those it leaves
/// out because they take the focus and the run was not given `--windows`.
fn capture(
    root: &Path,
    checker: &Checker,
    settings: &Settings,
    declared: &[Declared],
    selection: &Selection,
    taken: Option<&Path>,
    out_for: impl Fn(&App) -> PathBuf,
) -> Result<capture::Taken, String> {
    let mut all = capture::Taken {
        names: Vec::new(),
        not_taken: Vec::new(),
        failed: Vec::new(),
    };
    for app in &selection.apps(settings)? {
        let out = std::path::absolute(out_for(app)).map_err(|e| e.to_string())?;
        let one = if backend::of(app.platform).holds_capture_code() {
            let from = taken.ok_or_else(|| {
                format!(
                    "{} takes its shots inside its own tests: name the folder they wrote with --taken",
                    app.name
                )
            })?;
            capture::collect(
                from,
                declared,
                app,
                &settings.apps,
                &selection.prefixes,
                selection.windows,
                selection.base,
                &out,
            )
        } else {
            capture_web(root, checker.folders, settings, declared, selection, app, &out)
        }
        .map_err(|e| e.to_string())?;
        all.names.extend(one.names);
        all.not_taken.extend(one.not_taken);
        all.failed.extend(one.failed);
    }
    Ok(all)
}

/// A scene a run takes, as `builds shots scenes` prints it.
#[derive(serde::Serialize)]
pub struct Scene {
    pub name: Name,
    /// Whether the scene draws a component's preview row.
    pub component: bool,
    /// Whether the scene has a board to draw. A run reports a scene with none
    /// as a shot with no board, and draws nothing for it.
    pub board: bool,
    /// The pixels per point of the scene's shot, when the run was given the
    /// shots.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scale: Option<f64>,
}

/// The declarations and selection of an app's shots test. A take uses the
/// same selection to measure the boards and to check the combined outputs.
pub struct NativeTake {
    settings: Settings,
    declared: std::rc::Rc<[Declared]>,
    selection: Selection,
}

impl NativeTake {
    pub fn read(
        root: &Path,
        app: &App,
        declared: std::rc::Rc<[Declared]>,
        prefixes: Vec<Prefix>,
        windows: bool,
    ) -> Result<Self, String> {
        let settings = load_settings(root)?;
        let selection = Selection {
            apps: vec![app.name.clone()],
            prefixes,
            windows,
            base: false,
        };
        Ok(Self {
            settings,
            declared,
            selection,
        })
    }

    pub fn prefixes(&self) -> &[Prefix] {
        &self.selection.prefixes
    }

    /// Before capture, the requested scenes. With outputs, the scenes whose
    /// native files the checker collected and validated together.
    pub fn scenes(
        &self,
        root: &Path,
        checker: &Checker,
        taken: Option<&Path>,
    ) -> Result<Vec<Scene>, String> {
        let listing = scenes(
            root,
            checker.folders,
            &self.settings,
            &self.declared,
            &self.selection,
            taken,
        )?;
        // The report reads the captures again. Preserve the diagnosis from
        // this read even if a transient error clears before the report.
        capture::print_failed(&listing.failed);
        if !listing.errors.is_empty() {
            return Err(listing.errors.join("\n"));
        }
        Ok(listing.scenes)
    }

    pub fn sizes(
        &self,
        root: &Path,
        checker: &Checker,
        selected: &[Scene],
        drawings: &[PathBuf],
    ) -> Result<std::collections::BTreeMap<Name, Size>, String> {
        let names = selected
            .iter()
            .map(|scene| scene.name.clone())
            .collect::<Vec<_>>();
        board_sizes::measure(
            root,
            checker,
            &self.settings,
            &names,
            verify::Boards::Drawn(drawings),
        )
    }
}

/// The command lists usable scenes on stdout and diagnoses the rest on stderr.
struct SceneList {
    scenes: Vec<Scene>,
    failed: Vec<capture::Failed>,
    /// An error for the app as a whole, such as a missing stage command.
    errors: Vec<String>,
}

impl SceneList {
    fn print(&self) -> bool {
        println!(
            "{}",
            serde_json::to_string(&self.scenes).expect("the scenes are plain data")
        );
        capture::print_failed(&self.failed);
        for error in &self.errors {
            log::outcome(error);
        }
        self.failed.is_empty() && self.errors.is_empty()
    }
}

/// The scenes that <selection> takes, each with the scale of its shot in
/// <taken>, the folder the app's shots test wrote, when given one.
fn scenes(
    root: &Path,
    folders: &boards::Folders,
    settings: &Settings,
    declared: &[Declared],
    selection: &Selection,
    taken: Option<&Path>,
) -> Result<SceneList, String> {
    let previews = names::Previews::of(root)?;
    let scene = |(name, scale): (Name, Option<f64>)| -> Result<Scene, String> {
        Ok(Scene {
            component: matches!(name, Name::Component(_)),
            board: lint::has_board(root, &settings.preview_calls, &previews, &name)?,
            name,
            scale,
        })
    };
    // The scenes an app lists, each with the scale of its shot, and the
    // captures that failed.
    type Listed = (Vec<(Name, Option<f64>)>, Vec<capture::Failed>);
    let list_app = |app: &App| -> Result<Listed, String> {
        if taken.is_some() && !backend::of(app.platform).holds_capture_code() {
            let web = boards::in_scratch(&folders.cache, |out| {
                capture_web(root, folders, settings, declared, selection, app, out)
                    .map_err(|e| boards::Error::new(e.to_string()))
            })
            .map_err(|e| e.text())?;
            // Chrome takes the validated pages at its configured scale.
            let listed = web
                .names
                .into_iter()
                .map(|name| (name, Some(render::pages::SCALE)))
                .collect();
            return Ok((listed, web.failed));
        }
        let chosen = capture::taken(
            declared,
            app,
            &selection.prefixes,
            selection.windows,
            selection.base,
        )
        .map_err(|e| e.to_string())?;
        let Some(from) = taken else {
            let listed = chosen.names.into_iter().map(|name| (name, None)).collect();
            return Ok((listed, Vec::new()));
        };
        let mut listed = Vec::new();
        let taken = capture::inspect(from, declared, app, &settings.apps, chosen, |name| {
            match capture::read_scene(from, name) {
                Ok(shot) => {
                    listed.push((name.clone(), Some(shot.list.scale)));
                    Vec::new()
                }
                Err(problems) => problems,
            }
        })
        .map_err(|e| e.to_string())?;
        Ok((listed, taken.failed))
    };
    let mut scenes = Vec::new();
    let mut failed = Vec::new();
    let mut errors = Vec::new();
    for app in &selection.apps(settings)? {
        let checked = list_app(app).and_then(|(listed, problems)| {
            // A board that cannot be read leaves the failed captures listed.
            failed.extend(problems);
            listed
                .into_iter()
                .map(&scene)
                .collect::<Result<Vec<_>, _>>()
        });
        match checked {
            Ok(of_app) => scenes.extend(of_app),
            Err(why) => errors.push(format!("{}: {why}", app.name)),
        }
    }
    Ok(SceneList {
        scenes,
        failed,
        errors,
    })
}

/// The commit at the checkout's head.
fn commit(git: &boards::Git, root: &Path) -> Result<String, String> {
    let text = boards::git_text(
        git.at(root).args(["rev-parse", "--short=9", "HEAD"]),
        "name the head commit",
    )
    .map_err(|e| e.to_string())?;
    Ok(text.trim().to_string())
}

/// The repo the program runs in: git's top of <here>, its working directory.
fn repository_root(git: &boards::Git, here: &Path) -> Result<PathBuf, String> {
    let top = boards::git_text(
        git.at(here).args(["rev-parse", "--show-toplevel"]),
        "find the repo builds shots runs in",
    )
    .map_err(|e| e.to_string())?;
    Ok(PathBuf::from(top.trim()))
}

/// The header of the report of a run that took the shots <names> and tried
/// the shots its <outcome> lists as failed. The run's scenes are both, so
/// its capture version is that of their platforms: a run whose capture
/// failed before any shot is still a run of its platform.
fn header(
    versions: &CheckerVersions,
    names: &[Name],
    commit: String,
    base: Option<String>,
    outcome: &verify::Outcome,
) -> report::Header {
    let tried = names
        .iter()
        .chain(outcome.failed.iter().map(|failed| &failed.name));
    report::Header {
        capture_version: versions.capture_of_run(tried.map(Name::platform).collect()),
        version: versions.comparison.clone(),
        commit,
        base,
        runtime: outcome.runtime.clone(),
        chrome: format!("Chrome for Testing {}", render::chrome::PINNED),
    }
}

/// Prints the outcome, writes the report into `report_dir`, says where and,
/// in CI, writes the step summary. True when nothing fails.
fn finish(
    outcome: &verify::Outcome,
    header: &report::Header,
    report_dir: &Path,
) -> Result<bool, String> {
    let passed = write_report(outcome, header, report_dir)?;
    drawing::log::note(format_args!(
        "report at {}",
        report_dir.join("index.html").display()
    ));
    Ok(passed)
}

/// `finish` for a caller that moves the report, which says where it ends
/// up: the comparing program, whose report folder is its Bazel action's.
fn write_report(
    outcome: &verify::Outcome,
    header: &report::Header,
    report_dir: &Path,
) -> Result<bool, String> {
    verify::print(outcome, header.base.as_deref(), &header.commit);
    report::write(report_dir, outcome, header)?;
    if let Some(summary) = std::env::var_os("GITHUB_STEP_SUMMARY") {
        use std::io::Write;
        let mut file = std::fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open(&summary)
            .map_err(|e| format!("cannot open the step summary: {e}"))?;
        file.write_all(report::summary(outcome, header).as_bytes())
            .map_err(|e| format!("cannot write the step summary: {e}"))?;
    }
    Ok(outcome.passed())
}

fn run(checker: &Checker, git: &boards::Git, here: &Path, action: Action) -> Result<bool, String> {
    let root = repository_root(git, here)?;
    let settings = load_settings(&root)?;
    let read_declared = || declared::read(&root, &settings.declared).map_err(|e| e.to_string());
    match action {
        Action::Run {
            selection,
            before,
            added,
            taken,
            into,
        } => {
            let before = match before.as_slice() {
                [] => None,
                [first, rest @ ..] => {
                    let mut runs = Vec::new();
                    for path in std::iter::once(first).chain(rest) {
                        let run = before::Before::load(path, &checker.versions.comparison)?;
                        drawing::log::note(format_args!(
                            "comparing with the run of {} ({})",
                            run.commit(),
                            path.display()
                        ));
                        runs.push(run);
                    }
                    let first = runs.remove(0);
                    Some(before::Before::merge(first, runs))
                }
            };
            let declared = read_declared()?;
            let added: BTreeSet<String> = added.into_iter().collect();
            capture::check_added(&declared, &added).map_err(|e| e.to_string())?;
            let shots = into.unwrap_or_else(|| root.join("shots"));
            let taken = capture(
                &root,
                checker,
                &settings,
                &declared,
                &selection,
                taken.as_deref(),
                |app| shots.join(&app.name),
            )?;
            let outcome = verify::verify(verify::Verification {
                root: &root,
                settings: &settings,
                names: &taken.names,
                not_taken: &taken.not_taken,
                failed: &taken.failed,
                declared: &declared,
                shots_for: &|app| shots.join(&app.name),
                pairs: verify::Pairs::Draw {
                    checker,
                    out: &shots,
                },
                comparison: match (&before, selection.base) {
                    (Some(_), true) => unreachable!("clap refuses --base with --before"),
                    (Some(before), false) => verify::Comparison::Before(before),
                    (None, true) => verify::Comparison::Base,
                    (None, false) => verify::Comparison::Nothing,
                },
                added: &added,
            })?;
            let base = before.as_ref().map(|b| b.commit().to_string());
            let header = header(
                checker.versions,
                &taken.names,
                commit(git, &root)?,
                base,
                &outcome,
            );
            finish(&outcome, &header, &shots.join("report"))
        }
        Action::BoardSizes { selection, boards } => {
            let declared = read_declared()?;
            let mut names = Vec::new();
            for app in &selection.apps(&settings)? {
                let taken = capture::taken(
                    &declared,
                    app,
                    &selection.prefixes,
                    selection.windows,
                    selection.base,
                )
                .map_err(|e| e.to_string())?;
                names.extend(taken.names);
            }
            println!(
                "{}",
                board_sizes::entries(&board_sizes::measure(
                    &root,
                    checker,
                    &settings,
                    &names,
                    if boards.is_empty() {
                        verify::Boards::Draw
                    } else {
                        verify::Boards::Drawn(&boards)
                    }
                )?)
            );
            Ok(true)
        }
        Action::Scenes { selection, taken } => {
            let declared = read_declared()?;
            let listing = scenes(
                &root,
                checker.folders,
                &settings,
                &declared,
                &selection,
                taken.as_deref(),
            )?;
            Ok(listing.print())
        }
        Action::Check { shots, out, sha } => {
            let declared = read_declared()?;
            let names: Vec<Name> = declared.iter().map(|d| d.name.clone()).collect();
            for app in &settings.declaring_apps() {
                let wanted: Vec<Name> = names.iter().filter(|n| n.app() == app).cloned().collect();
                capture::check_complete(&shots, app, &settings.apps, &wanted, &names)
                    .map_err(|e| e.to_string())?;
            }
            let outcome = verify::verify(verify::Verification {
                root: &root,
                settings: &settings,
                names: &names,
                not_taken: &[],
                failed: &[],
                declared: &declared,
                shots_for: &|_| shots.clone(),
                pairs: verify::Pairs::Draw { checker, out: &out },
                comparison: verify::Comparison::Nothing,
                added: &Default::default(),
            })?;
            let header = header(checker.versions, &names, sha, None, &outcome);
            finish(&outcome, &header, &out)
        }
        Action::Lint => {
            let declared = read_declared()?;
            let previews = names::Previews::of(&root)?;
            let problems = lint::problems(&root, &settings.preview_calls, &previews, &declared);
            for problem in &problems {
                drawing::log::note(&problem.sentence);
            }
            let design_only = component_files::design_only_problems(&root, &previews, &settings)?;
            for problem in &design_only {
                drawing::log::note(problem);
            }
            Ok(problems.is_empty() && design_only.is_empty())
        }
        Action::Components { components } => {
            let declared = read_declared()?;
            let previews = names::Previews::of(&root)?;
            let listing = component_files::list(&root, &previews, &settings, &declared)?;
            component_files::check_names(&listing, &components)?;
            for line in component_files::lines(&listing, &components) {
                drawing::log::outcome(line);
            }
            Ok(true)
        }
        Action::States(args) => states::command(checker, git, &root, args),
        Action::Draws(args) => draws::command(checker, git, &root, args),
        Action::Version | Action::Harness { .. } | Action::Designs(_) => {
            unreachable!("`main` runs these before it reads a repo's settings")
        }
        Action::Runtime => {
            let checked = render::runtime::check(&root).map_err(|e| e.to_string())?;
            drawing::log::note(format_args!(
                "runtime {}: {}",
                checked.copy.sha256, checked.said
            ));
            Ok(true)
        }
    }
}

/// Writes the harness of the platform <platform> names into <into>
/// (harness.rs). `builds shots harness` and the `shots-harness` program call
/// it.
pub fn write_harness(platform: &str, into: &Path) -> Result<(), String> {
    let harness = names::Platform::parse(platform)
        .and_then(|platform| backend::of(platform).harness())
        .ok_or_else(|| {
            format!(
                "the checker holds no harness for {platform}: it holds mac's, ios's and android's"
            )
        })?;
    harness.write_bundle(into).map_err(|e| e.to_string())
}

/// Runs `builds shots <args>`: parses <args>, the words after `builds
/// shots`, and runs the command they name. Returns whether the command
/// passed, after it printed why not. Prints clap's usage and exits the
/// process when <args> name no command.
pub fn main(checker: &Checker, git: &boards::Git, args: &[String]) -> bool {
    let versions = || Ok(checker.versions.clone());
    command("builds shots", versions, checker.folders, git, args)
}

/// Runs the command <args> name, as `main` does, with usage that names the
/// program <program>. <versions> gives the checker's versions, which `designs`
/// does not read: it draws again after each save of a board, and a program's
/// own version takes a hash of its executable.
fn command(
    program: &str,
    versions: impl FnOnce() -> Result<CheckerVersions, String>,
    folders: &boards::Folders,
    git: &boards::Git,
    args: &[String],
) -> bool {
    let cli = Cli::parse_from(std::iter::once(program).chain(args.iter().map(String::as_str)));
    let outcome = match cli.action {
        Action::Designs(args) => std::env::current_dir()
            .map_err(|e| format!("cannot read the working directory: {e}"))
            .and_then(|here| {
                let root = repository_root(git, &here)?;
                let repo = designs::Repo {
                    git,
                    root: &root,
                    folders,
                };
                designs::command(args, &here, repo)
            }),
        action => versions().and_then(|versions| {
            let checker = Checker {
                versions: &versions,
                folders,
            };
            checked(&checker, git, action)
        }),
    };
    outcome.unwrap_or_else(|message| {
        drawing::log::note(message);
        false
    })
}

/// Runs <action>, a command that reads the checker's versions.
fn checked(checker: &Checker, git: &boards::Git, action: Action) -> Result<bool, String> {
    match action {
        Action::Version => {
            println!("boards {}", checker.versions.boards);
            for platform in Platform::ALL {
                println!(
                    "capture {} {}",
                    platform.word(),
                    checker.versions.capture(platform)
                );
            }
            println!("comparison {}", checker.versions.comparison);
            Ok(true)
        }
        Action::Harness { platform, into } => write_harness(&platform, &into).map(|()| true),
        action => std::env::current_dir()
            .map_err(|e| format!("cannot read the working directory: {e}"))
            .and_then(|here| run(checker, git, &here, action)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use drawing::names::Apps;

    fn parse(args: &[&str]) -> Result<Cli, clap::Error> {
        Cli::try_parse_from(std::iter::once("builds shots").chain(args.iter().copied()))
    }

    #[test]
    fn a_stage_serves_the_pages_of_a_web_app_alone() {
        let settings = Settings::parse("shots-stage web ./serve.sh {shot}\n").unwrap();
        assert_eq!(refuse_stage_of_capturing_apps(&settings), Ok(()));
        let settings = Settings::parse("shots-stage mac ./x.sh\n").unwrap();
        assert_eq!(
            refuse_stage_of_capturing_apps(&settings),
            Err(SettingsError::Line(
                "shots-stage mac ./x.sh".to_string(),
                "names an app whose own tests take its shots"
            ))
        );
    }

    #[test]
    fn a_scene_list_fails_on_a_preview_it_cannot_read() {
        let repo = tempfile::tempdir().unwrap();
        let preview = repo.path().join("design/system/components/MacRow");
        std::fs::create_dir_all(&preview).unwrap();
        // Bytes that are no UTF-8, which no user can read as text.
        std::fs::write(preview.join("preview.html"), [0xff, 0xfe]).unwrap();
        std::fs::create_dir(repo.path().join("Shots")).unwrap();
        std::fs::write(
            repo.path().join("Shots/Shots.swift"),
            "ShotScene(id: \"mac.component.row.label\", frame: .sheet) { }\n\
             ShotScene(id: \"mac.welcome.a\", frame: .sheet) { }",
        )
        .unwrap();
        // One scene's capture left a shot and the other's failed.
        let taken = tempfile::tempdir().unwrap();
        let name = Name::parse("mac.component.row.label", &Apps::default()).unwrap();
        let list = shots::tests::LIST.replace("mac.welcome.a", &name.to_string());
        shots::tests::write_pair(taken.path(), &name, &list, 800, 380);
        std::fs::write(
            taken.path().join("mac.welcome.a@macos.failed"),
            "the scene did not settle",
        )
        .unwrap();
        let settings = Settings::parse("shots-declared mac Shots\n").unwrap();
        let declared = declared::read(repo.path(), &settings.declared).unwrap();
        let selection = Selection {
            apps: Vec::new(),
            prefixes: Vec::new(),
            windows: false,
            base: false,
        };
        let folders = drawing::render::fixture::folders();
        let listing = scenes(
            repo.path(),
            &folders,
            &settings,
            &declared,
            &selection,
            Some(taken.path()),
        )
        .unwrap();
        assert!(listing.scenes.is_empty());
        let [failed] = &listing.failed[..] else {
            panic!("one failed capture: {}", listing.failed.len());
        };
        assert_eq!(failed.name.to_string(), "mac.welcome.a");
        let [error] = &listing.errors[..] else {
            panic!("one error: {:?}", listing.errors);
        };
        assert!(
            error.contains("cannot read design/system/components/MacRow/preview.html"),
            "{error}"
        );
    }

    #[test]
    fn a_run_names_the_merge_base_s_own_run_or_a_before_run_never_both() {
        assert!(parse(&["run", "--base"]).is_ok());
        assert!(parse(&["run", "--before", "findings.json"]).is_ok());
        let error = parse(&["run", "--base", "--before", "findings.json"])
            .err()
            .expect("clap refuses the two flags together");
        assert_eq!(error.kind(), clap::error::ErrorKind::ArgumentConflict);
    }

    #[test]
    fn a_run_refuses_an_added_scene_that_no_shot_declares() {
        let repo = tempfile::tempdir().unwrap();
        std::fs::write(repo.path().join(".shots"), "shots-declared mac Shots\n").unwrap();
        std::fs::create_dir(repo.path().join("Shots")).unwrap();
        std::fs::write(
            repo.path().join("Shots/Shots.swift"),
            r#"welcomeWindow("mac.welcome.a")"#,
        )
        .unwrap();
        let git = boards::Git::find().unwrap();
        let initialized = git.at(repo.path()).arg("init").output().unwrap();
        assert!(initialized.status.success(), "{initialized:?}");
        let versions = CheckerVersions {
            boards: String::new(),
            mac: String::new(),
            ios: String::new(),
            android: String::new(),
            gpui: String::new(),
            web: String::new(),
            comparison: String::new(),
        };
        let folders = drawing::render::fixture::folders();
        let checker = Checker {
            versions: &versions,
            folders: &folders,
        };
        let cli = parse(&["run", "--added", "mac.welcome.a", "--added", "mac.welcom.b"]).unwrap();
        let error = run(&checker, &git, repo.path(), cli.action).unwrap_err();
        assert_eq!(
            error,
            "the added scene 'mac.welcom.b' names no declared shot"
        );
    }

    /// A merge base whose capture fails to build writes no shot, and its run
    /// is still a run of the platform: builds keys the runs it compares with
    /// on the platform's capture version, which the findings.json names.
    #[test]
    fn a_run_whose_every_shot_failed_names_the_capture_version_of_their_platform() {
        let versions = CheckerVersions {
            boards: "b".to_string(),
            mac: "m".to_string(),
            ios: "i".to_string(),
            android: "a".to_string(),
            gpui: "g".to_string(),
            web: "w".to_string(),
            comparison: "k".to_string(),
        };
        let outcome = verify::Outcome {
            runtime: String::new(),
            checked: Vec::new(),
            problems: Vec::new(),
            lists: Default::default(),
            not_taken: Vec::new(),
            failed: vec![capture::Failed {
                name: Name::parse("ios.component.row.a", &Apps::default()).unwrap(),
                why: "missing: the harness wrote no ios.component.row.a@ios.png".to_string(),
            }],
            components: Default::default(),
        };
        let header = header(&versions, &[], "abc".to_string(), None, &outcome);
        assert_eq!(header.capture_version, "i");
    }

    #[test]
    fn a_run_takes_the_apps_it_names_or_its_prefixes_start_or_its_declared_lines_give() {
        let settings = Settings::parse(
            "app windows web\nshots-declared mac Shots\nshots-declared windows fixtures\n",
        )
        .unwrap();
        let selection = |apps: &[&str], prefixes: &[&str]| Selection {
            apps: apps.iter().map(|a| a.to_string()).collect(),
            prefixes: prefixes.iter().map(|p| Prefix::parse(p).unwrap()).collect(),
            windows: false,
            base: false,
        };
        let names = |selection: &Selection| -> Result<Vec<String>, String> {
            Ok(selection
                .apps(&settings)?
                .into_iter()
                .map(|app| app.name)
                .collect())
        };
        assert_eq!(names(&selection(&[], &[])).unwrap(), ["mac", "windows"]);
        assert_eq!(
            names(&selection(&[], &["windows.main."])).unwrap(),
            ["windows"]
        );
        assert_eq!(
            names(&selection(&["windows", "mac"], &["mac.a."])).unwrap(),
            ["mac", "windows"]
        );
        let error = names(&selection(&[], &["tv.main."])).unwrap_err();
        assert!(error.contains("tv is no app"), "{error}");
    }
}

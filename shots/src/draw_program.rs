//! `shots-draw`, the drawing program: the steps that an app repo's Bazel runs
//! as actions to draw the board pictures a shots take compares with
//! (rules.bzl), so that Bazel's action cache and its remote store keep each
//! picture by what it is drawn from.
//!
//! - `design-system` builds the design system the boards load, once for a
//!   take, from the repo's files.
//! - `prepare` copies, for a group of scenes, the files their pictures depend
//!   on (the files design.rs hashes) into a folder of their own: each screen's
//!   board and the parts it mounts, the canvas's frames of those boards, each
//!   component's preview, the runtime record, the settings and the built
//!   design system. The step reads every design file of the repo, and a draw
//!   reads only its folder, so an edit to one board changes the folder of its
//!   group alone and Bazel draws that group alone again.
//! - `prepare-groups` does the same for several groups in one run, which
//!   reads the repo's design files once and writes one folder for each
//!   group; the folders have the contents that one `prepare` run for each
//!   group gives.
//! - `draw` draws the boards of a prepared folder at one scale, each picture
//!   with its element list and hash (verify.rs `Boards::Drawn` reads them).
//!
//! The program's version, which each board's hash names, is a hash of the
//! program itself (`own_versions`).

use crate::design::{self, DesignSystem};
use crate::names::{Name, Previews};
use crate::render::chrome::Pages;
use crate::render::serve::Tree;
use crate::render::{self, Drawer, Scales, runtime};
use crate::settings::{self, Settings};
use clap::{Parser, Subcommand};
use std::path::{Path, PathBuf};

#[derive(Parser)]
#[command(name = "shots-draw")]
struct Cli {
    #[command(subcommand)]
    step: Step,
}

#[derive(Subcommand)]
enum Step {
    /// Build the design system the boards load from the repo's files in
    /// --root, into the folder --into.
    DesignSystem {
        #[arg(long)]
        root: PathBuf,
        /// The build volume, whose caches hold the scratch folders the
        /// design system is built in.
        #[arg(long)]
        volume: PathBuf,
        #[arg(long)]
        into: PathBuf,
    },
    /// Copy what the pictures of the named scenes depend on from the repo's
    /// files in --root, with the design system that `design-system` built,
    /// into the folder --into.
    Prepare {
        #[arg(long)]
        root: PathBuf,
        #[arg(long)]
        design_system: PathBuf,
        /// A scene, such as mac.welcome.first-run; repeat for several.
        #[arg(long = "name")]
        names: Vec<String>,
        #[arg(long)]
        into: PathBuf,
    },
    /// Copy what the pictures of each group of scenes depend on, as `prepare`
    /// does for one group, into the group's own folder. --groups is a JSON
    /// file: a list of {"names": [scene, ...], "into": folder}.
    PrepareGroups {
        #[arg(long)]
        root: PathBuf,
        #[arg(long)]
        design_system: PathBuf,
        #[arg(long)]
        groups: PathBuf,
    },
    /// Draw the boards of the named scenes from the folder `prepare` wrote,
    /// at --scale pixels per point, into the folder --into.
    Draw {
        #[arg(long)]
        root: PathBuf,
        /// The build volume, whose caches hold the pinned Chrome.
        #[arg(long)]
        volume: PathBuf,
        #[arg(long)]
        scale: f64,
        #[arg(long = "name")]
        names: Vec<String>,
        #[arg(long)]
        into: PathBuf,
    },
}

/// The folder of a prepared folder that holds the built design system.
const DESIGN_SYSTEM: &str = ".design-system";

/// Runs `shots-draw <args>`; true when the step did its work, after it
/// printed why not.
pub fn main(args: &[String]) -> bool {
    let cli = Cli::parse_from(std::iter::once("shots-draw").chain(args.iter().map(String::as_str)));
    let done = match cli.step {
        Step::DesignSystem { root, volume, into } => design_system(&root, &volume, &into),
        Step::Prepare {
            root,
            design_system,
            names,
            into,
        } => prepare(&root, &design_system, &names, &into),
        Step::PrepareGroups {
            root,
            design_system,
            groups,
        } => read_groups(&groups).and_then(|groups| prepare_groups(&root, &design_system, &groups)),
        Step::Draw {
            root,
            volume,
            scale,
            names,
            into,
        } => draw(&root, &volume, scale, &names, &into),
    };
    done.map(|()| true).unwrap_or_else(|message| {
        crate::log::note(message);
        false
    })
}

/// The folders of the build volume <volume> that the drawing uses: the
/// checker's cache, as builds gives it (builds' shots_program.rs), and the SF
/// Mono files of Terminal.app.
pub(crate) fn folders(volume: &Path) -> boards::Folders {
    boards::Folders {
        cache: volume.join("caches").join("builds-shots"),
        fonts: Some(PathBuf::from(boards::fonts::TERMINAL_FONTS)),
        volume: volume.to_path_buf(),
    }
}

fn design_system(root: &Path, volume: &Path, into: &Path) -> Result<(), String> {
    DesignSystem::of(root, &folders(volume))
        .map_err(|e| e.to_string())?
        .write(into)
}

/// The scenes <names> of the repo at <root>, by its settings.
pub(crate) fn parse_names(root: &Path, names: &[String]) -> Result<(Settings, Vec<Name>), String> {
    let settings = Settings::load(root).map_err(|e| e.to_string())?;
    let parsed = parse_names_by(&settings, names)?;
    Ok((settings, parsed))
}

/// The scenes <names>, by <settings>.
fn parse_names_by(settings: &Settings, names: &[String]) -> Result<Vec<Name>, String> {
    names
        .iter()
        .map(|name| Name::parse(name, &settings.apps).map_err(|e| e.to_string()))
        .collect()
}

/// Copies the file <relative> of <root> to the same place in <into>; with
/// <optional>, a file <root> lacks copies nothing.
fn copy(root: &Path, into: &Path, relative: &str, optional: bool) -> Result<(), String> {
    let (from, to) = (root.join(relative), into.join(relative));
    if optional && !from.exists() {
        return Ok(());
    }
    if let Some(folder) = to.parent() {
        std::fs::create_dir_all(folder)
            .map_err(|e| format!("cannot prepare {}: {e}", folder.display()))?;
    }
    std::fs::copy(&from, &to)
        .map(|_| ())
        .map_err(|e| format!("cannot copy {} to {}: {e}", from.display(), to.display()))
}

/// A group of scenes and the folder to prepare for it.
#[derive(serde::Deserialize)]
pub(crate) struct Group {
    pub(crate) names: Vec<String>,
    pub(crate) into: PathBuf,
}

fn read_groups(file: &Path) -> Result<Vec<Group>, String> {
    let text = std::fs::read(file).map_err(|e| format!("cannot read {}: {e}", file.display()))?;
    serde_json::from_slice(&text)
        .map_err(|e| format!("{} does not list groups: {e}", file.display()))
}

fn prepare(root: &Path, design_system: &Path, names: &[String], into: &Path) -> Result<(), String> {
    let group = Group {
        names: names.to_vec(),
        into: into.to_path_buf(),
    };
    prepare_groups(root, design_system, std::slice::from_ref(&group))
}

/// Prepares each of <groups> from the repo at <root>. The settings, the
/// previews, the canvas and the design system are read once.
fn prepare_groups(root: &Path, design_system: &Path, groups: &[Group]) -> Result<(), String> {
    let settings = Settings::load(root).map_err(|e| e.to_string())?;
    let previews = Previews::of(root)?;
    let canvas_path = root.join(boards::CANVAS);
    let canvas: serde_json::Value = serde_json::from_slice(
        &std::fs::read(&canvas_path)
            .map_err(|e| format!("cannot read {}: {e}", canvas_path.display()))?,
    )
    .map_err(|e| format!("{} is not valid canvas.json: {e}", canvas_path.display()))?;
    let Some(all_frames) = canvas["boards"].as_object() else {
        return Err(format!("{} lists no boards", canvas_path.display()));
    };
    let design = DesignSystem::read(design_system, None)?;
    for group in groups {
        prepare_group(
            root, &settings, &previews, &canvas, all_frames, &design, group,
        )?;
    }
    Ok(())
}

fn prepare_group(
    root: &Path,
    settings: &Settings,
    previews: &Previews,
    canvas: &serde_json::Value,
    all_frames: &serde_json::Map<String, serde_json::Value>,
    design: &DesignSystem,
    Group { names, into }: &Group,
) -> Result<(), String> {
    let names = parse_names_by(settings, names)?;
    // A repo with no settings draws with the defaults, and one with no
    // runtime record with the newest runtime copy (runtime.rs), so the
    // folder lacks them as the repo does.
    copy(root, into, settings::FILE, true)?;
    copy(root, into, runtime::LIVE_RECORD, true)?;
    // Scenes of one group share files, such as the preview of a component's
    // rows and a board that several screens mount, and each is copied once.
    let mut boards = std::collections::BTreeSet::new();
    let mut files = std::collections::BTreeSet::new();
    for name in &names {
        match name {
            Name::Screen(_) => {
                let reached =
                    design::reached(root, &name.to_string()).map_err(|e| e.to_string())?;
                boards.insert(name.to_string());
                files.extend(reached.keys().map(|part| boards::board_path(part)));
            }
            Name::Component(component) => {
                files.insert(boards::preview::preview_path(
                    &component.component(previews),
                ));
            }
        }
    }
    for file in &files {
        copy(root, into, file, false)?;
    }
    // The canvas's design system and the frames of the group's screens: the
    // frames of other boards change no picture of the group.
    let frames: serde_json::Map<String, serde_json::Value> = all_frames
        .iter()
        .filter(|(file, _)| {
            file.strip_suffix(boards::BOARD_SUFFIX)
                .is_some_and(|board| boards.contains(board))
        })
        .map(|(file, frame)| (file.clone(), frame.clone()))
        .collect();
    let reduced = serde_json::json!({
        "designSystems": canvas["designSystems"],
        "boards": frames,
    });
    let canvas_into = into.join(boards::CANVAS);
    if let Some(folder) = canvas_into.parent() {
        std::fs::create_dir_all(folder)
            .map_err(|e| format!("cannot prepare {}: {e}", folder.display()))?;
    }
    std::fs::write(&canvas_into, reduced.to_string())
        .map_err(|e| format!("cannot write {}: {e}", canvas_into.display()))?;
    design.write(&into.join(DESIGN_SYSTEM))
}

fn draw(
    root: &Path,
    volume: &Path,
    scale: f64,
    names: &[String],
    into: &Path,
) -> Result<(), String> {
    let (settings, names) = parse_names(root, names)?;
    let folders = folders(volume);
    let runtime = runtime::check(root).map_err(|e| e.to_string())?;
    let design = DesignSystem::read(&root.join(DESIGN_SYSTEM), folders.fonts.clone())?;
    let previews = Previews::of(root)?;
    let scales: Scales = names.into_iter().map(|name| (name, scale)).collect();
    let versions = crate::own_versions()?;
    let hashes = render::hashes(
        root,
        &scales,
        &previews,
        &design,
        runtime.copy.sha256,
        &versions.boards,
        &settings,
    )?;
    Drawer {
        tree: Tree {
            root,
            design: &design,
            runtime: runtime.copy.text,
        },
        settings: &settings,
        previews: &previews,
        folders: &folders,
        // The step is a Bazel action, which asks its worker for the cores of
        // the page it draws (rules.bzl, `_DRAWING_CORES`).
        pages: Pages::OfAction,
    }
    .boards_into(&hashes, &scales, into)
}

#[cfg(test)]
#[path = "draw_program_tests.rs"]
mod tests;

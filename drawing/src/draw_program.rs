//! `shots-draw`, the drawing program: the steps that an app repo's Bazel runs
//! as actions to draw the board pictures a shots take compares with
//! (rules.bzl), so that Bazel's action cache and its remote store keep each
//! picture by what it is drawn from.
//!
//! - `design-system` builds the design system the boards load, once for a
//!   take, from the repo's files.
//! - `prepare` copies, for a group of scenes, what their pictures depend on
//!   (what design.rs hashes) into a folder of their own: each screen's board
//!   and the parts it mounts, the sizes of those boards, each component's
//!   preview, the runtime record, the settings that drawing reads and the part
//!   of the built design system that the group's pages draw with (part.rs). The
//!   step reads every design file of the repo, and a draw reads only its
//!   folder, so an edit changes the folders of the groups that draw what it
//!   changed, and Bazel draws those groups again and no other.
//! - `prepare-groups` does the same for several groups in one run, which
//!   reads the repo's design files once and writes one folder for each
//!   group; the folders have the contents that one `prepare` run for each
//!   group gives.
//! - `draw` draws the boards of a prepared folder at one scale, each picture
//!   with its element list and hash (shots/src/verify.rs `Boards::Drawn` reads them).
//!   On a Mac it draws in the Chrome it downloads into the build volume, and
//!   its pages load the SF Mono files of Terminal.app. On Linux it draws in the
//!   Chrome it is given, with no font of the machine, and fails a board that
//!   draws a character from a font the page did not load
//!   (render/own_fonts.rs).
//!
//! The program's version, which each board's hash names, is a hash of the
//! program itself (`program_version`).

use crate::design::{self, DesignSystem, Frame};
use crate::names::{Name, Previews};
use crate::part::Sources;
use crate::render::chrome::given::Given;
use crate::render::chrome::{ChromeBuild, Pages};
use crate::render::serve::Tree;
use crate::render::{self, Drawer, Scales, runtime};
use crate::settings::{self, Settings};
use clap::{Parser, Subcommand};
use std::collections::{BTreeMap, BTreeSet};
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
        /// The Python that runs the design system's build-bundle.py.
        #[arg(long)]
        python: PathBuf,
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
        /// The build volume, whose caches hold the pinned Chrome that the
        /// step downloads, on a Mac.
        #[arg(long, required_unless_present = "chrome", conflicts_with = "chrome")]
        volume: Option<PathBuf>,
        /// The pinned Chrome to draw in, on Linux.
        #[arg(long, requires_all = ["chrome_libraries", "last_resort_font"])]
        chrome: Option<PathBuf>,
        /// The folder of the libraries that --chrome loads.
        #[arg(long, requires = "chrome")]
        chrome_libraries: Option<PathBuf>,
        /// The only font --chrome finds beside those its pages load, which a
        /// character that no font of a page has draws from.
        #[arg(long, requires = "chrome")]
        last_resort_font: Option<PathBuf>,
        #[arg(long)]
        scale: f64,
        #[arg(long = "name")]
        names: Vec<String>,
        #[arg(long)]
        into: PathBuf,
    },
}

/// The folder of a prepared folder that holds its part of the built design
/// system.
const DESIGN_SYSTEM: &str = ".design-system";

/// Runs `shots-draw <args>`; true when the step did its work, after it
/// printed why not.
pub fn main(args: &[String]) -> bool {
    let cli = Cli::parse_from(std::iter::once("shots-draw").chain(args.iter().map(String::as_str)));
    let done = match cli.step {
        Step::DesignSystem { root, python, into } => design_system(&root, &python, &into),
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
            chrome,
            chrome_libraries,
            last_resort_font,
            scale,
            names,
            into,
        } => {
            let browser = match (volume, chrome, chrome_libraries, last_resort_font) {
                (Some(volume), None, None, None) => Browser::Downloaded { volume },
                (None, Some(chrome), Some(libraries), Some(font)) => Browser::Given {
                    chrome,
                    libraries,
                    font,
                },
                _ => unreachable!("clap takes --volume, or --chrome with what it needs"),
            };
            draw(&root, &browser, scale, &names, &into)
        }
    };
    done.map(|()| true).unwrap_or_else(|message| {
        crate::log::note(message);
        false
    })
}

/// The Chrome a `draw` draws in.
enum Browser {
    /// The one it downloads into the build volume, on a Mac.
    Downloaded { volume: PathBuf },
    /// The one it is given, on Linux.
    Given {
        chrome: PathBuf,
        libraries: PathBuf,
        font: PathBuf,
    },
}

/// The folders of the build volume <volume> that a Mac's drawing and the
/// checker use: the checker's cache, as builds gives it (builds'
/// shots_program.rs), and the SF Mono files of Terminal.app.
pub fn folders(volume: &Path) -> boards::Folders {
    boards::Folders {
        cache: volume.join("caches").join("builds-shots"),
        fonts: Some(PathBuf::from(boards::fonts::TERMINAL_FONTS)),
        volume: volume.to_path_buf(),
    }
}

fn design_system(root: &Path, python: &Path, into: &Path) -> Result<(), String> {
    let python = std::path::absolute(python)
        .map_err(|e| format!("cannot find {}: {e}", python.display()))?;
    let scratch = tempfile::tempdir().map_err(|e| format!("cannot make a scratch folder: {e}"))?;
    DesignSystem::without_fonts(root, scratch.path(), &python)
        .map_err(|e| e.to_string())?
        .write(into)
}

/// The scenes <names> of the repo at <root>, by its settings.
pub fn parse_names(root: &Path, names: &[String]) -> Result<(Settings, Vec<Name>), String> {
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

/// Makes the folder that <file> goes in.
fn make_folder_of(file: &Path) -> Result<(), String> {
    let folder = file.parent().expect("a file of a folder has a parent");
    std::fs::create_dir_all(folder).map_err(|e| format!("cannot prepare {}: {e}", folder.display()))
}

/// Copies the file <relative> of <root> to the same place in <into>; with
/// <optional>, a file <root> lacks copies nothing.
fn copy(root: &Path, into: &Path, relative: &str, optional: bool) -> Result<(), String> {
    let (from, to) = (root.join(relative), into.join(relative));
    if optional && !from.exists() {
        return Ok(());
    }
    make_folder_of(&to)?;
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
/// previews, the canvas and the design system are read once, and the design
/// system is taken apart once.
fn prepare_groups(root: &Path, design_system: &Path, groups: &[Group]) -> Result<(), String> {
    let design = DesignSystem::read(design_system)?;
    let repo = Repo {
        root,
        settings: Settings::load(root).map_err(|e| e.to_string())?,
        previews: Previews::of(root)?,
        frames: design::canvas_frames(root).map_err(|e| e.to_string())?,
        design: Sources::of(&design),
    };
    groups
        .iter()
        .try_for_each(|group| prepare_group(&repo, group))
}

/// What the folders of groups are prepared from.
struct Repo<'a> {
    root: &'a Path,
    settings: Settings,
    previews: Previews,
    frames: BTreeMap<String, Frame>,
    design: Sources<'a>,
}

/// Writes <text> to the file <relative> of the folder <into>.
fn write(into: &Path, relative: &str, text: &str) -> Result<(), String> {
    let file = into.join(relative);
    make_folder_of(&file)?;
    std::fs::write(&file, text).map_err(|e| format!("cannot write {}: {e}", file.display()))
}

fn prepare_group(repo: &Repo<'_>, Group { names, into }: &Group) -> Result<(), String> {
    let root = repo.root;
    let names = parse_names_by(&repo.settings, names)?;
    // A repo with no settings draws with the defaults, and one with no
    // runtime record with the newest runtime copy (runtime.rs), so the
    // folder lacks them as the repo does.
    copy(root, into, runtime::LIVE_RECORD, true)?;
    let texts = design::page_texts(root, &names, &repo.previews, &repo.settings)
        .map_err(|e| e.to_string())?;
    let part = repo.design.reached(&texts);
    let settings = root.join(settings::FILE);
    if settings.exists() {
        let text = std::fs::read_to_string(&settings)
            .map_err(|e| format!("cannot read {}: {e}", settings.display()))?;
        let apps = names.iter().map(Name::app).collect();
        let lines = settings::drawing_lines(&text, &apps, |list| part.selector(list));
        write(into, settings::FILE, &lines)?;
    }
    // Scenes of one group share files, such as the preview of a component's
    // rows and a board that several screens mount, and each is copied once.
    let mut files = BTreeSet::new();
    for name in &names {
        files.extend(design::page_files(root, name, &repo.previews).map_err(|e| e.to_string())?);
    }
    for file in &files {
        copy(root, into, file, false)?;
    }
    // The sizes of the group's screens: where the canvas places them, and the
    // frames of other boards, change no picture of the group.
    let sizes: serde_json::Map<String, serde_json::Value> = names
        .iter()
        .map(Name::to_string)
        .filter_map(|name| {
            let frame = repo.frames.get(&name)?;
            let size = serde_json::json!({ "w": frame.w, "h": frame.h });
            Some((format!("{name}{}", boards::BOARD_SUFFIX), size))
        })
        .collect();
    let canvas = serde_json::json!({ "boards": sizes });
    write(into, boards::CANVAS, &canvas.to_string())?;
    part.design().write(&into.join(DESIGN_SYSTEM))
}

fn draw(
    root: &Path,
    browser: &Browser,
    scale: f64,
    names: &[String],
    into: &Path,
) -> Result<(), String> {
    let (settings, names) = parse_names(root, names)?;
    // What the build borrows lives as long as the drawing.
    let (downloaded, given);
    let (build, fonts) = match browser {
        Browser::Downloaded { volume } => {
            downloaded = folders(volume);
            let build = ChromeBuild::Downloaded {
                folders: &downloaded,
                // The step is a Bazel action, which asks its worker for the
                // cores of the page it draws (rules.bzl, `_DRAWING_CORES`).
                pages: Pages::OfAction,
            };
            (build, downloaded.fonts.clone())
        }
        Browser::Given {
            chrome,
            libraries,
            font,
        } => {
            given = Given::new(chrome, libraries, font)?;
            (ChromeBuild::Given(&given), None)
        }
    };
    let runtime = runtime::check(root).map_err(|e| e.to_string())?;
    let design = DesignSystem::read(&root.join(DESIGN_SYSTEM))?
        .with_fonts(fonts)
        .map_err(|e| e.to_string())?;
    let previews = Previews::of(root)?;
    let scales: Scales = names.into_iter().map(|name| (name, scale)).collect();
    let version = crate::program_version()?;
    let hashes = render::hashes(
        root,
        &scales,
        &previews,
        &design,
        runtime.copy.sha256,
        &version,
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
        build,
    }
    .boards_into(&hashes, &scales, into)
}

#[cfg(test)]
#[path = "draw_program_tests.rs"]
mod tests;

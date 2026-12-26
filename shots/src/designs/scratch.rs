//! The scratch view's files, and the list of the scratch boards. A scratch
//! board is a board that no commit holds,
//! `design/mocks/scratch.<name>.dc.html`, which each design repo's .gitignore
//! leaves out. A design session draws versions of a board on one, side by
//! side, and the person compares them in its view.
//!
//! `designs --scratch <board> --into <folder>` writes the view of one board of
//! a checkout: the board as the checkout's files draw it (`now/`), beside
//! origin/main's (`main/`), the sizes of their frames (`drawing.json`) and the
//! page that frames them (`index.html`, view.html). A server of the folder
//! draws it again after each save and tells the page, which loads the new
//! files in place. A scratch board is on no canvas, so the page sizes its
//! frame to what the board draws.

use std::path::Path;

use boards::{BOARD_SUFFIX, CANVAS, MOCKS, Source, board_name, canvas_size};
use serde::Serialize;
use url::Url;

use super::board::{Boards, Parts, page};
use super::system::System;
use super::{
    Repo, Result, board_files, canvas, fill, make_folder, script_json, swap, text, write_file,
};

const TEMPLATE: &str = include_str!("view.html");
const FRAMES_SCRIPT: &str = include_str!("frames.js");
const FRAMES_CSS: &str = include_str!("frames.css");

/// How a scratch board's name starts.
const SCRATCH_PREFIX: &str = "scratch.";

pub(super) fn is_scratch(name: &str) -> bool {
    name.starts_with(SCRATCH_PREFIX)
}

/// The size of the frame of a drawn side.
#[derive(Serialize, Clone, Copy)]
#[serde(untagged)]
enum Size {
    /// The size the canvas gives the board.
    Canvas { w: u64, h: u64 },
    /// The size the board draws, for a board on no canvas.
    Fit { fit: bool },
}

/// What drawing.json says of a side of the view.
#[derive(Serialize)]
#[serde(untagged)]
enum Frame<'a> {
    Drawn(Size),
    /// origin/main has no file of the board.
    Absent {
        absent: bool,
    },
    /// Why the side has no drawing.
    Failed {
        error: &'a str,
    },
}

#[derive(Serialize)]
struct Drawing<'a> {
    now: Frame<'a>,
    main: Frame<'a>,
}

/// What view.html shows.
#[derive(Serialize)]
struct View<'a> {
    checkout: String,
    top: String,
    board: &'a str,
    drawing: &'a Drawing<'a>,
}

/// One side of the view.
enum Side {
    Drawn {
        size: Size,
        parts: Parts,
    },
    /// origin/main has no file of the board.
    Absent,
    Failed {
        error: String,
    },
}

impl Side {
    fn frame(&self) -> Frame<'_> {
        match self {
            Side::Drawn { size, .. } => Frame::Drawn(*size),
            Side::Absent => Frame::Absent { absent: true },
            Side::Failed { error } => Frame::Failed { error },
        }
    }
}

/// The side of the board <name>, whose parts are <parts>, as <from> draws it.
fn drawn(from: &Source, name: &str, parts: Parts) -> Side {
    let size = || -> Result<Size> {
        let fit = Size::Fit { fit: true };
        if is_scratch(name) {
            return Ok(fit);
        }
        let index = canvas::parse(
            &from.read(CANVAS, "the canvas index").map_err(text)?,
            &from.label(CANVAS),
        )?;
        let file = format!("{name}{BOARD_SUFFIX}");
        if !canvas::boards(&index)?.contains_key(&file) {
            return Ok(fit);
        }
        let (w, h) = canvas_size(&index, &file).map_err(text)?;
        Ok(Size::Canvas { w, h })
    };
    match size() {
        Ok(size) => Side::Drawn { size, parts },
        Err(error) => Side::Failed { error },
    }
}

/// Writes the view of <board> of <repo>'s checkout into <into>, and returns why
/// each side that has no drawing has none. Fails for a board that neither the
/// checkout nor origin/main has.
pub(super) fn draw(into: &Path, repo: Repo, board: &str) -> Result<Vec<String>> {
    let name = board_name(board).map_err(text)?;
    let files = repo.files();
    let commit = repo.main_commit()?;
    let main = repo.commit(&commit);
    let now = Boards::new(files).parts(&name);
    let old = Boards::new(main).parts(&name);
    if matches!((&now, &old), (Ok(None), Ok(None))) {
        return Err(format!(
            "{name} is no file in {} or on origin/main",
            files.label(MOCKS)
        ));
    }
    let now = match now {
        Ok(Some(parts)) => drawn(&files, &name, parts),
        Ok(None) => Side::Failed {
            error: format!("{name} is no file in {}", files.label(MOCKS)),
        },
        Err(error) => Side::Failed { error },
    };
    let old = match old {
        Ok(Some(parts)) => drawn(&main, &name, parts),
        Ok(None) => Side::Absent,
        Err(error) => Side::Failed { error },
    };
    let sides = [("now", files, &now), ("main", main, &old)];
    let problems = sides
        .iter()
        .filter_map(|(_, _, side)| match side {
            Side::Failed { error } => Some(error.clone()),
            _ => None,
        })
        .collect();
    swap::replace(into, |folder| {
        for (side, from, shown) in &sides {
            if let Side::Drawn { parts, .. } = shown {
                let folder = folder.join(side);
                make_folder(&folder)?;
                System::read(from, repo.folders)?.write(&folder)?;
                write_file(&folder.join(format!("{name}.html")), page(parts))?;
            }
        }
        let drawing = Drawing {
            now: now.frame(),
            main: old.frame(),
        };
        write_file(&folder.join("drawing.json"), script_json(&drawing)?)?;
        let view = View {
            checkout: last_part(repo.root)?,
            top: repo.root.display().to_string(),
            board: &name,
            drawing: &drawing,
        };
        write_file(
            &folder.join("index.html"),
            fill(
                TEMPLATE,
                &[
                    ("FRAMES_CSS", FRAMES_CSS),
                    ("FRAMES", FRAMES_SCRIPT),
                    ("DATA", &script_json(&view)?),
                ],
            ),
        )
    })?;
    Ok(problems)
}

/// The name of a checkout: the last part of its path.
fn last_part(top: &Path) -> Result<String> {
    top.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .ok_or_else(|| format!("{} has no name", top.display()))
}

/// A scratch board of a checkout, or a file of the name whose board cannot be
/// named.
#[derive(Serialize)]
#[serde(untagged)]
enum Listed {
    Board {
        checkout: String,
        board: String,
        /// The address of the board's view on a server of the views.
        link: String,
    },
    Unnamed {
        checkout: String,
        file: String,
        error: String,
    },
}

/// The scratch boards of each checkout of <repo> that git lists, as JSON, by
/// checkout and file.
pub(super) fn list(repo: Repo) -> Result<String> {
    let listing = boards::git_text(
        repo.git
            .at(repo.root)
            .args(["worktree", "list", "--porcelain", "-z"]),
        "list the repo's checkouts",
    )
    .map_err(text)?;
    let mut tops: Vec<&Path> = listing
        .split('\0')
        .filter_map(|line| line.strip_prefix("worktree "))
        .map(Path::new)
        .collect();
    tops.sort_by_key(|top| top.file_name());
    let project = repo.name()?;
    let mut listed = Vec::new();
    for top in tops {
        let checkout = last_part(top)?;
        for file in files_in(top)? {
            listed.push(match board_name(&file) {
                Ok(board) => Listed::Board {
                    checkout: checkout.clone(),
                    link: view_link(&project, &checkout, &board),
                    board,
                },
                Err(error) => Listed::Unnamed {
                    checkout: checkout.clone(),
                    file,
                    error: error.text(),
                },
            });
        }
    }
    serde_json::to_string(&listed).map_err(|e| format!("writing the list: {e}"))
}

/// The address of the view of <board> of <checkout> on a server of the views.
/// A folder's name may hold what an address reads as its own, such as `#`.
fn view_link(project: &str, checkout: &str, board: &str) -> String {
    let mut url = Url::parse("http://server/design").expect("a fixed address parses");
    url.path_segments_mut()
        .expect("an http address has path segments")
        .extend([project, "scratch", checkout, board]);
    url.path().to_string()
}

/// The files of the scratch boards in the checkout at <top>, by name. A
/// checkout with no mocks, or whose folder is gone and that git still lists,
/// has none.
fn files_in(top: &Path) -> Result<Vec<String>> {
    match board_files(top) {
        Ok(mut files) => {
            files.retain(|file| is_scratch(file));
            Ok(files)
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(format!("listing {}: {error}", top.join(MOCKS).display())),
    }
}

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

use super::board::{Boards, Parts, page};
use super::system::System;
use super::{Repo, Result, canvas, fill, make_folder, script_json, swap, text, write_file};

const TEMPLATE: &str = include_str!("view.html");
const FRAMES_SCRIPT: &str = include_str!("frames.js");
const FRAMES_CSS: &str = include_str!("frames.css");

/// How a scratch board's name starts.
const SCRATCH_PREFIX: &str = "scratch.";

pub(super) fn is_scratch(name: &str) -> bool {
    name.starts_with(SCRATCH_PREFIX)
}

/// The frame of a side of the view.
#[derive(Serialize, Clone)]
#[serde(untagged)]
enum Frame {
    /// The size the canvas gives the board.
    Sized { w: u64, h: u64 },
    /// The size the board draws, for a board on no canvas.
    Fit { fit: bool },
    /// origin/main has no file of the board.
    Absent { absent: bool },
    /// Why the side has no drawing.
    Failed { error: String },
}

#[derive(Serialize)]
struct Drawing {
    now: Frame,
    main: Frame,
}

/// What view.html shows.
#[derive(Serialize)]
struct View<'a> {
    checkout: String,
    top: String,
    board: &'a str,
    drawing: &'a Drawing,
}

/// One side of the view: its frame, and its board's parts when it draws.
struct Side {
    frame: Frame,
    parts: Option<Parts>,
}

impl Side {
    fn failed(error: String) -> Side {
        Side {
            frame: Frame::Failed { error },
            parts: None,
        }
    }
}

/// The frame of the board <name>, whose parts are <parts>, as <from> draws it.
fn drawn(from: &Source, name: &str, parts: Parts) -> Side {
    let frame = || -> Result<Frame> {
        if is_scratch(name) {
            return Ok(Frame::Fit { fit: true });
        }
        let index = canvas::parse(
            &from.read(CANVAS, "the canvas index").map_err(text)?,
            &from.label(CANVAS),
        )?;
        let file = format!("{name}{BOARD_SUFFIX}");
        if !canvas::boards(&index)?.contains_key(&file) {
            return Ok(Frame::Fit { fit: true });
        }
        let (w, h) = canvas_size(&index, &file).map_err(text)?;
        Ok(Frame::Sized { w, h })
    };
    match frame() {
        Ok(frame) => Side {
            frame,
            parts: Some(parts),
        },
        Err(error) => Side::failed(error),
    }
}

/// Writes the view of <board> of <repo>'s checkout into <into>, and returns why
/// each side that has no drawing has none. Fails for a board that neither the
/// checkout nor origin/main has.
pub(super) fn draw(into: &Path, repo: Repo, board: &str) -> Result<Vec<String>> {
    let name = board_name(board).map_err(text)?;
    let files = repo.files();
    let main = repo.main()?;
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
        Ok(None) => Side::failed(format!("{name} is no file in {}", files.label(MOCKS))),
        Err(error) => Side::failed(error),
    };
    let old = match old {
        Ok(Some(parts)) => drawn(&main, &name, parts),
        Ok(None) => Side {
            frame: Frame::Absent { absent: true },
            parts: None,
        },
        Err(error) => Side::failed(error),
    };
    let sides = [("now", files, &now), ("main", main, &old)];
    let problems = sides
        .iter()
        .filter_map(|(_, _, side)| match &side.frame {
            Frame::Failed { error } => Some(error.clone()),
            _ => None,
        })
        .collect();
    swap::replace(into, |folder| {
        for (side, from, shown) in &sides {
            if let Some(parts) = &shown.parts {
                let folder = folder.join(side);
                make_folder(&folder)?;
                System::read(from, repo.folders)?.write(&folder)?;
                write_file(&folder.join(format!("{name}.html")), page(parts))?;
            }
        }
        let drawing = Drawing {
            now: now.frame.clone(),
            main: old.frame.clone(),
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
    let mut listed = Vec::new();
    for top in tops {
        let checkout = last_part(top)?;
        for file in files_in(top)? {
            listed.push(match board_name(&file) {
                Ok(board) => Listed::Board {
                    checkout: checkout.clone(),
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

/// The files of the scratch boards in the checkout at <top>, by name. A
/// checkout with no mocks, or whose folder is gone and that git still lists,
/// has none.
fn files_in(top: &Path) -> Result<Vec<String>> {
    let mocks = top.join(MOCKS);
    let listing = |e: std::io::Error| format!("listing {}: {e}", mocks.display());
    let entries = match std::fs::read_dir(&mocks) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(listing(error)),
    };
    let mut files = Vec::new();
    for entry in entries {
        let file = entry.map_err(listing)?.file_name();
        let file = file.to_string_lossy();
        if file.starts_with(SCRATCH_PREFIX) && file.ends_with(BOARD_SUFFIX) {
            files.push(file.into_owned());
        }
    }
    files.sort();
    Ok(files)
}

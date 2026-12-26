//! The page of the boards whose names start with a prefix, under the pages of
//! the canvas, then the scratch boards and the other boards that the canvas
//! does not place. A board that differs from origin/main stands beside
//! origin/main's (`main/`), and each board of the checkout is in `now/`. A
//! board differs when its file, a board that it mounts or the design system
//! does.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use boards::{CANVAS, MOCKS, Source, board_name};
use serde::Serialize;

use super::board::{Boards, Parts, page};
use super::canvas::Placement;
use super::scratch::is_scratch;
use super::system::System;
use super::{
    Repo, Result, board_files, canvas, count, fill, make_folder, script_json, swap, text,
    write_file,
};

const TEMPLATE: &str = include_str!("few.html");
const FRAMES_SCRIPT: &str = include_str!("frames.js");
const FRAMES_CSS: &str = include_str!("frames.css");

pub(super) struct Written {
    boards: usize,
    new: usize,
    different: usize,
    pub(super) problems: Vec<String>,
}

impl Written {
    /// The line that says how many boards the page has, and how many are not
    /// as on main.
    pub(super) fn counts(&self) -> String {
        let boards = count(self.boards, "board");
        match (self.new, self.different) {
            (0, 0) => format!("{boards}, all as on main"),
            (new, different) => {
                format!("{boards}, {new} of them new and {different} different from main")
            }
        }
    }
}

#[derive(Serialize)]
struct Data {
    title: String,
    groups: Vec<Group>,
}

#[derive(Serialize)]
struct Group {
    name: String,
    boards: Vec<Shown>,
}

/// How a board stands to origin/main's, and what each of its frames loads.
#[derive(Serialize)]
#[serde(tag = "beside", rename_all = "lowercase")]
enum Beside {
    /// The board's page, from the page of the boards.
    Same {
        file: String,
    },
    New {
        now: Side,
    },
    Differs {
        main: Side,
        now: Side,
    },
}

/// One side of a board: its page, or why it cannot be drawn.
#[derive(Serialize, Clone)]
#[serde(untagged)]
enum Side {
    Drawn { file: String },
    Failed { problem: String },
}

#[derive(Serialize)]
struct Shown {
    name: String,
    title: Option<String>,
    /// The size the canvas gives the board; without one its frame takes the
    /// size the board draws.
    size: Option<(u64, u64)>,
    #[serde(flatten)]
    beside: Beside,
}

/// Writes the page of the boards of <repo>'s checkout whose names start with
/// one of <prefixes> into <into>.
pub(super) fn write(into: &Path, repo: Repo, prefixes: &[String]) -> Result<Written> {
    let files = repo.files();
    let names = select(&names_in(repo.root)?, prefixes)?;
    let index = canvas::parse(
        &files.read(CANVAS, "the canvas index").map_err(text)?,
        &files.label(CANVAS),
    )?;
    let pages = canvas::pages(&index)?;
    let places: BTreeMap<&str, Placement> = canvas::placements(&index, pages[0].0)?
        .into_iter()
        .map(|place| (place.name, place))
        .collect();
    let commit = repo.main_commit()?;
    let main = repo.commit(&commit);
    let here_system = System::read(&files, repo.folders)?;
    let main_system = System::read(&main, repo.folders)?;
    let export = repo.export_mocks(&commit)?;
    let mut here = Boards::new(files);
    let mut there = Boards::exported(Source::Dir(export.path()), main);
    swap::replace(into, |folder| {
        let now_folder = folder.join("now");
        let main_folder = folder.join("main");
        make_folder(&now_folder)?;
        make_folder(&main_folder)?;
        here_system.write(&now_folder)?;
        let mut shown = BTreeMap::new();
        let mut problems = Vec::new();
        let mut main_pages = false;
        for name in &names {
            let now = here.parts(name).and_then(|parts| {
                parts.ok_or_else(|| format!("{name} is no file in {}", files.label(MOCKS)))
            });
            let old = there.parts(name);
            // Writes the page of a side into <side>, or says why it has none.
            let mut side = |side: &str, parts: std::result::Result<&Parts, &String>| {
                Ok::<_, String>(match parts {
                    Ok(parts) => {
                        let file = format!("{side}/{name}.html");
                        write_file(&folder.join(&file), page(parts))?;
                        Side::Drawn { file }
                    }
                    Err(problem) => {
                        problems.push(problem.clone());
                        Side::Failed {
                            problem: problem.clone(),
                        }
                    }
                })
            };
            let beside = match (&now, &old) {
                (now, Ok(None)) => Beside::New {
                    now: side("now", now.as_ref())?,
                },
                (Ok(now), Ok(Some(old))) if now == old && here_system == main_system => {
                    let file = format!("now/{name}.html");
                    write_file(&folder.join(&file), page(now))?;
                    Beside::Same { file }
                }
                (now, old) => {
                    let old = old
                        .as_ref()
                        .map(|parts| parts.as_ref().expect("a board main lacks is new"));
                    main_pages |= old.is_ok();
                    Beside::Differs {
                        main: side("main", old)?,
                        now: side("now", now.as_ref())?,
                    }
                }
            };
            let place = places.get(name.as_str());
            let size = match place.map(|place| place.at.as_ref().and(place.size.as_ref())) {
                Some(Ok(size)) => Some(*size),
                Some(Err(problem)) => {
                    problems.push(problem.clone());
                    None
                }
                None => None,
            };
            shown.insert(
                name.clone(),
                Shown {
                    name: name.clone(),
                    title: place.and_then(|place| place.title.clone()),
                    size,
                    beside,
                },
            );
        }
        if main_pages {
            main_system.write(&main_folder)?;
        }
        let new = shown
            .values()
            .filter(|b| matches!(b.beside, Beside::New { .. }))
            .count();
        let different = shown
            .values()
            .filter(|b| matches!(b.beside, Beside::Differs { .. }))
            .count();
        let boards = shown.len();
        let data = Data {
            title: format!("{} boards: {}", repo.name()?, prefixes.join(", ")),
            groups: groups(&pages, &places, shown)?,
        };
        write_file(
            &folder.join("index.html"),
            fill(
                TEMPLATE,
                &[
                    ("FRAMES_CSS", FRAMES_CSS),
                    ("FRAMES", FRAMES_SCRIPT),
                    ("DATA", &script_json(&data)?),
                ],
            ),
        )?;
        Ok(Written {
            boards,
            new,
            different,
            problems,
        })
    })
}

/// The names of the boards in the checkout at <root>.
fn names_in(root: &Path) -> Result<Vec<String>> {
    board_files(root)
        .map_err(|e| format!("listing {}: {e}", root.join(MOCKS).display()))?
        .iter()
        .map(|file| board_name(file).map_err(text))
        .collect()
}

/// The boards among <names> whose names start with one of <prefixes>. A
/// prefix that starts none is an error that names the closest board.
fn select(names: &[String], prefixes: &[String]) -> Result<BTreeSet<String>> {
    let mut selected = BTreeSet::new();
    for prefix in prefixes {
        let mut matching = names.iter().filter(|n| n.starts_with(prefix)).peekable();
        if matching.peek().is_none() {
            let closest = names.iter().min_by_key(|name| distance(prefix, name));
            return Err(match closest {
                Some(closest) => {
                    format!("no board's name starts with \"{prefix}\"; the closest is {closest}")
                }
                None => format!("{MOCKS} has no board"),
            });
        }
        selected.extend(matching.cloned());
    }
    Ok(selected)
}

/// How many characters to add, remove or change to make <prefix> the start of
/// <name>.
fn distance(prefix: &str, name: &str) -> usize {
    let name: Vec<char> = name.chars().collect();
    // Turning the empty start of <prefix> into each start of <name> adds its
    // characters.
    let mut row: Vec<usize> = (0..=name.len()).collect();
    for (i, wanted) in prefix.chars().enumerate() {
        let mut before = row[0];
        row[0] = i + 1;
        for (j, found) in name.iter().enumerate() {
            let changed = before + usize::from(wanted != *found);
            before = row[j + 1];
            row[j + 1] = changed.min(row[j] + 1).min(before + 1);
        }
    }
    row.into_iter().min().expect("the row has a first cell")
}

/// <shown> under the canvas pages that place them, in the order of their rows,
/// then the scratch boards and the boards on no page.
fn groups(
    pages: &[(&str, &str)],
    places: &BTreeMap<&str, Placement>,
    mut shown: BTreeMap<String, Shown>,
) -> Result<Vec<Group>> {
    let mut groups = Vec::new();
    for (id, name) in pages {
        let mut on: Vec<(&&str, (f64, f64))> = places
            .iter()
            .filter(|(board, place)| place.page == *id && shown.contains_key(**board))
            .map(|(board, place)| (board, place.at.as_ref().copied().unwrap_or_default()))
            .collect();
        on.sort_by(|a, b| {
            let ((ax, ay), (bx, by)) = (a.1, b.1);
            ay.total_cmp(&by).then(ax.total_cmp(&bx)).then(a.0.cmp(b.0))
        });
        let boards: Vec<Shown> = on
            .into_iter()
            .map(|(board, _)| shown.remove(*board).expect("the filter found it"))
            .collect();
        if !boards.is_empty() {
            groups.push(Group {
                name: (*name).to_string(),
                boards,
            });
        }
    }
    if let Some(board) = shown
        .keys()
        .find(|board| places.contains_key(board.as_str()))
    {
        return Err(format!(
            "{CANVAS} places {board} on a page that it does not list"
        ));
    }
    let (scratch, others): (Vec<Shown>, Vec<Shown>) =
        shown.into_values().partition(|b| is_scratch(&b.name));
    for (name, boards) in [("Scratch boards", scratch), ("On no canvas page", others)] {
        if !boards.is_empty() {
            groups.push(Group {
                name: name.to_string(),
                boards,
            });
        }
    }
    Ok(groups)
}

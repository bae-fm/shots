//! Whether boards and component previews draw the same at two revisions.
//!
//! The checker draws the selected boards and component previews at both
//! revisions in the pinned Chrome. With no selectors, it compares every
//! drawing from either revision. It compares what each
//! draws: its picture, to within `NOISE_LEVELS` a channel, and the element
//! list the shots read from it (the boxes, roles and words), exactly. A board's frame on the canvas is part of its
//! picture, so a board resized in `canvas.json` draws differently. A board or
//! preview that exists at one revision only draws differently, and one that
//! exists at neither draws nothing at both, so it draws alike when their merge
//! base holds it; a name that no revision holds is an error. The files'
//! bytes never decide: a rebase that merges unrelated lines into a board
//! file, `canvas.json` or a component's source changes bytes and no drawing.
//!
//! A screen board is drawn as a shots run draws it (verify.rs), and every
//! other board and each component's preview page is drawn in the browser.

use crate::Checker;
use crate::cli::DrawsArgs;
use drawing::design;
use drawing::names::Name;
use drawing::render;
use drawing::render::Drawer;
use drawing::render::chrome::{ChromeBuild, Pages};
use drawing::render::pages::{self, Context, Page, SCALE};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// The most a channel of a pixel may differ between two drawings of the same
/// page. Chrome's rasterizer still puts a few pixels of a gradient or an edge
/// one level off from one run to the next while the machine is busy, though
/// `chrome::ARGS` leaves it nothing else to vary; two levels of 255 is far
/// below what anyone sees as a change.
const NOISE_LEVELS: u8 = 2;

/// What a board or a preview draws: its picture, as the PNG Chrome made, and
/// its element list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Picture {
    png: Vec<u8>,
    elements: String,
}

impl Picture {
    fn of(png: &[u8], elements: &[drawing::element_list::Element]) -> Result<Self, String> {
        Ok(Self {
            png: png.to_vec(),
            elements: serde_json::to_string(elements).map_err(|e| e.to_string())?,
        })
    }

    /// Whether this drawing and <other> are the same drawing: the same
    /// element list, and pictures of one size whose pixels no channel
    /// separates by more than `NOISE_LEVELS`.
    fn draws_like(&self, other: &Self) -> Result<bool, String> {
        if self.elements != other.elements {
            return Ok(false);
        }
        if self.png == other.png {
            return Ok(true);
        }
        let (a, b) = (decode(&self.png)?, decode(&other.png)?);
        Ok(a.width == b.width
            && a.height == b.height
            && a.pixels
                .iter()
                .zip(&b.pixels)
                .all(|(a, b)| a.abs_diff(*b) <= NOISE_LEVELS))
    }
}

fn decode(png: &[u8]) -> Result<crate::shots::Picture, String> {
    crate::shots::Picture::decode(png).map_err(|e| format!("a drawing's picture: {e}"))
}

/// What the drawing of each board (`board <name>`) and component preview
/// (`component <name>`) came out as; none for one the revision does not
/// draw.
pub(crate) type Drawings = BTreeMap<String, Option<Picture>>;

#[derive(Clone, Copy)]
enum Selection<'a> {
    All,
    Named {
        boards: &'a [String],
        components: &'a [String],
    },
}

/// `builds-next shots draws`: prints a line for each board and component preview
/// of the repo at <root> that draws the same at the two revisions of <args>;
/// true.
pub(crate) fn command(
    checker: &Checker,
    git: &boards::Git,
    root: &Path,
    args: DrawsArgs,
) -> Result<bool, String> {
    let lines = lines(git, root, &args, checker.folders, &checker.versions.boards)?;
    for line in lines {
        println!("{line}");
    }
    Ok(true)
}

/// The names of the boards and component previews of the repo at <root>
/// that draw the same at the two revisions of <args>: the lines `alike
/// <what>` and `differs <what>`, one for each selected drawing.
/// <boards_version> is the checker's, which each screen board's hash names.
pub(crate) fn lines(
    git: &boards::Git,
    root: &Path,
    args: &DrawsArgs,
    folders: &boards::Folders,
    boards_version: &str,
) -> Result<Vec<String>, String> {
    let DrawsArgs {
        at,
        against,
        boards,
        components,
    } = args;
    let selection = if boards.is_empty() && components.is_empty() {
        Selection::All
    } else {
        Selection::Named { boards, components }
    };
    let before = read(git, root, at, folders, selection, boards_version)?;
    let after = read(git, root, against, folders, selection, boards_version)?;
    let names: BTreeSet<_> = before.keys().chain(after.keys()).collect();
    let mut base = None;
    names
        .into_iter()
        .map(|what| {
            let before = before.get(what).and_then(Option::as_ref);
            let after = after.get(what).and_then(Option::as_ref);
            // A name that neither revision draws draws nothing at both, so it
            // draws the same, but only when the revisions' merge base holds
            // it: a name that no revision holds is a mistake.
            if before.is_none() && after.is_none() {
                let base = match &base {
                    Some(base) => base,
                    None => base.insert(merge_base(git, root, at, against)?),
                };
                if !holds(git, root, base, what)? {
                    return Err(format!(
                        "{what} exists at neither {at} nor {against}, nor at their merge base {base}, so it names no drawing"
                    ));
                }
            }
            let alike = match (before, after) {
                (None, None) => true,
                (Some(before), Some(after)) => before.draws_like(after)?,
                _ => false,
            };
            Ok(format!(
                "{} {what}",
                if alike { "alike" } else { "differs" }
            ))
        })
        .collect()
}

/// The commit where the histories of <at> and <against> meet.
fn merge_base(git: &boards::Git, root: &Path, at: &str, against: &str) -> Result<String, String> {
    boards::git_text(
        git.at(root).args(["merge-base", at, against]),
        &format!("find the merge base of {at} and {against}"),
    )
    .map(|base| base.trim().to_string())
    .map_err(|e| e.to_string())
}

/// Does revision <rev> hold the board or component <what> (`board <name>` or
/// `component <name>`)?
fn holds(git: &boards::Git, root: &Path, rev: &str, what: &str) -> Result<bool, String> {
    let path = match what.split_once(' ') {
        Some(("board", name)) => boards::board_path(name),
        Some(("component", name)) => boards::preview::preview_path(name),
        _ => return Err(format!("{what} is neither a board nor a component")),
    };
    boards::exists_in(git, root, rev, &path).map_err(|e| e.to_string())
}

/// How the repo at <root> draws the selection at revision <rev>.
fn read(
    git: &boards::Git,
    root: &Path,
    rev: &str,
    folders: &boards::Folders,
    selection: Selection<'_>,
    boards_version: &str,
) -> Result<Drawings, String> {
    design::at_revision(git, root, rev, &folders.cache, |work| {
        draw(work, folders, selection, boards_version)
    })
}

/// Draws the selection at <work>: each screen board as a shots run draws it,
/// and every other board and each component's preview page in the browser
/// (`draw_pages`).
fn draw(
    work: &Path,
    folders: &boards::Folders,
    selection: Selection<'_>,
    boards_version: &str,
) -> Result<Drawings, String> {
    let context = Context::of(work, folders)?;
    let wanted: Vec<&String> = match selection {
        Selection::All => context.frames.keys().collect(),
        Selection::Named { boards, .. } => boards.iter().collect(),
    };
    let components: Vec<&String> = match selection {
        Selection::All => context
            .previews
            .components
            .iter()
            .map(|(name, _)| name)
            .collect(),
        Selection::Named { components, .. } => components.iter().collect(),
    };
    let (screens, others): (Vec<&String>, Vec<&String>) = wanted.into_iter().partition(|name| {
        context.frames.contains_key(*name)
            && matches!(
                Name::parse(name, &context.settings.apps),
                Ok(Name::Screen(_))
            )
    });
    let mut drawn = Drawings::new();
    if !screens.is_empty() {
        drawn.extend(draw_screens(
            work,
            folders,
            &context,
            &screens,
            boards_version,
        )?);
    }
    let boards = others.into_iter().map(|name| {
        let page = context
            .frames
            .get(name)
            .map(|frame| Page::Board(name, *frame));
        (format!("board {name}"), page)
    });
    let previews = components.into_iter().map(|name| {
        let known = context
            .previews
            .components
            .iter()
            .any(|(known, _)| known == name);
        (
            format!("component {name}"),
            known.then_some(Page::Preview(name)),
        )
    });
    let pages: Vec<_> = boards.chain(previews).collect();
    if !pages.is_empty() {
        drawn.extend(draw_pages(work, folders, &context, pages)?);
    }
    Ok(drawn)
}

/// The drawings of the screen boards <names> of the repo at <work>.
fn draw_screens(
    work: &Path,
    folders: &boards::Folders,
    context: &Context,
    names: &[&String],
    boards_version: &str,
) -> Result<Drawings, String> {
    let names: Vec<Name> = names
        .iter()
        .map(|name| Name::parse(name, &context.settings.apps).map_err(|e| e.to_string()))
        .collect::<Result<_, _>>()?;
    let scales: render::Scales = names.iter().map(|name| (name.clone(), SCALE)).collect();
    let hashes = render::hashes(
        work,
        &scales,
        &context.previews,
        &context.design,
        context.runtime.sha256,
        boards_version,
        &context.settings,
    )?;
    let out = tempfile::tempdir_in(&folders.cache).map_err(|e| e.to_string())?;
    Drawer {
        tree: context.tree(work),
        settings: &context.settings,
        previews: &context.previews,
        build: ChromeBuild::Downloaded {
            folders,
            pages: Pages::OfHost,
        },
    }
    .boards_into(&hashes, &scales, out.path())?;
    let mut drawn = Drawings::new();
    for name in &names {
        let list =
            drawing::element_list::ElementList::load(&out.path().join(format!("{name}.json")))
                .map_err(|e| e.to_string())?;
        let file = out.path().join(format!("{name}.png"));
        let png =
            std::fs::read(&file).map_err(|e| format!("cannot read {}: {e}", file.display()))?;
        drawn.insert(
            format!("board {name}"),
            Some(Picture::of(&png, &list.elements)?),
        );
    }
    Ok(drawn)
}

/// The drawings of <pages>, each named by the line's subject (`board <name>`
/// or `component <name>`; none for a page the revision lacks), drawn in the
/// browser.
fn draw_pages(
    work: &Path,
    folders: &boards::Folders,
    context: &Context,
    pages: Vec<(String, Option<Page<'_>>)>,
) -> Result<Drawings, String> {
    let mut drawn = Drawings::new();
    let mut present = Vec::new();
    for (what, page) in pages {
        match page {
            Some(page) => present.push((what, page)),
            None => {
                drawn.insert(what, None);
            }
        }
    }
    if present.is_empty() {
        return Ok(drawn);
    }
    let pages_drawn = render::with_browser(
        context.tree(work),
        ChromeBuild::Downloaded {
            folders,
            pages: Pages::OfHost,
        },
        SCALE,
        async |server, chrome| {
            let mut all = Vec::new();
            for (_, page) in &present {
                all.push(pages::draw(*page, context, server, chrome).await?);
            }
            Ok(all)
        },
    )?;
    for ((what, _), page) in present.into_iter().zip(pages_drawn) {
        drawn.insert(what, Some(Picture::of(&page.png, &page.elements)?));
    }
    Ok(drawn)
}

#[cfg(test)]
#[path = "draws_tests.rs"]
mod tests;

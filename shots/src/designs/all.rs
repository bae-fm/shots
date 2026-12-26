//! The page of all designs: every board of origin/main, in a tab per page of
//! the canvas index, a Design system tab with the system's colors, text styles
//! and components, and a Scratch tab. It is drawn from one commit, which the
//! page names. A page's boards stand on a canvas the person pans and zooms,
//! each at the x, y, width and height that the index gives it, and the column
//! at the page's right lists the page's row headings (headings.rs). Each
//! board, color group and component is a frame that loads its own page from
//! `main/`.
//!
//! The Design system tab shows the colors in the groups of their roles that the
//! design system's `colors.json` lists, each in a frame of its own
//! (colors.rs), and the components in the sections, groups and subgroups that
//! its `groups.json` lists (`boards::preview::contents`). Each component's
//! frame draws its preview at the preview's own size (preview_fit.js).
//!
//! The Scratch tab lists the scratch boards of the repo's checkouts, which the
//! server of the page gives when the tab is opened (`/design/<project>/scratch-list`,
//! the output of `designs --scratch-list`), and each links to its view at
//! `/design/<project>/scratch/<checkout>/<board>`.

use std::collections::BTreeMap;
use std::path::Path;

use boards::colors::{self, Comparison, Switch};
use boards::preview::{self, Card, Group};
use boards::tokens::{Specimen, Theme, specimen};
use boards::{CANVAS, Source, TOKENS_JSON};
use serde::Serialize;

use super::board::{Boards, page};
use super::headings::{Entry, Placed, headings};
use super::system::System;
use super::{
    Repo, Result, canvas, colors as frames, fill, make_folder, script_json, swap, text, write_file,
};

const TEMPLATE: &str = include_str!("all.html");
const PALETTE: &str = include_str!("palette.css");
const FRAMES_SCRIPT: &str = include_str!("frames.js");
/// The Filter field's matching and hiding, which the page's script calls.
const FILTER: &str = include_str!("filter.js");
/// The contents column's entries and marks, which the page's script calls.
const CONTENTS: &str = include_str!("contents.js");
const PREVIEW_FIT: &str = include_str!("preview_fit.js");
/// What a component's preview page loads, before its own script.
const PREVIEW_LOADS: &str = r#"<link rel="stylesheet" href="../tokens.css"><link rel="stylesheet" href="../bundle.css"><script src="../react.js"></script><script src="../react-dom.js"></script><script src="../bundle.js"></script>"#;

pub(super) struct Written {
    pub(super) boards: usize,
    pub(super) pages: usize,
    pub(super) commit: String,
    pub(super) problems: Vec<String>,
}

/// What the page shows. Each part of the design system that can't be read
/// shows as its own error.
#[derive(Serialize)]
struct Data {
    project: String,
    /// The commit every frame of the page draws.
    commit: String,
    pages: Vec<PageData>,
    system: TextStyles,
    colors: Colors,
    components: Components,
}

/// A page of the canvas index: its boards and the headings of its rows.
#[derive(Serialize)]
struct PageData {
    id: String,
    name: String,
    boards: Vec<Board>,
    headings: Vec<Entry>,
}

/// A board of a page: where the canvas index puts it and how large, or why it
/// cannot be drawn there.
#[derive(Serialize)]
#[serde(untagged)]
enum Board {
    Failed {
        name: String,
        title: Option<String>,
        error: String,
    },
    Placed {
        name: String,
        /// The board's page, from the page of all designs.
        file: String,
        title: Option<String>,
        x: f64,
        y: f64,
        w: u64,
        h: u64,
    },
}

#[derive(Serialize)]
#[serde(untagged)]
enum TextStyles {
    Failed { error: String },
    Read(Specimen),
}

#[derive(Serialize)]
#[serde(untagged)]
enum Colors {
    Failed {
        error: String,
    },
    Read {
        themes: Vec<Theme>,
        switches: Vec<PageSwitch>,
        comparison: Option<Comparison>,
        groups: Vec<ColorsGroup>,
    },
}

/// A switch of the page: one button per option.
#[derive(Serialize)]
struct PageSwitch {
    name: String,
    /// The option whose colors tokens.json holds.
    chosen: usize,
    options: Vec<PageOption>,
}

#[derive(Serialize)]
struct PageOption {
    label: String,
    dot: Option<String>,
    css: String,
}

/// A group of colors: the names of the colors its swatches show.
#[derive(Serialize)]
struct ColorsGroup {
    name: String,
    about: String,
    colors: Vec<String>,
}

#[derive(Serialize)]
#[serde(untagged)]
enum Components {
    Failed {
        error: String,
    },
    Read {
        sections: Vec<Section>,
        problems: Vec<String>,
    },
}

#[derive(Serialize)]
struct Section {
    name: String,
    about: String,
    groups: Vec<ComponentGroup>,
}

#[derive(Serialize)]
struct ComponentGroup {
    name: String,
    about: String,
    cards: Vec<ComponentCard>,
    subgroups: Vec<Subgroup>,
}

#[derive(Serialize)]
struct Subgroup {
    name: String,
    about: String,
    cards: Vec<ComponentCard>,
}

/// A component's card: its height, or why it has none.
#[derive(Serialize)]
#[serde(untagged)]
enum ComponentCard {
    Failed {
        name: String,
        error: String,
    },
    Drawn {
        name: String,
        height: u64,
        /// The preview's page, from the page of all designs.
        file: String,
    },
}

/// Writes the page of all designs of origin/main of <repo> into <into>. A
/// board that can't be drawn, and a part of the design system that can't be
/// read, shows as that problem in its place; a canvas index that can't be read
/// fails the command.
pub(super) fn write(into: &Path, repo: Repo) -> Result<Written> {
    let commit = repo.main_commit()?;
    let from = repo.commit(&commit);
    // Each board is read once; the files of a commit are read from an export
    // of the mocks, which starts git once.
    let export = repo.export_mocks(&commit)?;
    let exported = Source::Dir(export.path());
    let index = canvas::parse(
        &exported.read(CANVAS, "the canvas index").map_err(text)?,
        &from.label(CANVAS),
    )?;
    let system = System::read(&from, repo.folders)?;
    swap::replace(into, |folder| {
        let main_folder = folder.join("main");
        make_folder(&main_folder)?;
        system.write(&main_folder)?;
        let mut problems = Vec::new();
        let pages = pages(
            &index,
            &mut Boards::exported(exported, from),
            &main_folder,
            &mut problems,
        )?;
        let data = Data {
            project: repo.name()?,
            commit: commit.clone(),
            system: text_styles(&from),
            colors: colors_of(&from, &main_folder.join("colors"))?,
            components: components_of(&from, repo, &main_folder.join("component"))?,
            pages,
        };
        write_file(
            &folder.join("index.html"),
            fill(
                TEMPLATE,
                &[
                    ("PALETTE", PALETTE),
                    ("FRAMES", FRAMES_SCRIPT),
                    ("FILTER", FILTER),
                    ("CONTENTS", CONTENTS),
                    ("DATA", &script_json(&data)?),
                ],
            ),
        )?;
        Ok(Written {
            boards: data.pages.iter().map(|page| page.boards.len()).sum(),
            pages: data.pages.len(),
            commit: commit.clone(),
            problems,
        })
    })
}

/// The pages of <index>, with a page of HTML in <folder> for each board that
/// <boards> can draw.
fn pages(
    index: &serde_json::Value,
    boards: &mut Boards,
    folder: &Path,
    problems: &mut Vec<String>,
) -> Result<Vec<PageData>> {
    let listed = canvas::pages(index)?;
    let first = listed[0].0;
    let mut pages: Vec<PageData> = listed
        .into_iter()
        .map(|(id, name)| PageData {
            id: id.to_string(),
            name: name.to_string(),
            boards: Vec::new(),
            headings: Vec::new(),
        })
        .collect();
    let mut placed: BTreeMap<&str, Vec<Placed>> = BTreeMap::new();
    for placement in canvas::placements(index, first)? {
        let canvas::Placement {
            name,
            file,
            page: on,
            title,
            at,
            size,
        } = placement;
        let Some(of) = pages.iter_mut().find(|page| page.id == on) else {
            return Err(format!(
                "{CANVAS}: board {file} is on page {on}, which it does not list"
            ));
        };
        let drawn = at.and_then(|at| Ok((at, size?))).and_then(|found| {
            let parts = boards
                .parts(name)?
                .ok_or_else(|| format!("{CANVAS} places {file}, which is no file"))?;
            Ok((found, parts))
        });
        of.boards.push(match drawn {
            Ok((((x, y), (w, h)), parts)) => {
                write_file(&folder.join(format!("{name}.html")), page(&parts))?;
                placed.entry(on).or_default().push(Placed {
                    name: name.to_string(),
                    y,
                });
                Board::Placed {
                    name: name.to_string(),
                    file: format!("main/{name}.html"),
                    title,
                    x,
                    y,
                    w,
                    h,
                }
            }
            Err(error) => {
                problems.push(format!("{name}: {error}"));
                Board::Failed {
                    name: name.to_string(),
                    title,
                    error,
                }
            }
        });
    }
    let mut headings = headings(index, first, &placed)?;
    for page in &mut pages {
        page.headings = headings.remove(&page.id).unwrap_or_default();
    }
    match headings.keys().next() {
        Some(page) => Err(format!(
            "{CANVAS}: a note is on page {page}, which it does not list"
        )),
        None => Ok(pages),
    }
}

fn text_styles(from: &Source) -> TextStyles {
    match from
        .read(TOKENS_JSON, "the design system's tokens")
        .and_then(|tokens| specimen(&tokens))
    {
        Ok(specimen) => TextStyles::Read(specimen),
        Err(error) => TextStyles::Failed {
            error: format!("{}: {error}", from.label(TOKENS_JSON)),
        },
    }
}

/// The colors of <from>, with a page in <folder> for each group's frame and
/// one for the comparison's.
fn colors_of(from: &Source, folder: &Path) -> Result<Colors> {
    let palette = match colors::read(from) {
        Ok(palette) => palette,
        Err(error) => {
            return Ok(Colors::Failed {
                error: error.text(),
            });
        }
    };
    make_folder(folder)?;
    for (n, group) in palette.colors.groups.iter().enumerate() {
        write_file(
            &folder.join(format!("{n}.html")),
            frames::frame(from, &palette, group),
        )?;
    }
    if let Some(comparison) = frames::comparison(from, &palette) {
        write_file(&folder.join("comparison.html"), comparison)?;
    }
    Ok(Colors::Read {
        themes: palette.themes.to_vec(),
        groups: palette
            .colors
            .groups
            .iter()
            .map(|group| ColorsGroup {
                name: group.name.clone(),
                about: group.about.clone(),
                colors: group.names().map(str::to_string).collect(),
            })
            .collect(),
        comparison: palette.colors.comparison,
        switches: switches(palette.switches, &palette.themes),
    })
}

/// <switches> as the page draws them: each option with the CSS rules that
/// give its colors in each of <themes>, the first theme's on `:root` too, as
/// tokens.css writes them.
fn switches(switches: Vec<Switch>, themes: &[Theme]) -> Vec<PageSwitch> {
    let css = |declarations: &[String]| -> String {
        themes
            .iter()
            .zip(declarations)
            .enumerate()
            .map(|(at, (theme, declarations))| {
                let root = if at == 0 { ":root, " } else { "" };
                format!("{root}[data-theme=\"{}\"] {{ {declarations} }}\n", theme.id)
            })
            .collect()
    };
    switches
        .into_iter()
        .map(|switch| PageSwitch {
            name: switch.name,
            chosen: switch.chosen,
            options: switch
                .options
                .into_iter()
                .map(|option| PageOption {
                    css: css(&option.declarations),
                    label: option.label,
                    dot: option.dot,
                })
                .collect(),
        })
        .collect()
}

/// The components of <from>, with a page in <folder> for each one's preview.
fn components_of(from: &Source, repo: Repo, folder: &Path) -> Result<Components> {
    let contents = match preview::contents(from, &repo.folders.cache) {
        Ok(contents) => contents,
        Err(error) => {
            return Ok(Components::Failed {
                error: error.text(),
            });
        }
    };
    make_folder(folder)?;
    let cards = |cards: Vec<Card>| -> Result<Vec<ComponentCard>> {
        cards
            .into_iter()
            .map(|card| {
                let drawn = card.height().and_then(|height| {
                    let page = preview_page(from, &card.name)?;
                    Ok((height, page))
                });
                Ok(match drawn {
                    Ok((height, page)) => {
                        write_file(&folder.join(format!("{}.html", card.name)), page)?;
                        ComponentCard::Drawn {
                            file: format!("main/component/{}.html", card.name),
                            name: card.name,
                            height,
                        }
                    }
                    Err(error) => ComponentCard::Failed {
                        name: card.name,
                        error,
                    },
                })
            })
            .collect()
    };
    let group = |group: Group| -> Result<ComponentGroup> {
        Ok(ComponentGroup {
            name: group.name,
            about: group.about,
            cards: cards(group.cards)?,
            subgroups: group
                .subgroups
                .into_iter()
                .map(|sub| {
                    Ok(Subgroup {
                        name: sub.name,
                        about: sub.about,
                        cards: cards(sub.cards)?,
                    })
                })
                .collect::<Result<_>>()?,
        })
    };
    let sections = contents
        .sections
        .into_iter()
        .map(|section| {
            Ok(Section {
                name: section.name,
                about: section.about,
                groups: section
                    .groups
                    .into_iter()
                    .map(group)
                    .collect::<Result<_>>()?,
            })
        })
        .collect::<Result<_>>()?;
    Ok(Components::Read {
        sections,
        problems: contents.problems,
    })
}

/// Component <name>'s preview page of <from> as a frame of the page loads it.
fn preview_page(from: &Source, name: &str) -> Result<String> {
    let rel = preview::preview_path(name);
    let html = from.read(&rel, "the preview").map_err(text)?;
    let loads = format!("<script>{PREVIEW_FIT}</script>{PREVIEW_LOADS}");
    preview::with_loads(&html, &loads).ok_or_else(|| {
        format!(
            "{} has no <head> to load the design system in",
            from.label(&rel)
        )
    })
}

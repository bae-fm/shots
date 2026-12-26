//! Measuring the boards of the scenes a capture takes, before the capture,
//! so the harness can draw each scene at its board's size.

use crate::Checker;
use crate::backend;
use crate::lint;
use crate::verify::{self, Boards};
use drawing::design::{self, DesignSystem};
use drawing::element_list::{ElementList, Size};
use drawing::names::{Name, Previews};
use drawing::render::chrome::ChromeBuild;
use drawing::render::serve::Tree;
use drawing::render::{self, Drawer, Scales, runtime};
use drawing::settings::Settings;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The size in points of the board of each scene in `names`: a screen's is
/// its frame on the canvas, and a component's is its preview cell in the
/// drawing the comparison uses, at the scale of its platform's shots. Chrome
/// rounds boxes to device pixels, so the size of a cell can differ between
/// scales. A screen with no frame on the canvas, or a component scene with no
/// board, has no entry, which the comparison reports as a missing board. A
/// component's preview comes from <boards>: the drawing program's folders, or
/// a drawing of its own. No browser starts when `names` holds no component
/// scene, or the drawing program drew them.
pub(crate) fn measure(
    root: &Path,
    checker: &Checker,
    settings: &Settings,
    names: &[Name],
    boards: Boards,
) -> Result<BTreeMap<Name, Size>, String> {
    let frames = design::canvas_frames(root).map_err(|e| e.to_string())?;
    let mut sizes: BTreeMap<Name, Size> = names
        .iter()
        .filter(|name| matches!(name, Name::Screen(_)))
        .filter_map(|name| {
            let frame = frames.get(&name.to_string())?;
            let size = Size {
                width: f64::from(frame.w),
                height: f64::from(frame.h),
            };
            Some((name.clone(), size))
        })
        .collect();
    sizes.extend(components(root, checker, settings, names, boards)?);
    Ok(sizes)
}

/// <sizes> as a harness reads them: `<scene>@<width>x<height>` entries
/// joined by `;`, with no comma, which Apple's test runner would split a
/// test's environment at.
pub fn entries(sizes: &BTreeMap<Name, Size>) -> String {
    let each: Vec<String> = sizes
        .iter()
        .map(|(name, size)| format!("{name}@{}x{}", size.width, size.height))
        .collect();
    each.join(";")
}

/// The sizes of the component scenes in `names` that have a board, measured
/// from their boards. A component scene with no board has no entry, which the
/// comparison reports as a missing board.
fn components(
    root: &Path,
    checker: &Checker,
    settings: &Settings,
    names: &[Name],
    boards: Boards,
) -> Result<BTreeMap<Name, Size>, String> {
    let previews = Previews::of(root)?;
    let mut components = Vec::new();
    for name in names.iter().filter(|n| matches!(n, Name::Component(_))) {
        if lint::has_board(root, &settings.preview_calls, &previews, name)? {
            components.push(name.clone());
        }
    }
    if components.is_empty() {
        return Ok(BTreeMap::new());
    }
    if let Boards::Drawn(folders) = boards {
        return drawn_sizes(folders, components);
    }
    let runtime = runtime::check(root).map_err(|e| e.to_string())?;
    let design = DesignSystem::of(root, checker.folders).map_err(|e| e.to_string())?;
    let tree = Tree {
        root,
        design: &design,
        runtime: runtime.copy.text,
    };
    let scales: Scales = components
        .iter()
        .map(|n| (n.clone(), backend::of(n.platform()).shot_scale()))
        .collect();
    let scratch = tempfile::tempdir().map_err(|e| e.to_string())?;
    let hashes = render::hashes(
        root,
        &scales,
        &previews,
        &design,
        runtime.copy.sha256,
        &checker.versions.boards,
        settings,
    )?;
    Drawer {
        tree,
        settings,
        previews: &previews,
        build: chrome_build(checker.folders),
    }
    .boards_into(&hashes, &scales, scratch.path())?;
    components
        .into_iter()
        .map(|name| {
            let list = ElementList::load(&scratch.path().join(format!("{name}.json")))
                .map_err(|e| e.to_string())?;
            Ok((name, list.size))
        })
        .collect()
}

/// The browser that draws the component boards `components` reads sizes from.
/// The tests draw them in the browser that they share.
fn chrome_build(folders: &boards::Folders) -> ChromeBuild<'_> {
    #[cfg(test)]
    return ChromeBuild::Shared(folders);
    #[cfg(not(test))]
    ChromeBuild::Downloaded {
        folders,
        pages: drawing::render::chrome::Pages::OfHost,
    }
}

/// The size of each of <components> in the element list of its drawing in
/// the first of <folders> that holds one; fails for a component no folder
/// holds.
fn drawn_sizes(folders: &[PathBuf], components: Vec<Name>) -> Result<BTreeMap<Name, Size>, String> {
    components
        .into_iter()
        .map(|name| {
            let (_, list) = verify::drawn(folders, &name)?;
            Ok((name, list.size))
        })
        .collect()
}

#[cfg(test)]
#[path = "board_sizes_tests.rs"]
mod tests;

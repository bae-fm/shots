//! Rendering the design boards.

pub(crate) mod board;
pub(crate) mod chrome;
#[cfg(test)]
pub(crate) mod fixture;
pub(crate) mod instances;
pub(crate) mod live;
pub(crate) mod pages;
pub(crate) mod preview;
pub(crate) mod read;
pub(crate) mod runtime;
pub(crate) mod serve;
pub(crate) mod slots;
pub(crate) mod web_fonts;

use crate::design::{self, DesignSystem};
use crate::names::{self, Name, Previews};
use crate::settings::{Markers, Settings};
use crate::shots::{ElementList, Size};
use chrome::Pages;
use serve::Tree;
use std::collections::BTreeMap;
use std::path::Path;

/// The pixels per point each board is drawn at: the scale of the shot it is
/// compared with.
pub(crate) type Scales = std::collections::BTreeMap<Name, f64>;

/// The hash of the board picture of each board in `scales`: everything the
/// picture depends on (design.rs), the pinned browser, this program's version
/// and the board's scale included. Starts no browser.
pub(crate) fn hashes(
    root: &Path,
    scales: &Scales,
    previews: &names::Previews,
    design: &DesignSystem,
    runtime_sha256: &str,
    version: &str,
    settings: &Settings,
) -> Result<std::collections::BTreeMap<Name, String>, String> {
    let mut hashes = std::collections::BTreeMap::new();
    for (name, &scale) in scales {
        let shot = name.to_string();
        let common = design::Common {
            design,
            browser_version: chrome::PINNED,
            program_version: version,
            settings,
            scale,
        };
        let hash = match name {
            Name::Screen(_) => design::board_hash(root, &shot, runtime_sha256, &common),
            Name::Component(c) => {
                design::preview_hash(root, &shot, &c.component(previews), &common)
            }
        }
        .map_err(|e| format!("{shot}: {e}"))?;
        hashes.insert(name.clone(), hash);
    }
    Ok(hashes)
}

/// Runs <work> on a runtime of its own with <tree> served and the pinned
/// Chrome, kept in the program's cache folder, started with a device scale of
/// <scale> pixels per point. <pages> says what counts its pages: the host's
/// slots are in the build volume <folders> name.
pub(crate) fn with_browser<T>(
    tree: Tree<'_>,
    folders: &boards::Folders,
    pages: Pages,
    scale: f64,
    work: impl AsyncFnOnce(&serve::Server, &chrome::Chrome) -> Result<T, String>,
) -> Result<T, String> {
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?
        .block_on(async {
            serve::with_server(tree, async |server| {
                chrome::with_chrome(folders, pages, scale, async |chrome| {
                    work(server, chrome).await
                })
                .await
                .map_err(|e| e.to_string())?
            })
            .await
            .map_err(|e| e.to_string())?
        })
}

/// What draws a board: the design tree it is served from, the repo's settings
/// and previews, the folders of the browser that draws it, and what counts
/// the browser's pages.
pub(crate) struct Drawer<'a> {
    pub(crate) tree: Tree<'a>,
    pub(crate) settings: &'a Settings,
    pub(crate) previews: &'a Previews,
    pub(crate) folders: &'a boards::Folders,
    pub(crate) pages: Pages,
}

impl Drawer<'_> {
    /// Renders the board of each of <names> into <out> as `<name>.png` and
    /// `<name>.json`, in the Chrome kept in the program's cache folder;
    /// starts no browser when there is nothing to render. A browser has one
    /// device scale, so each scale among <scales> gets a browser of its own,
    /// one after the other.
    fn boards(&self, names: &[Name], scales: &Scales, out: &Path) -> Result<(), String> {
        if names.is_empty() {
            return Ok(());
        }
        std::fs::create_dir_all(out)
            .map_err(|e| format!("cannot prepare {}: {e}", out.display()))?;
        let mut by_scale: Vec<(f64, Vec<&Name>)> = Vec::new();
        for name in names {
            let scale = scales[name];
            match by_scale.iter_mut().find(|(known, _)| *known == scale) {
                Some((_, group)) => group.push(name),
                None => by_scale.push((scale, vec![name])),
            }
        }
        for (scale, drawn) in &by_scale {
            with_browser(
                self.tree,
                self.folders,
                self.pages,
                *scale,
                async |server, chrome| {
                    draw_with(
                        self.tree,
                        self.settings,
                        self.previews,
                        drawn,
                        out,
                        server,
                        chrome,
                    )
                    .await
                },
            )?;
        }
        Ok(())
    }

    /// Puts into <out> the picture and element list of each board of
    /// <hashes>, drawn at its scale in <scales>. Beside each picture it writes
    /// the board's hash, `<name>.hash`, which the comparison records
    /// (`hash_file`).
    pub(crate) fn boards_into(
        &self,
        hashes: &BTreeMap<Name, String>,
        scales: &Scales,
        out: &Path,
    ) -> Result<(), String> {
        let names: Vec<Name> = hashes.keys().cloned().collect();
        self.boards(&names, scales, out)?;
        for (name, hash) in hashes {
            let file = out.join(hash_file(name));
            std::fs::write(&file, hash)
                .map_err(|e| format!("cannot write {}: {e}", file.display()))?;
        }
        Ok(())
    }
}

/// The name of the file beside a board's picture that holds the board's hash.
pub(crate) fn hash_file(name: &Name) -> String {
    format!("{name}.hash")
}

/// One board drawn: its picture, size and elements.
pub(crate) struct Drawn {
    pub(crate) png: Vec<u8>,
    pub(crate) size: Size,
    pub(crate) read: Read,
}

async fn draw_with(
    tree: Tree<'_>,
    settings: &Settings,
    previews: &names::Previews,
    names: &[&Name],
    out: &Path,
    server: &serve::Server,
    chrome: &chrome::Chrome,
) -> Result<(), String> {
    for &name in names {
        let board = name.to_string();
        let drawn = chrome
            .with_page(&format!("board {board}"), async |page| match name {
                Name::Screen(_) => {
                    let markers = settings.markers(name.app());
                    draw_screen(tree.root, markers, &board, page, server, name.platform()).await
                }
                Name::Component(component) => {
                    draw_component(settings, previews, component, page, server, name.app()).await
                }
            })
            .await?;
        let file = out.join(format!("{board}.png"));
        std::fs::write(&file, &drawn.png)
            .map_err(|e| format!("cannot write {}: {e}", file.display()))?;
        let list = ElementList {
            board: board.clone(),
            platform: name.platform(),
            size: drawn.size,
            scale: chrome.scale(),
            elements: drawn.read.elements,
            unshot: drawn.read.unshot,
            animated: drawn.read.animated,
            pictures: drawn.read.pictures,
            slots: drawn.read.slots,
            window: Some(drawn.read.window),
            states_selection: settings.markers(name.app()).selection.is_some(),
            clips: Vec::new(),
            materials: Vec::new(),
        };
        let file = out.join(format!("{board}.json"));
        std::fs::write(
            &file,
            serde_json::to_vec_pretty(&list).map_err(|e| e.to_string())?,
        )
        .map_err(|e| format!("cannot write {}: {e}", file.display()))?;
        crate::log::note(format_args!("rendered {board}"));
    }
    Ok(())
}

async fn draw_screen(
    root: &Path,
    markers: Markers<'_>,
    board: &str,
    page: &chrome::DrawPage,
    server: &serve::Server,
    platform: names::Platform,
) -> Result<Drawn, String> {
    let frame = design::frame(root, board).map_err(|e| e.to_string())?;
    let rendered = board::render(page, board, &server.board_url(board), frame)
        .await
        .map_err(|e| e.to_string())?;
    let read = read_page(page, markers, rendered.frame, platform).await?;
    Ok(Drawn {
        png: rendered.png,
        size: Size {
            width: rendered.frame.width,
            height: rendered.frame.height,
        },
        read,
    })
}

/// What the reader finds on a drawn page.
pub(crate) struct Read {
    pub(crate) elements: Vec<crate::shots::Element>,
    /// The boxes of the parts the app draws no counterpart for.
    pub(crate) unshot: Vec<crate::shots::Bounds>,
    pub(crate) animated: Vec<crate::shots::Bounds>,
    pub(crate) pictures: Vec<crate::shots::Bounds>,
    /// The boxes of the preview slots.
    pub(crate) slots: Vec<crate::shots::Bounds>,
    /// The window the page draws.
    pub(crate) window: crate::shots::WindowShape,
}

/// Reads the elements, the parts the app draws no counterpart for, the slots
/// and the window of <page>, drawn in <frame> for <platform>, as <markers>
/// mark them.
pub(crate) async fn read_page(
    page: &chrome::DrawPage,
    markers: Markers<'_>,
    frame: crate::shots::Bounds,
    platform: names::Platform,
) -> Result<Read, String> {
    let mut elements = read::elements(page, frame, markers.glyph, platform)
        .await
        .map_err(|e| e.to_string())?;
    read::field_marks(
        page,
        markers.focus,
        markers.selection,
        "document",
        (frame.x, frame.y),
    )
    .await
    .map_err(|e| e.to_string())?
    .apply(&mut elements);
    let marked = |selectors| read::selected_boxes(page, selectors, "document", (frame.x, frame.y));
    let unshot = read::selected_boxes(page, markers.unshot, "document", (0.0, 0.0))
        .await
        .map_err(|e| e.to_string())?;
    let animated = marked(markers.animated).await.map_err(|e| e.to_string())?;
    let pictures = marked(markers.pictures).await.map_err(|e| e.to_string())?;
    let slots = read::slots(page, markers.slot, "document", (frame.x, frame.y))
        .await
        .map_err(|e| e.to_string())?;
    let window = read::window(page, markers.window, "document", frame)
        .await
        .map_err(|e| e.to_string())?;
    Ok(Read {
        elements,
        unshot,
        animated,
        pictures,
        slots,
        window,
    })
}

async fn draw_component(
    settings: &Settings,
    previews: &names::Previews,
    name: &names::ComponentName,
    page: &chrome::DrawPage,
    server: &serve::Server,
    app: &names::App,
) -> Result<Drawn, String> {
    let component = name.component(previews);
    let rows = settings.preview(&component).map_err(|e| e.to_string())?;
    preview::render_row(
        page,
        &component,
        name.state(),
        &server.preview_url(&component),
        app.platform,
        preview::Marks {
            rows,
            board: settings.markers(app),
        },
    )
    .await
    .map_err(|e| e.to_string())
}

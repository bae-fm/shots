//! Rendering the design boards.

pub mod board;
pub mod chrome;
#[cfg(any(test, feature = "fixtures"))]
pub mod fixture;
pub mod instances;
pub mod live;
pub(crate) mod own_fonts;
pub mod pages;
pub(crate) mod preview;
pub(crate) mod read;
pub mod runtime;
pub mod serve;
pub mod slots;
pub(crate) mod web_fonts;

use crate::design::{self, DesignSystem};
use crate::element_list::{ElementList, Size};
use crate::names::{self, Name, Previews};
use crate::part::{Reached, Sources};
use crate::settings::{Markers, Settings};
use chrome::ChromeBuild;
use chromiumoxide::cdp::browser_protocol::dom::BackendNodeId;
/// React 18.3.1, as a page that draws a board or a preview loads it.
pub use preview::{REACT, REACT_DOM};
use serve::Tree;
use std::collections::BTreeMap;
use std::path::Path;

/// The pixels per point each board is drawn at: the scale of the shot it is
/// compared with.
pub type Scales = std::collections::BTreeMap<Name, f64>;

/// The hash of the board picture of each board in `scales`: everything the
/// picture depends on (design.rs), the pinned browser, this program's version
/// and the board's scale included. Of <design>, that is the part the board
/// draws with, so the whole design system and the part that a group of scenes
/// draws with give each scene of the group one hash. Starts no browser.
pub fn hashes(
    root: &Path,
    scales: &Scales,
    previews: &names::Previews,
    design: &DesignSystem,
    runtime_sha256: &str,
    version: &str,
    settings: &Settings,
) -> Result<std::collections::BTreeMap<Name, String>, String> {
    let mut hashes = std::collections::BTreeMap::new();
    let sources = Sources::of(design);
    for (name, &scale) in scales {
        let shot = name.to_string();
        let texts = design::page_texts(root, [name], previews, settings)
            .map_err(|e| format!("{shot}: {e}"))?;
        let part = sources.reached(&texts);
        let matching = settings.matching(|list| part.selector(list));
        let common = design::Common {
            design: &part.design(),
            browser_version: chrome::PINNED,
            program_version: version,
            markers: matching.markers(name.app()),
            scale,
        };
        let hash = match name {
            Name::Screen(_) => design::board_hash(root, &shot, runtime_sha256, &common),
            Name::Component(c) => {
                let rows = settings.preview.as_ref();
                design::preview_hash(root, &shot, &c.component(previews), rows, &common)
            }
        }
        .map_err(|e| format!("{shot}: {e}"))?;
        hashes.insert(name.clone(), hash);
    }
    Ok(hashes)
}

/// Runs <work> on a runtime of its own with <tree> served and <build> of the
/// pinned Chrome started with a device scale of <scale> pixels per point.
pub fn with_browser<T>(
    tree: Tree<'_>,
    build: ChromeBuild<'_>,
    scale: f64,
    work: impl AsyncFnOnce(&serve::Server, &chrome::Chrome) -> Result<T, String>,
) -> Result<T, String> {
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?
        .block_on(async {
            serve::with_server(tree, async |server| {
                chrome::with_build(build, scale, async |chrome| work(server, chrome).await)
                    .await
                    .map_err(|e| e.to_string())?
            })
            .await
            .map_err(|e| e.to_string())?
        })
}

/// What draws a board: the design tree it is served from, the repo's settings
/// and previews, and the build of Chrome that draws it.
pub struct Drawer<'a> {
    pub tree: Tree<'a>,
    pub settings: &'a Settings,
    pub previews: &'a Previews,
    pub build: ChromeBuild<'a>,
}

impl Drawer<'_> {
    /// Renders the board of each of <names> into <out> as `<name>.png` and
    /// `<name>.json`; starts no browser when there is nothing to render. A browser has one
    /// device scale, so each scale among <scales> gets a browser of its own,
    /// one after the other. The boards of one browser load the part of the
    /// design system that they draw with (part.rs), and a board that computes a
    /// name the part may lack fails.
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
        let sources = Sources::of(self.tree.design);
        for (scale, drawn) in &by_scale {
            let loaded = self.loaded(&sources, drawn)?;
            let tree = Tree {
                design: &loaded,
                ..self.tree
            };
            with_browser(tree, self.build, *scale, async |server, chrome| {
                self.draw_with(&sources, drawn, out, server, chrome).await
            })?;
        }
        Ok(())
    }

    /// The part of <sources> that the boards <names> load, which one browser
    /// draws.
    fn loaded(&self, sources: &Sources<'_>, names: &[&Name]) -> Result<DesignSystem, String> {
        let names = names.iter().copied();
        let texts = design::page_texts(self.tree.root, names, self.previews, self.settings)
            .map_err(|e| e.to_string())?;
        Ok(sources.reached(&texts).watched())
    }

    /// Draws the boards <names> into <out>. <server> serves them with what
    /// `loaded` gives for them. Each board is checked against the part of
    /// <sources> that it reaches itself, which its hash is made from
    /// (`hashes`), and not against what another board of the browser reaches.
    async fn draw_with(
        &self,
        sources: &Sources<'_>,
        names: &[&Name],
        out: &Path,
        server: &serve::Server,
        chrome: &chrome::Chrome,
    ) -> Result<(), String> {
        let Self { tree, settings, .. } = *self;
        for &name in names {
            let board = name.to_string();
            let texts = design::page_texts(tree.root, [name], self.previews, settings)
                .map_err(|e| format!("{board}: {e}"))?;
            let part = sources.reached(&texts);
            let drawn = chrome
                .with_page(&format!("board {board}"), async |page| {
                    if crate::backend::of(name.platform()).outline_weight_text {
                        board::draw_text_at_outline_weight(page)
                            .await
                            .map_err(|e| e.to_string())?;
                    }
                    let drawn = match name {
                        Name::Screen(_) => {
                            let markers = settings.markers(name.app());
                            draw_screen(tree.root, markers, &board, page, server, name.platform())
                                .await
                        }
                        Name::Component(component) => {
                            draw_component(
                                settings,
                                self.previews,
                                component,
                                page,
                                server,
                                name.app(),
                            )
                            .await
                        }
                    };
                    // The pictures of a build with no font of the machine draw
                    // their text with the page's own fonts alone.
                    let drawn = match (drawn, self.build) {
                        (Ok(drawn), ChromeBuild::Given(_)) => {
                            own_fonts::check(page, drawn.of).await.map(|()| drawn)
                        }
                        (drawn, _) => drawn,
                    };
                    let recorded = page.evaluate(Reached::recorded()).await;
                    let checked = recorded
                        .map_err(|e| e.to_string())
                        .and_then(|recorded| recorded.into_value().map_err(|e| e.to_string()))
                        .and_then(|recorded| part.check(recorded, tree.runtime));
                    // A page that fails because its part lacks a component
                    // says so with the name it computed.
                    match (drawn, checked) {
                        (Ok(drawn), Ok(())) => Ok(drawn),
                        (Ok(_), Err(why)) => Err(format!("{board}: {why}")),
                        (Err(failed), Ok(())) => Err(failed),
                        (Err(failed), Err(why)) => Err(format!("{failed}; {why}")),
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

    /// Puts into <out> the picture and element list of each board of
    /// <hashes>, drawn at its scale in <scales>. Beside each picture it writes
    /// the board's hash, `<name>.hash`, which the comparison records
    /// (`hash_file`).
    pub fn boards_into(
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
pub fn hash_file(name: &Name) -> String {
    format!("{name}.hash")
}

/// One board drawn: its picture, size and elements.
pub(crate) struct Drawn {
    pub(crate) png: Vec<u8>,
    pub(crate) size: Size,
    /// The element of the page the picture is of; none for a picture of the
    /// whole page. A component's preview page also has what its other rows
    /// and their names draw, which the picture leaves out.
    pub(crate) of: Option<BackendNodeId>,
    pub(crate) read: Read,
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
        of: None,
        read,
    })
}

/// What the reader finds on a drawn page.
pub struct Read {
    pub elements: Vec<crate::element_list::Element>,
    /// The boxes of the parts the app draws no counterpart for.
    pub unshot: Vec<crate::element_list::Bounds>,
    pub animated: Vec<crate::element_list::Bounds>,
    pub pictures: Vec<crate::element_list::Bounds>,
    /// The boxes of the preview slots.
    pub slots: Vec<crate::element_list::Bounds>,
    /// The window the page draws.
    pub window: crate::element_list::WindowShape,
}

/// Reads the elements, the parts the app draws no counterpart for, the slots
/// and the window of <page>, drawn in <frame> for <platform>, as <markers>
/// mark them.
pub async fn read_page(
    page: &chrome::DrawPage,
    markers: Markers<'_>,
    frame: crate::element_list::Bounds,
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

#[cfg(test)]
#[path = "render_tests.rs"]
mod tests;

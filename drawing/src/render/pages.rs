//! The pages of a design that no shot of a run draws: a board with no shot
//! name (a shared board) and a component's whole preview page. `draws` draws
//! them and reads their elements, and `states` reads the components they draw.

use crate::design::{self, DesignSystem, Frame};
use crate::element_list::Element;
use crate::names::{Platform, Previews};
use crate::render::instances::{self, Instance};
use crate::render::runtime;
use crate::render::serve::Tree;
use crate::render::{board, chrome, preview, read, serve};
use crate::settings::{Markers, Settings};
use boards::runtime::RuntimeCopy;
use std::collections::BTreeMap;
use std::path::Path;

/// The pixels per point that pages draw at and that their hashes name, the
/// device scale of a Mac shot: Chrome rounds boxes and lines to the device's
/// pixels, so a page that draws alike at this scale draws alike in a shots
/// run.
pub const SCALE: f64 = 2.0;

/// What draws the pages of the design tree at one root: the repo's settings,
/// its previews, the canvas runtime copy and the design system built from it,
/// and every board's frame.
pub struct Context {
    pub settings: Settings,
    pub previews: Previews,
    pub runtime: &'static RuntimeCopy,
    pub design: DesignSystem,
    pub frames: BTreeMap<String, Frame>,
}

impl Context {
    pub fn of(root: &Path, folders: &boards::Folders) -> Result<Self, String> {
        let settings = Settings::load(root).map_err(|e| e.to_string())?;
        let previews = Previews::of(root)?;
        let runtime = runtime::check(root).map_err(|e| e.to_string())?.copy;
        let design = DesignSystem::of(root, folders).map_err(|e| e.to_string())?;
        let frames = design::frames(root).map_err(|e| e.to_string())?;
        Ok(Self {
            settings,
            previews,
            runtime,
            design,
            frames,
        })
    }

    pub fn tree<'a>(&'a self, root: &'a Path) -> Tree<'a> {
        Tree {
            root,
            design: &self.design,
            runtime: self.runtime.text,
        }
    }
}

/// A page: a board, by name, in its frame, or a component's preview page.
#[derive(Debug, Clone, Copy)]
pub enum Page<'a> {
    Board(&'a str, Frame),
    Preview(&'a str),
}

impl Page<'_> {
    /// What an error names the page as.
    fn what(&self) -> String {
        match self {
            Page::Board(name, _) => format!("board {name}"),
            Page::Preview(component) => format!("the preview of {component}"),
        }
    }

    /// Loads the page in <tab>, drawn when this returns.
    async fn load(&self, tab: &chrome::DrawPage, server: &serve::Server) -> Result<(), String> {
        match self {
            Page::Board(name, frame) => {
                board::load(
                    tab,
                    name,
                    &server.board_url(name),
                    *frame,
                    board::BOARD_MOUNTED,
                    None,
                )
                .await
            }
            Page::Preview(component) => {
                board::load(
                    tab,
                    component,
                    &server.preview_url(component),
                    preview::PREVIEW_FRAME,
                    preview::PREVIEW_LOADED,
                    None,
                )
                .await
            }
        }
        .map_err(|e| e.to_string())
    }

    /// The components the loaded page draws in <tab>; a preview's rows are
    /// the ones the settings' marks select.
    async fn instances(
        &self,
        tab: &chrome::DrawPage,
        context: &Context,
    ) -> Result<Vec<Instance>, String> {
        let rows = match self {
            Page::Board(..) => None,
            Page::Preview(_) => context
                .settings
                .preview
                .as_ref()
                .map(|marks| marks.row.as_str()),
        };
        instances::instances(tab, rows)
            .await
            .map_err(|e| e.to_string())
    }
}

/// What a page drew: its picture and its elements, read as the Mac's.
pub struct Drawn {
    pub png: Vec<u8>,
    pub elements: Vec<Element>,
}

/// Draws <page> in <chrome>, which has the device scale `SCALE`.
pub async fn draw(
    page: Page<'_>,
    context: &Context,
    server: &serve::Server,
    chrome: &chrome::Chrome,
) -> Result<Drawn, String> {
    chrome
        .with_page(&page.what(), async |tab| {
            page.load(tab, server).await?;
            let (png, frame) = match page {
                Page::Board(_, frame) => (
                    board::screenshot(tab).await.map_err(|e| e.to_string())?,
                    board::frame_bounds(frame),
                ),
                Page::Preview(_) => {
                    let rendered = preview::capture(tab, preview::CaptureArea::Page)
                        .await
                        .map_err(|e| e.to_string())?;
                    (rendered.png, rendered.frame)
                }
            };
            let markers = Markers {
                glyph: context.settings.glyph.as_deref(),
                ..Markers::default()
            };
            let elements = read::elements(tab, frame, markers, Platform::Mac)
                .await
                .map_err(|e| e.to_string())?;
            Ok(Drawn { png, elements })
        })
        .await
}

/// The components <page> draws, read from a drawing of it in <chrome>.
pub async fn read_instances(
    page: Page<'_>,
    context: &Context,
    server: &serve::Server,
    chrome: &chrome::Chrome,
) -> Result<Vec<Instance>, String> {
    chrome
        .with_page(&page.what(), async |tab| {
            page.load(tab, server).await?;
            page.instances(tab, context).await
        })
        .await
}

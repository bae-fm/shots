//! What differs between platforms in the shots checker beyond drawing
//! (`drawing::backend`). Each platform has one `Backend` that holds its facts:
//! the extensions of its files, how its harness source declares shots, the
//! harness it gives apps, how the comparison reads its shots and what it
//! allows. No other module of the checker matches on `Platform`; each asks the
//! platform's backend (`of`).

use crate::declared::{DeclarationFolders, Declared, DeclaredError};
use crate::harness::Harness;
use drawing::element_list::Element;
use drawing::names::{App, Platform};
use std::path::Path;

/// How the comparison reads a shot and its board on a platform, beside what
/// reading the board takes (`drawing::backend::Facts`).
#[derive(Clone, Copy)]
pub(crate) struct Reading {
    /// Whether a Chrome role of the root of a board's tree is a window whose
    /// picture hides the page under its box, so that an element of the page
    /// there is neither missing nor extra (`cover::under_window`). A Mac
    /// sheet or alert hides the page as a menu does, though the board
    /// reader reads only a menu as a window.
    pub(crate) hiding_role: fn(&str) -> bool,
    /// Whether an element draws nothing over the elements that its list has
    /// before it, though its box overlaps theirs.
    pub(crate) draws_over_nothing: fn(&Element) -> bool,
    /// Whether the platform's shots list the windows over the screen. When
    /// not, only the board's list says what covers what.
    pub(crate) shot_lists_windows: bool,
    /// Whether the platform's shots give each text's font size and weight,
    /// so that a text whose shot gives no font is one the checker could not
    /// compare. iOS gives no text's font, and Compose leaves some weights out.
    pub(crate) shot_reads_fonts: bool,
    /// Whether the platform's shots give each field's text selection, so that
    /// a field whose shot gives none selects none.
    pub(crate) shot_reads_text_selection: bool,
}

/// The kind of glass face the checker measures on this platform.
#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Glass {
    Menu,
    Alert,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WindowFrame {
    TrafficLights,
    CaptionButtons,
}

/// The ratios of the board's ink to the shot's at which the two draw a text at
/// one weight. Each platform's band holds 1.0, so a ratio outside it above 1.0
/// is a shot lighter than the board, and one below 1.0 a heavier shot.
#[derive(Debug, Clone, Copy)]
pub(crate) struct InkBand {
    pub(crate) least: f64,
    pub(crate) most: f64,
}

/// What the comparison allows a platform's shots.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Allowances {
    /// How far, in points, a box's width or place may differ because the
    /// platform's text rounds each glyph's advance to a whole pixel. None
    /// when the platform's text does not round.
    pub(crate) glyph_advance_pixels: Option<f64>,
    /// How far, in points, a text's width or place may differ for each glyph
    /// because the board draws it in the browser's font and the shot in the
    /// platform's own (SF on iOS), whose advances differ. The same difference
    /// moves a line's wrap point, so a text of several lines may have another
    /// number of lines. None when the shot's font is the board's.
    pub(crate) board_font_advance_points: Option<f64>,
    /// The band in which the ink of a board's text and of its shot are of one
    /// weight, for a text whose shot gives no weight. None on a platform whose
    /// shots give their texts' weights: a text there whose shot gives none is
    /// not compared from ink.
    pub(crate) one_weight_ink: Option<InkBand>,
    /// Whether the system draws a confirmation dialog as a sheet with no
    /// Cancel button, which a tap outside the sheet replaces, so the shot
    /// lists none for the Cancel a board draws under it.
    pub(crate) sheet_omits_cancel: bool,
    /// Maximum rounding difference between the logical size at scale and the PNG.
    pub(crate) picture_pixels: f64,
    pub(crate) window_frame: Option<WindowFrame>,
    /// The glass faces whose tint and rims the checker measures separately.
    pub(crate) glass: Option<Glass>,
    /// What the platform's shot puts between the texts of a board's run of
    /// texts that it reads as one text: a space where one text of the app
    /// draws what the board draws as several, or where Compose merges texts,
    /// and ", " where SwiftUI combines texts into one element.
    pub(crate) text_joints: &'static [&'static str],
}

/// The joints of SwiftUI's shots: one `Text` the board draws as several,
/// and the texts `accessibilityElement(children: .combine)` reads as one.
const SWIFTUI_JOINTS: &[&str] = &[" ", ", "];

/// One platform's way of declaring shots, and of reading a board to compare
/// with them.
pub(crate) trait Backend {
    /// Whether the platform's harness source holds capture code that declares
    /// its shots and takes them inside the app's own tests, rather than a fixture file that declares each shot by its name and a
    /// `shots-stage` command that serves its page.
    fn holds_capture_code(&self) -> bool;
    /// The pixels per point of the platform's shots, which its harness or
    /// capture takes them at.
    fn shot_scale(&self) -> f64;
    /// The shots of <app> that one harness file or fixture declares, read
    /// from its source with no build.
    fn declared_in(&self, file: &Path, app: &App) -> Result<Vec<Declared>, DeclaredError>;
    fn folders(&self) -> DeclarationFolders {
        DeclarationFolders::Together {
            components: "Components",
        }
    }
    fn component_stem(&self, name: &str) -> String {
        name.to_owned()
    }
    fn is_source(&self, stem: &str) -> bool {
        !stem.ends_with("Test") && !stem.ends_with("Tests")
    }
    /// The extension of the files that declare shots: a harness's source
    /// files, or a fixture's.
    fn declaring_extension(&self) -> &'static str;
    /// The harness of the platform that the checker holds, for an app's own
    /// tests to take its shots with.
    fn harness(&self) -> Option<&'static Harness>;
    fn reading(&self) -> Reading;
    fn allowances(&self) -> Allowances;
}

/// The backend of <platform>.
pub(crate) fn of(platform: Platform) -> &'static dyn Backend {
    match platform {
        Platform::Mac => &Mac,
        Platform::Ios => &Ios,
        Platform::Android => &Android,
        Platform::Gpui => &Gpui,
        Platform::Web => &Web,
    }
}

struct Mac;
struct Ios;
struct Android;
struct Gpui;
struct Web;

impl Backend for Mac {
    fn holds_capture_code(&self) -> bool {
        true
    }
    fn shot_scale(&self) -> f64 {
        2.0
    }
    fn declaring_extension(&self) -> &'static str {
        "swift"
    }
    fn declared_in(&self, file: &Path, app: &App) -> Result<Vec<Declared>, DeclaredError> {
        crate::declared::declared_in_swift(file, app)
    }
    fn harness(&self) -> Option<&'static Harness> {
        Some(&crate::harness::MAC)
    }
    fn reading(&self) -> Reading {
        Reading {
            hiding_role: |role| matches!(role, "menu" | "dialog"),
            // A Mac tree lists elements in the order VoiceOver reads them. It
            // lists a table's column after the rows whose cells the column
            // holds, and an AppKit view after the SwiftUI elements that draw
            // over the view. The checker takes an AppKit view with no role,
            // name or value, such as a clear view that gives a group its box,
            // to draw nothing. If such a view does draw over a text, the
            // comparison of the text finds the difference.
            draws_over_nothing: |element| match element.native.as_str() {
                "AXColumn" => true,
                "AXUnknown" => element.label.is_none() && element.value.is_none(),
                _ => false,
            },
            shot_lists_windows: true,
            shot_reads_fonts: true,
            shot_reads_text_selection: true,
        }
    }
    fn allowances(&self) -> Allowances {
        Allowances {
            glyph_advance_pixels: None,
            board_font_advance_points: None,
            one_weight_ink: None,
            sheet_omits_cancel: false,
            picture_pixels: 1.0,
            window_frame: Some(WindowFrame::TrafficLights),
            glass: Some(Glass::Alert),
            text_joints: SWIFTUI_JOINTS,
        }
    }
}

impl Backend for Ios {
    fn holds_capture_code(&self) -> bool {
        true
    }
    fn shot_scale(&self) -> f64 {
        3.0
    }
    fn declaring_extension(&self) -> &'static str {
        "swift"
    }
    // The mac reader: an iOS scene declares no window or focus marker, and
    // the reader reads the rest of a Swift scene as on mac.
    fn declared_in(&self, file: &Path, app: &App) -> Result<Vec<Declared>, DeclaredError> {
        crate::declared::declared_in_swift(file, app)
    }
    fn harness(&self) -> Option<&'static Harness> {
        Some(&crate::harness::IOS)
    }
    fn reading(&self) -> Reading {
        Reading {
            hiding_role: |role| matches!(role, "menu" | "dialog"),
            draws_over_nothing: |_| false,
            // The iOS harness lists none of the screen under a window, so
            // only the board's list says what covers what.
            shot_lists_windows: false,
            shot_reads_fonts: false,
            shot_reads_text_selection: false,
        }
    }
    // The web row's allowances, which hold with no platform branch, but
    // for the joints of SwiftUI's texts.
    fn allowances(&self) -> Allowances {
        Allowances {
            // The boards' text is measured in the browser's font and the
            // app's in SF: they differ by up to half a point for a glyph.
            board_font_advance_points: Some(0.5),
            // Both sides draw SF. A board whose letters are at their
            // outlines' weight, as iOS draws them
            // (`-webkit-font-smoothing: antialiased`), gives 0.97 to 1.02 at
            // one weight, over 1,059 texts from 11 to 34 points. The closest
            // two weights that boards use, bold and heavy, give 1.12 with the
            // heavy on the board and 0.89 with it in the shot, and semibold
            // and bold give 1.13 and 0.88.
            one_weight_ink: Some(InkBand {
                least: 0.94,
                most: 1.07,
            }),
            sheet_omits_cancel: true,
            glass: Some(Glass::Menu),
            text_joints: SWIFTUI_JOINTS,
            ..Web.allowances()
        }
    }
}

impl Backend for Android {
    fn holds_capture_code(&self) -> bool {
        true
    }
    fn shot_scale(&self) -> f64 {
        2.0
    }
    fn declaring_extension(&self) -> &'static str {
        "kt"
    }
    fn declared_in(&self, file: &Path, app: &App) -> Result<Vec<Declared>, DeclaredError> {
        crate::declared::declared_in_kotlin(file, app)
    }
    fn harness(&self) -> Option<&'static Harness> {
        Some(&crate::harness::ANDROID)
    }
    fn reading(&self) -> Reading {
        Reading {
            hiding_role: |role| matches!(role, "menu" | "dialog"),
            draws_over_nothing: |_| false,
            // The Android harness records no window in its list (it writes
            // Compose roles, never menu or dialog).
            shot_lists_windows: false,
            shot_reads_fonts: false,
            shot_reads_text_selection: false,
        }
    }
    fn allowances(&self) -> Allowances {
        Allowances {
            // Android's native text rounds each glyph advance to a whole
            // pixel, so each glyph sets a width or a place off by up to half
            // a pixel.
            glyph_advance_pixels: Some(0.5),
            board_font_advance_points: None,
            // Both sides draw Roboto: 2,573 texts of one weight, from 11 to
            // 32 points, give 0.95 to 1.06. By the areas of Roboto's glyphs,
            // the closest two weights that boards use, semibold and bold, give
            // 0.92 to 0.93, or 1.07 to 1.09 with the bold on the board, and
            // regular against medium 0.76 to 0.80, or 1.25 to 1.31.
            one_weight_ink: Some(InkBand {
                least: 0.94,
                most: 1.07,
            }),
            sheet_omits_cancel: false,
            picture_pixels: 1.0,
            window_frame: None,
            glass: None,
            text_joints: &[" "],
        }
    }
}

impl Backend for Gpui {
    fn holds_capture_code(&self) -> bool {
        true
    }
    fn shot_scale(&self) -> f64 {
        2.0
    }
    fn declaring_extension(&self) -> &'static str {
        "rs"
    }
    fn folders(&self) -> DeclarationFolders {
        DeclarationFolders::Crates
    }
    fn component_stem(&self, name: &str) -> String {
        boards::component_key::rust_module(name)
    }
    fn is_source(&self, stem: &str) -> bool {
        !matches!(stem, "test" | "tests") && !stem.ends_with("_test") && !stem.ends_with("_tests")
    }
    fn declared_in(&self, file: &Path, app: &App) -> Result<Vec<Declared>, DeclaredError> {
        crate::declared::declared_in_rust(file, app)
    }
    fn harness(&self) -> Option<&'static Harness> {
        None
    }
    fn reading(&self) -> Reading {
        Reading {
            // An overlay, which the board reader reads as a window, hides
            // what is under it.
            hiding_role: drawing::backend::of(Platform::Gpui).window_role,
            shot_reads_fonts: true,
            shot_reads_text_selection: true,
            ..Web.reading()
        }
    }
    fn allowances(&self) -> Allowances {
        Allowances {
            picture_pixels: 0.0,
            window_frame: Some(WindowFrame::CaptionButtons),
            ..Web.allowances()
        }
    }
}

impl Backend for Web {
    fn holds_capture_code(&self) -> bool {
        false
    }
    fn shot_scale(&self) -> f64 {
        drawing::render::pages::SCALE
    }
    fn declaring_extension(&self) -> &'static str {
        "json"
    }
    fn declared_in(&self, file: &Path, app: &App) -> Result<Vec<Declared>, DeclaredError> {
        crate::declared::declared_by_name(file, app)
    }
    fn harness(&self) -> Option<&'static Harness> {
        None
    }
    fn reading(&self) -> Reading {
        Reading {
            hiding_role: |_| false,
            draws_over_nothing: |_| false,
            shot_lists_windows: true,
            shot_reads_fonts: false,
            shot_reads_text_selection: false,
        }
    }
    fn allowances(&self) -> Allowances {
        Allowances {
            glyph_advance_pixels: None,
            board_font_advance_points: None,
            one_weight_ink: None,
            sheet_omits_cancel: false,
            picture_pixels: 1.0,
            window_frame: None,
            glass: None,
            text_joints: &[" "],
        }
    }
}

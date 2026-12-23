//! What differs between platforms in the shots checker. Each platform has one
//! `Backend` that holds its facts: the words and extensions of its files, how
//! its harness source declares shots, the harness it gives apps, how a board
//! is read to compare with its shots, and what the comparison allows. No other
//! module matches on `Platform`; each asks the platform's backend (`of`).

use crate::declared::{DeclarationFolders, Declared, DeclaredError};
use crate::harness::Harness;
use crate::names::{App, Platform};
use std::path::Path;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum WindowOrder {
    BeforePage,
    AfterPage,
    WithParent,
}

/// How the board reader reads a board for a platform.
#[derive(Clone, Copy)]
pub(crate) struct Reading {
    /// Whether a Chrome role of a node is a window over the page, which the
    /// board reader reads as a tree of its own.
    pub(crate) window_role: fn(&str) -> bool,
    /// Whether a Chrome role of the root of a board's tree is a window whose
    /// picture hides the page under its box, so that an element of the page
    /// there is neither missing nor extra (`cover::under_window`). A Mac
    /// sheet or alert hides the page as a menu does, though the board
    /// reader reads only a menu as a window.
    pub(crate) hiding_role: fn(&str) -> bool,
    /// Whether a native role of a shot's node is a table's column, which the
    /// tree lists after the table's rows and which holds the rows' own cells:
    /// it draws nothing over them.
    pub(crate) column_role: fn(&str) -> bool,
    pub(crate) window_order: WindowOrder,
    /// Whether a button that opens a menu or list reads as a pop-up. Compose
    /// cannot say that of a button.
    pub(crate) menu_button_is_popup: bool,
    /// Whether the platform's shots list the windows over the screen. When
    /// not, only the board's list says what covers what.
    pub(crate) shot_lists_windows: bool,
    /// The value a board writes for a secure field holding <typed>.
    pub(crate) secure_value: fn(&str) -> String,
    /// What the board of a component's preview row takes in.
    pub(crate) row_board: RowBoard,
    /// Whether the platform's shot gives a slider the text a screen reader
    /// speaks (VoiceOver's accessibility value), rather than its number. A
    /// progress bar's shot value is a number on every platform.
    pub(crate) range_value_is_spoken: bool,
    /// Whether the platform's shots give each text's font size and weight,
    /// so that a text whose shot gives no font is one the checker could not
    /// compare. iOS gives no text's font, and Compose leaves some weights out.
    pub(crate) shot_reads_fonts: bool,
    /// Whether the platform's shots give each field's text selection, so that
    /// a field whose shot gives none selects none.
    pub(crate) shot_reads_text_selection: bool,
}

/// What the board of a component's preview row takes in, which is the frame
/// the platform's harness draws the component in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RowBoard {
    /// The row's whole cell. The harness's window grows to any cell.
    Cell,
    /// The box of the part of what the cell holds that shows. The harness
    /// draws on a screen of a fixed size, narrower than the cell of a preview
    /// row.
    Contents,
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
    /// Whether a title text's box spans the title bar, so that a board's text
    /// box is the line it sits on.
    pub(crate) spanning_title_box: bool,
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
    /// The word in a shot's file name: `<name>@<file word>.png`.
    fn file_word(&self) -> &'static str;
    /// Whether the platform's harness source holds capture code that declares
    /// its shots and takes them inside the app's own tests, rather than a fixture file that declares each shot by its name and a
    /// `shots-stage` command that serves its page.
    fn holds_capture_code(&self) -> bool;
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
    fn file_word(&self) -> &'static str {
        "macos"
    }
    fn holds_capture_code(&self) -> bool {
        true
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
            window_role: |role| role == "menu",
            hiding_role: |role| matches!(role, "menu" | "dialog"),
            column_role: |role| role == "AXColumn",
            window_order: WindowOrder::WithParent,
            menu_button_is_popup: true,
            shot_lists_windows: true,
            // Mac comparisons keep whether the field is filled, because
            // native secure controls report different numbers of bullets.
            secure_value: |typed| {
                if typed.is_empty() {
                    String::new()
                } else {
                    "\u{F79A}".to_string()
                }
            },
            row_board: RowBoard::Cell,
            range_value_is_spoken: false,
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
            spanning_title_box: true,
            picture_pixels: 1.0,
            window_frame: Some(WindowFrame::TrafficLights),
            glass: Some(Glass::Alert),
            text_joints: SWIFTUI_JOINTS,
        }
    }
}

impl Backend for Ios {
    fn file_word(&self) -> &'static str {
        "ios"
    }
    fn holds_capture_code(&self) -> bool {
        true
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
            // XCUITest lists an alert or an open menu alone: it hides the
            // screen under it from the tree, as it does from VoiceOver. A
            // board reads such a window before the screen, as on Android,
            // so its list starts with what the shot lists.
            window_role: |role| matches!(role, "menu" | "dialog"),
            hiding_role: |role| matches!(role, "menu" | "dialog"),
            column_role: |_| false,
            window_order: WindowOrder::BeforePage,
            // SwiftUI's `Menu` reads as a button on iOS.
            menu_button_is_popup: false,
            // The iOS harness lists none of the screen under a window, so
            // only the board's list says what covers what.
            shot_lists_windows: false,
            secure_value: plain_bullets,
            // A preview row's cell can be wider than the simulator's screen.
            row_board: RowBoard::Contents,
            range_value_is_spoken: true,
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
            // The browser draws SF with more ink than iOS does, and the more
            // so the smaller the text: at one weight 1.18 to 1.28 times at 12
            // points, 1.15 to 1.26 at 17, 1.11 to 1.16 at 20 and 22 and 1.01
            // at 34. A semibold board against a regular shot gives 1.62, and
            // a regular board against a semibold shot 0.84.
            one_weight_ink: Some(InkBand {
                least: 1.0,
                most: 1.45,
            }),
            sheet_omits_cancel: true,
            glass: Some(Glass::Menu),
            text_joints: SWIFTUI_JOINTS,
            ..Web.allowances()
        }
    }
}

impl Backend for Android {
    fn file_word(&self) -> &'static str {
        "android"
    }
    fn holds_capture_code(&self) -> bool {
        true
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
            window_role: |role| matches!(role, "menu" | "dialog"),
            hiding_role: |role| matches!(role, "menu" | "dialog"),
            column_role: |_| false,
            window_order: WindowOrder::BeforePage,
            menu_button_is_popup: false,
            // The Android harness records no window in its list (it writes
            // Compose roles, never menu or dialog).
            shot_lists_windows: false,
            secure_value: plain_bullets,
            row_board: RowBoard::Cell,
            range_value_is_spoken: false,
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
            spanning_title_box: false,
            picture_pixels: 1.0,
            window_frame: None,
            glass: None,
            text_joints: &[" "],
        }
    }
}

impl Backend for Gpui {
    fn file_word(&self) -> &'static str {
        "gpui"
    }
    fn holds_capture_code(&self) -> bool {
        true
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
        let overlay = |role: &str| matches!(role, "menu" | "dialog" | "alertdialog");
        Reading {
            window_order: WindowOrder::AfterPage,
            window_role: overlay,
            hiding_role: overlay,
            menu_button_is_popup: true,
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
    fn file_word(&self) -> &'static str {
        "web"
    }
    fn holds_capture_code(&self) -> bool {
        false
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
            window_role: |_| false,
            hiding_role: |_| false,
            column_role: |_| false,
            window_order: WindowOrder::WithParent,
            menu_button_is_popup: false,
            shot_lists_windows: true,
            secure_value: plain_bullets,
            row_board: RowBoard::Cell,
            range_value_is_spoken: false,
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
            spanning_title_box: false,
            picture_pixels: 1.0,
            window_frame: None,
            glass: None,
            text_joints: &[" "],
        }
    }
}

/// One bullet for each typed character, as Compose and Chrome write one.
fn plain_bullets(typed: &str) -> String {
    typed.chars().map(|_| '\u{2022}').collect()
}

/// The platform whose word in a shot's file name is <word>.
pub(crate) fn from_file_word(word: &str) -> Option<Platform> {
    Platform::ALL
        .into_iter()
        .find(|platform| of(*platform).file_word() == word)
}

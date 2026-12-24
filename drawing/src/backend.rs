//! What differs between platforms in drawing and reading a board: each
//! platform has one `Facts` (`of`), and no other module of drawing matches on
//! `Platform`. The crate `shots` adds what only its captures and comparison
//! read (its `backend` module).

use crate::names::Platform;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum WindowOrder {
    BeforePage,
    AfterPage,
    WithParent,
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

/// A platform's facts that drawing and reading its boards need.
#[derive(Clone, Copy)]
pub struct Facts {
    /// The word in a shot's file name: `<name>@<file word>.png`.
    pub(crate) file_word: &'static str,
    /// Whether a Chrome role of a node is a window over the page, which the
    /// board reader reads as a tree of its own.
    pub window_role: fn(&str) -> bool,
    pub window_order: WindowOrder,
    /// Whether a button that opens a menu or list reads as a pop-up. Compose
    /// cannot say that of a button.
    pub(crate) menu_button_is_popup: bool,
    /// The value a board writes for a secure field holding <typed>.
    pub(crate) secure_value: fn(&str) -> String,
    /// What the board of a component's preview row takes in.
    pub(crate) row_board: RowBoard,
    /// Whether the platform's shot gives a slider the text a screen reader
    /// speaks (VoiceOver's accessibility value), rather than its number. A
    /// progress bar's shot value is a number on every platform.
    pub(crate) range_value_is_spoken: bool,
    /// Whether a title text's box spans the title bar, so that a board's text
    /// box is the line it sits on.
    pub(crate) spanning_title_box: bool,
    /// Whether the platform draws each glyph at its outline's own weight,
    /// where Chrome on a Mac thickens it, so that its boards are drawn that
    /// way too.
    pub(crate) outline_weight_text: bool,
}

/// The facts of <platform>.
pub fn of(platform: Platform) -> Facts {
    match platform {
        Platform::Mac => Facts {
            file_word: "macos",
            window_role: |role| role == "menu",
            window_order: WindowOrder::WithParent,
            menu_button_is_popup: true,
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
            spanning_title_box: true,
            outline_weight_text: false,
        },
        Platform::Ios => Facts {
            file_word: "ios",
            // XCUITest lists an alert or an open menu alone: it hides the
            // screen under it from the tree, as it does from VoiceOver. A
            // board reads such a window before the screen, as on Android,
            // so its list starts with what the shot lists.
            window_role: |role| matches!(role, "menu" | "dialog"),
            window_order: WindowOrder::BeforePage,
            // SwiftUI's `Menu` reads as a button on iOS.
            menu_button_is_popup: false,
            secure_value: plain_bullets,
            // A preview row's cell can be wider than the simulator's screen.
            row_board: RowBoard::Contents,
            range_value_is_spoken: true,
            spanning_title_box: false,
            outline_weight_text: true,
        },
        Platform::Android => Facts {
            file_word: "android",
            window_role: |role| matches!(role, "menu" | "dialog"),
            window_order: WindowOrder::BeforePage,
            menu_button_is_popup: false,
            secure_value: plain_bullets,
            row_board: RowBoard::Cell,
            range_value_is_spoken: false,
            spanning_title_box: false,
            outline_weight_text: false,
        },
        Platform::Gpui => Facts {
            file_word: "gpui",
            window_role: |role| matches!(role, "menu" | "dialog" | "alertdialog"),
            window_order: WindowOrder::AfterPage,
            menu_button_is_popup: true,
            ..of(Platform::Web)
        },
        Platform::Web => Facts {
            file_word: "web",
            window_role: |_| false,
            window_order: WindowOrder::WithParent,
            menu_button_is_popup: false,
            secure_value: plain_bullets,
            row_board: RowBoard::Cell,
            range_value_is_spoken: false,
            spanning_title_box: false,
            outline_weight_text: false,
        },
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
        .find(|platform| of(*platform).file_word == word)
}

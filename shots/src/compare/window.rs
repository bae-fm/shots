//! The window's outer corners and, on macOS, the traffic lights.
//! GPUI draws caption buttons as ordinary controls.

use super::buttons::{Buttons, Fills};
use super::corners::Corners;
use super::{PictureSide, Side};
use crate::backend::WindowFrame;
use drawing::element_list::WindowShape;

pub(super) struct Window {
    corners: Corners,
    /// The buttons, when each side draws them in the same places. Buttons in
    /// other places stay in the picture comparison, which marks their area.
    buttons: Option<Buttons>,
}

impl Window {
    /// The window both pictures draw, when the shot is a native window. The
    /// board's corners are those of `window`, the window its page draws.
    pub(super) fn of(
        board: &Side,
        shot: &Side,
        window: Option<&WindowShape>,
        frame: WindowFrame,
    ) -> Option<Self> {
        let corners = Corners::of(board, shot, window, frame)?;
        let buttons = (frame == WindowFrame::TrafficLights)
            .then(|| Buttons::of(board, shot, &corners))
            .filter(|buttons| !buttons.differ());
        Some(Self { corners, buttons })
    }

    pub(super) fn corners_differ(&self) -> bool {
        self.corners.differ()
    }

    /// The fills of the buttons, when both sides draw them in the same places
    /// and in other colours, as a window that is not key draws them grey.
    pub(super) fn button_fills_differ(&self) -> Option<Fills> {
        self.buttons.as_ref().and_then(Buttons::fills_differ)
    }

    /// Whether the picture comparison reads a sample in the side's own frame:
    /// it lands inside the window and on no button.
    pub(super) fn compares(&self, picture: PictureSide, side: &Side, x: f64, y: f64) -> bool {
        self.corners.contains(picture, side, x, y)
            && !self
                .buttons
                .as_ref()
                .is_some_and(|buttons| buttons.contain(picture, x, y))
    }
}

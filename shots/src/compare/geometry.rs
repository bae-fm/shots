//! Geometry: where the pairs are in their frames, and how their text is set.
//! Each side's frame is its picture, so the checker measures each element
//! against the board's: it names each element that moved with its own move,
//! and no element that stayed, whatever share of the elements moved.

use super::normalize::Entry;
use super::{EDGE_TOLERANCE, FONT_SIZE_TOLERANCE, Warning};
use crate::shots::{Bounds, Element, Role};

/// Where the shot draws a matched element, against the board: its box on
/// each side, and how far right and down of the board's box the shot draws it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Move {
    pub(crate) board: Bounds,
    pub(crate) shot: Bounds,
    /// The shot element's index in the shot's list.
    pub(crate) shot_index: usize,
    /// The move its moved warning gives: past the tolerance, or none.
    pub(crate) by: (f64, f64),
    /// The move as measured, within the tolerance too: the shift both edges
    /// of an axis share, on each axis that says where the element is.
    pub(crate) shift: (f64, f64),
}

/// The part of the shift of a box's axis that both its edges share, however
/// little: a box that grew on one side or about its middle has none.
fn shared_shift(board_start: f64, board_len: f64, shot_start: f64, shot_len: f64) -> f64 {
    let start = shot_start - board_start;
    let end = (shot_start + shot_len) - (board_start + board_len);
    if start * end > 0.0 {
        start.signum() * start.abs().min(end.abs())
    } else {
        0.0
    }
}

/// Whether two text boxes have the same width within the tolerance and
/// <slack> points more.
fn widths_agree(board: &Bounds, shot: &Bounds, slack: f64) -> bool {
    (shot.width - board.width).abs() <= EDGE_TOLERANCE + slack
}

/// How one axis of a box differs: the shift of its start, and how much longer
/// it is.
struct Axis {
    shift: f64,
    grow: f64,
}

impl Axis {
    /// All of the box: each edge may move by the tolerance.
    fn edges(board_start: f64, board_len: f64, shot_start: f64, shot_len: f64) -> Option<Self> {
        let start = shot_start - board_start;
        let end = (shot_start + shot_len) - (board_start + board_len);
        if start.abs() <= EDGE_TOLERANCE && end.abs() <= EDGE_TOLERANCE {
            return None;
        }
        let grow = end - start;
        let common = shared_shift(board_start, board_len, shot_start, shot_len);
        // An edge past the tolerance that neither a size change nor a shared
        // shift explains is read as a shift.
        let shift = if grow.abs() <= EDGE_TOLERANCE && common.abs() <= EDGE_TOLERANCE {
            if start.abs() >= end.abs() { start } else { end }
        } else {
            common
        };
        Some(Self { shift, grow })
    }

    /// This axis with a shift of at most <place> and a growth of at most
    /// <width> left out.
    fn within(self, width: f64, place: f64) -> Self {
        Self {
            shift: if self.shift.abs() <= EDGE_TOLERANCE + place {
                0.0
            } else {
                self.shift
            },
            grow: if self.grow.abs() <= EDGE_TOLERANCE + width {
                0.0
            } else {
                self.grow
            },
        }
    }

    /// A text's start and its length.
    fn start_and_length(
        board_start: f64,
        board_len: f64,
        shot_start: f64,
        shot_len: f64,
    ) -> Option<Self> {
        let shift = shot_start - board_start;
        let grow = shot_len - board_len;
        (shift.abs() > EDGE_TOLERANCE || grow.abs() > EDGE_TOLERANCE)
            .then_some(Self { shift, grow })
    }
}

/// Whether a pair of images is a symbol the Mac boxes by the glyph it draws:
/// no larger than the board's box, which is as high as the line the symbol
/// sits in. The glyph's place in that box is the platform's, so the sides
/// share only that the glyph lies inside the box.
fn is_glyph_in_box(kind: Role, board: &Bounds, shot: &Bounds) -> bool {
    kind == Role::Image
        && shot.width <= board.width + EDGE_TOLERANCE
        && shot.height <= board.height + EDGE_TOLERANCE
}

/// Whether `shot` lies inside `board`, each edge within the tolerance.
fn lies_inside(board: &Bounds, shot: &Bounds) -> bool {
    shot.x >= board.x - EDGE_TOLERANCE
        && shot.y >= board.y - EDGE_TOLERANCE
        && shot.x + shot.width <= board.x + board.width + EDGE_TOLERANCE
        && shot.y + shot.height <= board.y + board.height + EDGE_TOLERANCE
}

/// Whether the text <board> or its pair <shot> is set on more than one line:
/// taller than one and a half times its font size.
fn has_several_lines(board: &Element, shot: &Element) -> bool {
    [board, shot].into_iter().any(|e| {
        e.text
            .as_ref()
            .and_then(|text| text.size)
            .is_some_and(|size| e.bounds.height > size * 1.5)
    })
}

/// The glyphs of the labels of <pairs> that start at or left of the left edge
/// of <at>, a box of <board>, and share most of its height: its own label and
/// those before it on its line.
fn glyphs_up_to(board: &[Element], pairs: &[(Entry, Entry)], at: &Bounds) -> usize {
    pairs
        .iter()
        .map(|(other, _)| other)
        .filter(|other| {
            let there = other.bounds(board);
            let shared = (at.y + at.height).min(there.y + there.height) - at.y.max(there.y);
            there.x <= at.x && shared > at.height.min(there.height) / 2.0
        })
        .map(|labelled| labelled.words.chars().count())
        .sum()
}

/// Whether `shot` is a container of the board's text box: wider, and holding
/// it on every side, each edge within the tolerance, with its middle height
/// the board's within the tolerance.
fn spans_container(board: &Bounds, shot: &Bounds) -> bool {
    let middle = |b: &Bounds| b.y + b.height / 2.0;
    lies_inside(shot, board)
        && shot.width > board.width + EDGE_TOLERANCE
        && (middle(shot) - middle(board)).abs() <= EDGE_TOLERANCE
}

/// Each pair's move, and the geometry warnings of the pairs.
/// A platform that rounds each glyph advance to a whole pixel (Android's
/// native text) sets a text's width and place off by `glyph_slack` points for
/// each glyph that sets them: a width by the glyphs of its label, a place by
/// the glyphs of the labels before it on its line and its own. It holds for
/// every element with a label, a text and a control alike (a chip's width and
/// place come from its label), also for a control that no label sizes, which
/// the checker cannot tell from a chip.
///
/// When `wraps_by_font` (the board's font differs from the shot's, so
/// `glyph_slack` is the font's), a text of several lines on either side may
/// wrap at another word, so its height is not compared: no board or app change
/// closes a line count that the two fonts set apart.
pub(crate) fn boxes(
    board: &[Element],
    shot: &[Element],
    pairs: &[(Entry, Entry)],
    glyph_slack: f64,
    wraps_by_font: bool,
) -> (Vec<Move>, Vec<Warning>) {
    let (mut moves, mut warnings) = (Vec::new(), Vec::new());
    for (b, s) in pairs {
        let (from, to) = (b.bounds(board), &shot[s.index]);
        let to_bounds = to.bounds;
        let width_slack = glyph_slack * b.words.chars().count() as f64;
        let place_slack = glyph_slack * glyphs_up_to(board, pairs, &from) as f64;
        // How far the element moved, on each axis that says where it is.
        let mut shift = (0.0, 0.0);
        let (horizontal, vertical) = if b.kind == Role::Text {
            let same_width = widths_agree(&from, &to_bounds, width_slack);
            let in_container = spans_container(&from, &to_bounds);
            if same_width {
                shift.0 = shared_shift(from.x, from.width, to_bounds.x, to_bounds.width);
            }
            if !in_container {
                shift.1 = shared_shift(from.y, from.height, to_bounds.y, to_bounds.height);
            }
            // A platform's text box may span its container, so its left edge
            // and width say something only where the two widths agree.
            (
                same_width
                    .then(|| {
                        Axis::start_and_length(from.x, from.width, to_bounds.x, to_bounds.width)
                    })
                    .flatten()
                    .map(|axis| axis.within(width_slack, place_slack)),
                // A text box that spans its container, as the Mac's window
                // title spans its bar, holds the board's box and shares its
                // middle height: the text sits where the board draws it.
                (!in_container)
                    .then(|| {
                        Axis::start_and_length(from.y, from.height, to_bounds.y, to_bounds.height)
                    })
                    .flatten()
                    .map(|axis| {
                        if wraps_by_font && has_several_lines(&board[b.index], to) {
                            Axis { grow: 0.0, ..axis }
                        } else {
                            axis
                        }
                    }),
            )
        } else if is_glyph_in_box(b.kind, &from, &to_bounds) && lies_inside(&from, &to_bounds) {
            (None, None)
        } else {
            shift = (
                shared_shift(from.x, from.width, to_bounds.x, to_bounds.width),
                shared_shift(from.y, from.height, to_bounds.y, to_bounds.height),
            );
            (
                Axis::edges(from.x, from.width, to_bounds.x, to_bounds.width)
                    .map(|axis| axis.within(width_slack, place_slack)),
                Axis::edges(from.y, from.height, to_bounds.y, to_bounds.height),
            )
        };
        let moved = |axis: &Option<Axis>| {
            axis.as_ref().map_or(0.0, |a| {
                if a.shift.abs() > EDGE_TOLERANCE {
                    a.shift
                } else {
                    0.0
                }
            })
        };
        let grown = |axis: &Option<Axis>| {
            axis.as_ref().map_or(0.0, |a| {
                if a.grow.abs() > EDGE_TOLERANCE {
                    a.grow
                } else {
                    0.0
                }
            })
        };
        let (dx, dy) = (moved(&horizontal), moved(&vertical));
        moves.push(Move {
            board: from,
            shot: to_bounds,
            shot_index: s.index,
            by: (dx, dy),
            shift,
        });
        if dx != 0.0 || dy != 0.0 {
            warnings.push(Warning::Moved {
                entry: b.clone(),
                dx,
                dy,
            });
        }
        let (dw, dh) = (grown(&horizontal), grown(&vertical));
        if dw != 0.0 || dh != 0.0 {
            warnings.push(Warning::Resized {
                entry: b.clone(),
                dw,
                dh,
            });
        }
    }
    (moves, warnings)
}

/// The font warnings of the text pairs: size past the tolerance, and any
/// weight difference, where both sides give them.
pub(crate) fn fonts(board: &[Element], shot: &[Element], pairs: &[(Entry, Entry)]) -> Vec<Warning> {
    let mut warnings = Vec::new();
    for (b, s) in pairs {
        let (Some(from), Some(to)) = (&board[b.index].text, &shot[s.index].text) else {
            continue;
        };
        if let (Some(from), Some(to)) = (from.size, to.size)
            && (from - to).abs() > FONT_SIZE_TOLERANCE
        {
            warnings.push(Warning::FontSize {
                entry: b.clone(),
                board: from,
                shot: to,
            });
        }
        if let (Some(from), Some(to)) = (from.weight, to.weight)
            && from != to
        {
            warnings.push(Warning::FontWeight {
                entry: b.clone(),
                board: from,
                shot: to,
            });
        }
    }
    warnings
}

#[cfg(test)]
#[path = "geometry_tests.rs"]
mod tests;

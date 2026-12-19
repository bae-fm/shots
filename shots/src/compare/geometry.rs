//! Geometry: where the pairs draw in their frames, and how their text is set.
//! Each side's frame is its picture, so the checker measures what each element
//! draws against what the board's draws: it names each element that moved
//! with its own move, and no element that stayed, whatever share of the
//! elements moved. A box is a touch area or a layout slot as often as it is
//! the drawing, so two boxes around one drawing say nothing.

use super::cover;
use super::ink::{Ink, Unmeasured, edges, inked};
use super::normalize::Entry;
use super::{EDGE_TOLERANCE, FONT_SIZE_TOLERANCE, INK_TOLERANCE, Side, Warning, past_tolerance};
use crate::backend;
use crate::names::Platform;
use crate::shots::{Bounds, Element, Role};

/// Where the shot draws a matched element, against the board: its box on
/// each side, and how far right and down of what the board draws there the
/// shot draws it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Move {
    pub(crate) board: Bounds,
    pub(crate) shot: Bounds,
    /// The shot element's index in the shot's list.
    pub(crate) shot_index: usize,
    /// The move its moved warning gives: past the tolerance, or none.
    pub(crate) by: (f64, f64),
    /// The move as measured, within the tolerance too: the shift both edges
    /// of the drawing share, on each axis.
    pub(crate) shift: (f64, f64),
}

/// The part of the shift of an axis of a drawing that both its edges share,
/// however little: a drawing that grew on one side or about its middle has
/// none.
fn shared_shift(board_start: f64, board_len: f64, shot_start: f64, shot_len: f64) -> f64 {
    let start = shot_start - board_start;
    let end = (shot_start + shot_len) - (board_start + board_len);
    if start * end > 0.0 {
        start.signum() * start.abs().min(end.abs())
    } else {
        0.0
    }
}

/// How one axis of a drawing differs: the shift of its start, and how much
/// longer it is.
struct Axis {
    shift: f64,
    grow: f64,
}

impl Axis {
    /// Both ends of the drawing: each edge may move by the tolerance.
    fn edges(board_start: f64, board_len: f64, shot_start: f64, shot_len: f64) -> Option<Self> {
        let start = shot_start - board_start;
        let end = (shot_start + shot_len) - (board_start + board_len);
        if start.abs() <= INK_TOLERANCE && end.abs() <= INK_TOLERANCE {
            return None;
        }
        let grow = end - start;
        let common = shared_shift(board_start, board_len, shot_start, shot_len);
        // An edge past the tolerance that neither a size change nor a shared
        // shift explains is read as a shift.
        let shift = if grow.abs() <= INK_TOLERANCE && common.abs() <= INK_TOLERANCE {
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
            shift: if self.shift.abs() <= INK_TOLERANCE + place {
                0.0
            } else {
                self.shift
            },
            grow: if self.grow.abs() <= INK_TOLERANCE + width {
                0.0
            } else {
                self.grow
            },
        }
    }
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

/// The glyphs of the labels of <pairs> other than <entry>'s that start at or
/// left of the left edge of <entry>'s box in <board> and share most of its
/// height: those before it on its line.
fn glyphs_before(board: &[Element], pairs: &[(Entry, Entry)], entry: &Entry) -> usize {
    let at = entry.bounds(board);
    pairs
        .iter()
        .map(|(other, _)| other)
        .filter(|other| {
            if other.index == entry.index {
                return false;
            }
            let there = other.bounds(board);
            let shared = (at.y + at.height).min(there.y + there.height) - at.y.max(there.y);
            there.x <= at.x && shared > at.height.min(there.height) / 2.0
        })
        .map(|labelled| labelled.words.chars().count())
        .sum()
}

/// The span of one axis in which a side measures a pair's drawing, as start
/// and length, from its own box's span <own> and the other side's <other>.
/// Where one span holds the other, within the box tolerance, it is the union
/// of the two, the same on both sides: a box may be smaller than what it
/// draws, as a slider's box of its track is smaller than its knob, or hold a
/// text that the other side's box hugs, aligned to either end. Where neither
/// holds the other, the element moved, and the span is the side's own, grown
/// about its middle to the other's length: the gap between the two boxes holds
/// other elements.
fn measured_span(own: (f64, f64), other: (f64, f64)) -> (f64, f64) {
    let end = |span: (f64, f64)| span.0 + span.1;
    let holds = |outer: (f64, f64), inner: (f64, f64)| {
        outer.0 <= inner.0 + EDGE_TOLERANCE && end(outer) >= end(inner) - EDGE_TOLERANCE
    };
    if holds(own, other) || holds(other, own) {
        let start = own.0.min(other.0);
        (start, end(own).max(end(other)) - start)
    } else {
        let grow = (other.1 - own.1).max(0.0) / 2.0;
        (own.0 - grow, own.1 + 2.0 * grow)
    }
}

/// The area of one side in which a pair's drawing is measured, from the
/// side's box <own> and the other side's <other> ([`measured_span`]).
fn measured_area(own: Bounds, other: Bounds) -> Bounds {
    let (x, width) = measured_span((own.x, own.width), (other.x, other.width));
    let (y, height) = measured_span((own.y, own.height), (other.y, other.height));
    Bounds {
        x,
        y,
        width,
        height,
    }
}

/// Each pair's move and the moved and resized warnings of the pairs, from
/// what each draws: its ink ([`Inked::ink`](super::ink::Inked::ink)) on each
/// side, measured in an area of its two boxes ([`measured_area`]), at the
/// edges that the two sides' ink gives ([`edges`]). A pair that draws nothing
/// on a side, or whose area the measure cannot read there, has no move and
/// warns of no place or size: the colour and region checks speak for a
/// drawing that one side lacks, and a note names the pair and why. A pair
/// that something draws over on either side ([`cover::over`]) is not measured
/// either: its box holds the cover's pixels, which would read as the
/// element's move or resize.
///
/// A platform that rounds each glyph advance to a whole pixel (Android's
/// native text) sets a text's width and place off by `glyph_slack` points for
/// each glyph that sets them: a width by the glyphs of its label, a place by
/// the glyphs of the labels before it on its line. Its own glyphs move one of
/// its edges, or both apart, so they move no part of it that both edges
/// share. It holds for
/// every element with a label, a text and a control alike (a chip's width and
/// place come from its label), also for a control that no label sizes, which
/// the checker cannot tell from a chip.
///
/// When `wraps_by_font` (the board's font differs from the shot's, so
/// `glyph_slack` is the font's), a text of several lines on either side may
/// wrap at another word, so its size is not compared: no board or app change
/// closes a line count or a line length that the two fonts set apart.
pub(crate) fn drawn_places(
    platform: Platform,
    board: &Side,
    shot: &Side,
    pairs: &[(Entry, Entry)],
    glyph_slack: f64,
    wraps_by_font: bool,
) -> (Vec<Move>, Vec<Warning>) {
    let (board_ink, shot_ink) = inked(board, shot);
    let (mut moves, mut warnings) = (Vec::new(), Vec::new());
    for (b, s) in pairs {
        if let Some(over) =
            cover::over(platform, board, shot, b, s).filter(|over| over.is_drawn_over())
        {
            crate::log::note(format_args!(
                "place and size of {:?} “{}” not compared: {over}",
                b.kind, b.words
            ));
            continue;
        }
        let (board_box, shot_box) = (b.bounds(board.elements), s.bounds(shot.elements));
        let (from, to) = match (
            board_ink.ink(measured_area(board_box, shot_box)),
            shot_ink.ink(measured_area(shot_box, board_box)),
        ) {
            (Ok(Some(from)), Ok(Some(to))) => edges(&from, &to),
            (from, to) => {
                let lacks = |side: &str, ink: Result<Option<Ink>, Unmeasured>| match ink {
                    Ok(Some(_)) => None,
                    Ok(None) => Some(format!("the {side} draws nothing in its area")),
                    Err(why) => Some(format!("the {side}'s area {why}")),
                };
                let why: Vec<String> = [lacks("board", from), lacks("shot", to)]
                    .into_iter()
                    .flatten()
                    .collect();
                crate::log::note(format_args!(
                    "place and size of {:?} “{}” not compared: {}",
                    b.kind,
                    b.words,
                    why.join("; ")
                ));
                continue;
            }
        };
        let width_slack = glyph_slack * b.words.chars().count() as f64;
        let place_slack = glyph_slack * glyphs_before(board.elements, pairs, b) as f64;
        let rewraps = b.kind == Role::Text
            && wraps_by_font
            && has_several_lines(&board.elements[b.index], &shot.elements[s.index]);
        let sized = |axis: Axis| {
            if rewraps {
                Axis { grow: 0.0, ..axis }
            } else {
                axis
            }
        };
        let horizontal = Axis::edges(from.x, from.width, to.x, to.width)
            .map(|axis| sized(axis).within(width_slack, place_slack));
        let vertical = Axis::edges(from.y, from.height, to.y, to.height).map(sized);
        let moved = |axis: &Option<Axis>| axis.as_ref().map_or(0.0, |a| past_tolerance(a.shift));
        let grown = |axis: &Option<Axis>| axis.as_ref().map_or(0.0, |a| past_tolerance(a.grow));
        let (dx, dy) = (moved(&horizontal), moved(&vertical));
        moves.push(Move {
            board: board_box,
            shot: shot_box,
            shot_index: s.index,
            by: (dx, dy),
            shift: (
                shared_shift(from.x, from.width, to.x, to.width),
                shared_shift(from.y, from.height, to.y, to.height),
            ),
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
/// weight difference, where both sides give them. On a platform whose shots
/// give each text's font (`Reading::shot_reads_fonts`), a text whose board
/// gives a size or a weight that its shot does not is one the checker could
/// not compare, and says so.
pub(crate) fn fonts(
    platform: Platform,
    board: &[Element],
    shot: &[Element],
    pairs: &[(Entry, Entry)],
) -> Vec<Warning> {
    let reads_fonts = backend::of(platform).reading().shot_reads_fonts;
    let mut warnings = Vec::new();
    for (b, s) in pairs {
        let Some(from) = &board[b.index].text else {
            continue;
        };
        let to = shot[s.index].text.as_ref();
        let (size, weight) = (to.and_then(|t| t.size), to.and_then(|t| t.weight));
        if reads_fonts
            && b.kind == Role::Text
            && ((from.size.is_some() && size.is_none())
                || (from.weight.is_some() && weight.is_none()))
        {
            warnings.push(Warning::FontUnavailable { entry: b.clone() });
        }
        if let (Some(from), Some(to)) = (from.size, size)
            && (from - to).abs() > FONT_SIZE_TOLERANCE
        {
            warnings.push(Warning::FontSize {
                entry: b.clone(),
                board: from,
                shot: to,
            });
        }
        if let (Some(from), Some(to)) = (from.weight, weight)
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

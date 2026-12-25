//! Geometry: where the pairs draw in their frames, and how their text is set.
//! Each side's frame is its picture, so the checker measures what each element
//! draws against what the board's draws: it names each element that moved
//! with its own move, and no element that stayed, whatever share of the
//! elements moved. A box is a touch area or a layout slot as often as it is
//! the drawing, so two boxes around one drawing say nothing.

use super::cover;
use super::ink::{Background, Ink, Unmeasured, edges, inked};
use super::normalize::Entry;
use super::{EDGE_TOLERANCE, FONT_SIZE_TOLERANCE, INK_TOLERANCE, Side, Warning, past_tolerance};
use super::{labels, lines};
use crate::backend;
use drawing::element_list::{Bounds, Element, Role};
use drawing::names::Platform;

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
    /// The move as measured, within the tolerance too: the shift that the
    /// edges that show of the drawing give, on each axis ([`shared_shift`]).
    /// None for a pair that something draws over, whose place the pixels do
    /// not show: its boxes give `by`.
    pub(crate) shift: Option<(f64, f64)>,
}

/// Which edges of one axis of a drawing show where it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shows {
    /// Both edges.
    Both,
    /// Both edges, the start leading: a text of several lines, whose end edge
    /// moves with where its lines break.
    StartLeads,
    /// The start edge alone: a frame cuts the drawing's end.
    Start,
    /// The end edge alone: a frame cuts the drawing's start.
    End,
    /// Neither: a frame cuts both ends.
    Neither,
}

impl Shows {
    /// The edges that show of an axis of a drawing whose boxes span
    /// <board_box> and <shot_box>, each as (start, length), in frames
    /// <board_frame> and <shot_frame> long, when <text_lines> says it is a text
    /// of several lines. A box that runs past its frame by more than half a
    /// point has its drawing cut there: the ink edge there is the frame's.
    fn of(
        (board_box, board_frame): ((f64, f64), f64),
        (shot_box, shot_frame): ((f64, f64), f64),
        text_lines: bool,
    ) -> Self {
        let cut = |(start, length): (f64, f64), frame: f64| {
            (start < -CUT_PAST, start + length > frame + CUT_PAST)
        };
        let (board_start, board_end) = cut(board_box, board_frame);
        let (shot_start, shot_end) = cut(shot_box, shot_frame);
        match (board_start || shot_start, board_end || shot_end) {
            (true, true) => Self::Neither,
            (true, false) => Self::End,
            (false, true) => Self::Start,
            (false, false) if text_lines => Self::StartLeads,
            (false, false) => Self::Both,
        }
    }
}

/// How far past its frame, in points, a box runs before the frame cuts what
/// it draws.
const CUT_PAST: f64 = 0.5;

/// The shift of an axis of a drawing that the edges that show of it
/// (<shows>) give, however little: the part of the shift that both its edges
/// share, the leading edge's when both move the same way, or the one edge's
/// that shows. A drawing that grew on one side or about its middle, both
/// edges showing, has none.
fn shared_shift(
    board_start: f64,
    board_len: f64,
    shot_start: f64,
    shot_len: f64,
    shows: Shows,
) -> f64 {
    let start = shot_start - board_start;
    let end = (shot_start + shot_len) - (board_start + board_len);
    let same_way = start * end > 0.0;
    match shows {
        Shows::Both if same_way => start.signum() * start.abs().min(end.abs()),
        Shows::StartLeads if same_way => start,
        Shows::Both | Shows::StartLeads | Shows::Neither => 0.0,
        Shows::Start => start,
        Shows::End => end,
    }
}

/// How far right and down of <board> the box <shot> lies: on each axis, the
/// part of the shift that both edges share ([`shared_shift`]).
pub(super) fn shared_move(board: Bounds, shot: Bounds) -> (f64, f64) {
    (
        shared_shift(board.x, board.width, shot.x, shot.width, Shows::Both),
        shared_shift(board.y, board.height, shot.y, shot.height, Shows::Both),
    )
}

/// How one axis of a drawing differs: the shift of its start, and how much
/// longer it is.
struct Axis {
    shift: f64,
    grow: f64,
}

impl Axis {
    /// Both ends of the drawing, of which <shows> show: each edge may move by
    /// the tolerance. A cut drawing has no length to compare.
    fn edges(
        board_start: f64,
        board_len: f64,
        shot_start: f64,
        shot_len: f64,
        shows: Shows,
    ) -> Option<Self> {
        let start = shot_start - board_start;
        let end = (shot_start + shot_len) - (board_start + board_len);
        if start.abs() <= INK_TOLERANCE && end.abs() <= INK_TOLERANCE {
            return None;
        }
        let common = shared_shift(board_start, board_len, shot_start, shot_len, shows);
        if matches!(shows, Shows::Start | Shows::End | Shows::Neither) {
            return Some(Self {
                shift: common,
                grow: 0.0,
            });
        }
        let grow = end - start;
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

/// The glyphs that <entry> draws: its words' characters for a text and for a
/// control that draws its label as text (a button, a link, a tab, a toggle or
/// radio and its chip, a pop-up's choice); none for a slider, a progress
/// indicator, a field, a stepper, an image or other element, whose label only
/// an accessibility reader speaks.
fn drawn_glyphs(entry: &Entry) -> usize {
    match entry.kind {
        Role::Text
        | Role::Button
        | Role::Link
        | Role::Tab
        | Role::Toggle
        | Role::Radio
        | Role::Popup => entry.words.chars().count(),
        Role::Slider | Role::Progress | Role::Field | Role::Stepper | Role::Image | Role::Other => {
            0
        }
    }
}

/// The glyphs drawn ([`drawn_glyphs`]) by the pairs other than <entry> that
/// start at or left of the left edge of <entry>'s box in <board> and share
/// most of its height: those before it on its line.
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
        .map(drawn_glyphs)
        .sum()
}

/// A span of one axis, as start and length.
type Span = (f64, f64);

/// The spans of one axis in which a side measures a pair's drawing, from its
/// own box's span <own> and the other side's <other>: the span of its area,
/// and within it the span in which a neighbour's drawing is read too.
/// Where one span holds the other, within the box tolerance, the area's is
/// the union of the two, the same on both sides: a box may be smaller than
/// what it draws, as a slider's box of its track is smaller than its knob, or
/// hold a text that the other side's box hugs, aligned to either end. A
/// neighbour is then read in the part the two spans share, also the same on
/// both sides, so that its drawing counts on both or on neither. Where
/// neither span holds the other, the element moved: the area's span is the
/// side's own, grown about its middle to the other's length, since the gap
/// between the two boxes holds other elements, and a neighbour is read in the
/// side's own span.
fn measured_spans(own: Span, other: Span) -> (Span, Span) {
    let end = |span: Span| span.0 + span.1;
    if spans(own, other) || spans(other, own) {
        let (first, last) = (own.0.min(other.0), own.0.max(other.0));
        (
            (first, end(own).max(end(other)) - first),
            (last, end(own).min(end(other)) - last),
        )
    } else {
        let grow = (other.1 - own.1).max(0.0) / 2.0;
        ((own.0 - grow, own.1 + 2.0 * grow), own)
    }
}

/// Where one side measures a pair's drawing ([`measured_spans`]).
struct Measure {
    /// The area in which the drawing is measured.
    area: Bounds,
    /// The box outside which what a neighbour draws in the area is left out.
    neighbours: Bounds,
}

impl Measure {
    /// The measure of the side whose box of the pair is <own>, against the
    /// other side's <other>.
    fn of(own: Bounds, other: Bounds) -> Self {
        let (x, neighbours_x) = measured_spans((own.x, own.width), (other.x, other.width));
        let (y, neighbours_y) = measured_spans((own.y, own.height), (other.y, other.height));
        Self {
            area: Bounds::spanning(x, y),
            neighbours: Bounds::spanning(neighbours_x, neighbours_y),
        }
    }

    /// The parts of a neighbour's box <there> that the measure leaves out.
    fn hidden(&self, there: Bounds) -> impl Iterator<Item = Bounds> {
        let neighbours = self.neighbours;
        there
            .inside(self.area)
            .into_iter()
            .flat_map(move |there| outside(there, neighbours))
    }
}

/// Whether the span <outer> holds the span <inner>, each as start and
/// length on one axis, within the box tolerance at each end.
fn spans(outer: (f64, f64), inner: (f64, f64)) -> bool {
    outer.0 <= inner.0 + EDGE_TOLERANCE && outer.0 + outer.1 >= inner.0 + inner.1 - EDGE_TOLERANCE
}

/// Whether <outer> holds <inner>, within the box tolerance on each edge.
fn holds(outer: Bounds, inner: Bounds) -> bool {
    spans((outer.x, outer.width), (inner.x, inner.width))
        && spans((outer.y, outer.height), (inner.y, inner.height))
}

/// The parts of <area> outside <own>: the strips of <area> left of, right
/// of, above and below <own>, none where <area> lies within it.
fn outside(area: Bounds, own: Bounds) -> impl Iterator<Item = Bounds> {
    let (right, bottom) = (area.x + area.width, area.y + area.height);
    let (own_right, own_bottom) = (own.x + own.width, own.y + own.height);
    let (left, inner_right) = (area.x.max(own.x), right.min(own_right));
    let strip = |x: f64, y: f64, to_x: f64, to_y: f64| {
        (to_x > x && to_y > y).then_some(Bounds {
            x,
            y,
            width: to_x - x,
            height: to_y - y,
        })
    };
    [
        strip(area.x, area.y, right.min(own.x), bottom),
        strip(area.x.max(own_right), area.y, right, bottom),
        strip(left, area.y, inner_right, bottom.min(own.y)),
        strip(left, area.y.max(own_bottom), inner_right, bottom),
    ]
    .into_iter()
    .flatten()
}

/// What the measures <measures> of the pair <measured> leave out of the board
/// and of the shot, in the lists <lists>: what the other elements of <pairs>
/// draw in each side's area, outside the box in which a neighbour is read,
/// such as a glyph or the fill of a selected radio, is no part of the pair's
/// drawing. Nor is what the windows <over> draw there, the boxes that the board
/// draws over the pair ([`cover::windows_over`]): one side's box of the pair
/// can run under a menu that the other side's ends beside. Two kinds of element
/// are left as they are, on both sides when either side's list shows one of
/// them. An element inside the measured one or around it draws part of it, as a
/// control's knob does, or draws around it, as its container does. An element
/// whose box holds the measured one's, such as the sentence of a link, draws
/// around it too, and the measured element can draw past its own box into that
/// box.
fn beside(
    lists: (&[Element], &[Element]),
    pairs: &[(Entry, Entry)],
    measured: (&Entry, &Entry),
    measures: (&Measure, &Measure),
    over: &[Bounds],
) -> (Vec<Bounds>, Vec<Bounds>) {
    let around = |list: &[Element], measured: &Entry, other: &Entry| {
        nested(list, measured, other) || holds(other.bounds(list), measured.bounds(list))
    };
    let hidden = |measure: &Measure| over.iter().flat_map(|at| measure.hidden(*at)).collect();
    let (mut board, mut shot): (Vec<Bounds>, Vec<Bounds>) =
        (hidden(measures.0), hidden(measures.1));
    for (b, s) in pairs {
        if b.index == measured.0.index
            || around(lists.0, measured.0, b)
            || around(lists.1, measured.1, s)
        {
            continue;
        }
        board.extend(measures.0.hidden(b.bounds(lists.0)));
        shot.extend(measures.1.hidden(s.bounds(lists.1)));
    }
    (board, shot)
}

/// Whether an element of the entry <first> holds an element of <second> in
/// the tree of <list>, or the other way round.
fn nested(list: &[Element], first: &Entry, second: &Entry) -> bool {
    let of_second = second.elements(list);
    first.elements(list).into_iter().any(|a| {
        of_second
            .iter()
            .any(|&b| cover::descends_from(list, a, b) || cover::descends_from(list, b, a))
    })
}

/// Each pair's move and the moved and resized warnings of the pairs, from
/// what each draws: its ink ([`Inked::ink`](super::ink::Inked::ink)) on each
/// side, measured in an area of its two boxes ([`Measure`]) without what its
/// neighbours draw there ([`beside`]), at the edges that the two sides' ink
/// gives ([`edges`]). A pair that draws nothing on a side, or whose area the
/// measure cannot read there, has no move and warns of no place or size: the
/// colour and region checks speak for a drawing that one side lacks, and a
/// note names the pair and why. A pair that something draws over on either
/// side ([`cover::over`]) is not measured either: its box holds the cover's
/// pixels, which would read as the element's move or resize.
///
/// A move is the shift the edges that show give ([`Shows`]): an edge that the
/// frame cuts says nothing of where the drawing is, and a text of several
/// lines is placed by its start, its end moving with where its lines break.
///
/// A platform that rounds each glyph advance to a whole pixel (Android's
/// native text) sets a text's width and place off by `glyph_slack` points for
/// each glyph that sets them: a width by the glyphs it draws, a place by the
/// glyphs drawn before it on its line ([`drawn_glyphs`]). Its own glyphs move
/// one of its edges, or both apart, so they move no part of it that both
/// edges share. It holds for a text and for a control that draws its label
/// (a chip's width and place come from its label), also for such a control
/// that no label sizes, which the checker cannot tell from a chip; a slider
/// or a field, whose label is not drawn, keeps the tolerance alone.
///
/// A text of several lines on either side that both sides set on as many
/// lines, breaking them at other words, warns of its line breaks
/// ([`lines::breaks`]).
///
/// When `wraps_by_font` (the board's font differs from the shot's, so
/// `glyph_slack` is the font's), a text of several lines on either side may
/// wrap at another word, so its size is not compared: no board or app change
/// closes a line count or a line length that the two fonts set apart.
///
/// <materials> are the boxes the system fills with its material in the shot,
/// whose rims take no part in the measure on either side
/// ([`super::ink::Inked::hiding_rims`]).
pub(crate) fn drawn_places(
    platform: Platform,
    board: &Side,
    shot: &Side,
    materials: &[Bounds],
    pairs: &[(Entry, Entry)],
    glyph_slack: f64,
    wraps_by_font: bool,
) -> (Vec<Move>, Vec<Warning>) {
    let (board_ink, shot_ink) = inked(board, shot);
    let (board_ink, shot_ink) = (
        board_ink.hiding_rims(materials),
        shot_ink.hiding_rims(materials),
    );
    let (mut moves, mut warnings) = (Vec::new(), Vec::new());
    for (b, s) in pairs {
        if let Some(texts) = &board.elements[b.index].label_texts {
            labels::warn(
                platform,
                (&board_ink, b),
                (&shot_ink, s),
                texts,
                &mut warnings,
            );
        }
        if let Some(over) =
            cover::over(platform, board, shot, b, s).filter(|over| over.is_drawn_over())
        {
            drawing::log::note(format_args!(
                "place and size of {:?} “{}” not compared: {over}",
                b.kind, b.words
            ));
            // The region grid still places the pair where the lists say it
            // is: the cover's pixels measure nothing.
            let (from, to) = (b.bounds(board.elements), s.bounds(shot.elements));
            let (dx, dy) = shared_move(from, to);
            moves.push(Move {
                board: from,
                shot: to,
                shot_index: s.index,
                by: (past_tolerance(dx), past_tolerance(dy)),
                shift: None,
            });
            continue;
        }
        let (board_box, shot_box) = (b.bounds(board.elements), s.bounds(shot.elements));
        let (board_measure, shot_measure) = (
            Measure::of(board_box, shot_box),
            Measure::of(shot_box, board_box),
        );
        let (board_hidden, shot_hidden) = beside(
            (board.elements, shot.elements),
            pairs,
            (b, s),
            (&board_measure, &shot_measure),
            &cover::windows_over(platform, board.elements, b),
        );
        let (board_area, shot_area) = (board_measure.area, shot_measure.area);
        let board_ink = board_ink.hiding_inside(board_area, board_hidden);
        let shot_ink = shot_ink.hiding_inside(shot_area, shot_hidden);
        let board_background = Background::for_role(b, platform);
        let shot_background = Background::for_role(s, platform);
        let (from, to) = match (
            board_ink.ink(board_area, board_background),
            shot_ink.ink(shot_area, shot_background),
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
                drawing::log::note(format_args!(
                    "place and size of {:?} “{}” not compared: {}",
                    b.kind,
                    b.words,
                    why.join("; ")
                ));
                continue;
            }
        };
        let width_slack = glyph_slack * drawn_glyphs(b) as f64;
        let place_slack = glyph_slack * glyphs_before(board.elements, pairs, b) as f64;
        let text_lines = b.kind == Role::Text
            && has_several_lines(&board.elements[b.index], &shot.elements[s.index]);
        let rewraps = wraps_by_font && text_lines;
        if text_lines && let Some(size) = board.elements[b.index].text.as_ref().and_then(|t| t.size)
        {
            match lines::breaks(
                (&board_ink, board_area, board_background),
                (&shot_ink, shot_area, shot_background),
                size,
            ) {
                Ok(Some(breaks)) => warnings.push(Warning::LineBreaks {
                    entry: b.clone(),
                    label: None,
                    breaks,
                }),
                Ok(None) => {}
                Err(why) => drawing::log::note(format_args!(
                    "line breaks of “{}” not compared: an area {why}",
                    b.words
                )),
            }
        }
        let sized = |axis: Axis| {
            if rewraps {
                Axis { grow: 0.0, ..axis }
            } else {
                axis
            }
        };
        let frame = |side: &Side| {
            let picture = side.picture;
            (
                f64::from(picture.width) / side.scale,
                f64::from(picture.height) / side.scale,
            )
        };
        let (board_frame, shot_frame) = (frame(board), frame(shot));
        let across = Shows::of(
            ((board_box.x, board_box.width), board_frame.0),
            ((shot_box.x, shot_box.width), shot_frame.0),
            text_lines,
        );
        let down = Shows::of(
            ((board_box.y, board_box.height), board_frame.1),
            ((shot_box.y, shot_box.height), shot_frame.1),
            text_lines,
        );
        let horizontal = Axis::edges(from.x, from.width, to.x, to.width, across)
            .map(|axis| sized(axis).within(width_slack, place_slack));
        let vertical = Axis::edges(from.y, from.height, to.y, to.height, down).map(sized);
        let moved = |axis: &Option<Axis>| axis.as_ref().map_or(0.0, |a| past_tolerance(a.shift));
        let grown = |axis: &Option<Axis>| axis.as_ref().map_or(0.0, |a| past_tolerance(a.grow));
        let (dx, dy) = (moved(&horizontal), moved(&vertical));
        moves.push(Move {
            board: board_box,
            shot: shot_box,
            shot_index: s.index,
            by: (dx, dy),
            shift: Some((
                shared_shift(from.x, from.width, to.x, to.width, across),
                shared_shift(from.y, from.height, to.y, to.height, down),
            )),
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

/// The font warnings of the text pairs: size past the tolerance, any weight
/// difference, and a family of another design, where both sides give them.
/// On a platform whose shots give each text's font
/// (`Reading::shot_reads_fonts`), a text whose board gives a size, a weight
/// or a family that its shot does not is one the checker could not compare,
/// and says so. On another platform, a text whose shot gives its size but no
/// family, as Android does for a font the app loads and before Android 14,
/// has its family left uncompared, which the log says.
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
        let (size, weight, family) = (
            to.and_then(|t| t.size),
            to.and_then(|t| t.weight),
            to.and_then(|t| t.family.as_ref()),
        );
        if reads_fonts
            && b.kind == Role::Text
            && ((from.size.is_some() && size.is_none())
                || (from.weight.is_some() && weight.is_none())
                || (from.family.is_some() && family.is_none()))
        {
            warnings.push(Warning::FontUnavailable { entry: b.clone() });
        } else if from.family.is_some() && family.is_none() && size.is_some() {
            drawing::log::note(format_args!(
                "font family of “{}” not compared: the shot gives its size but no family",
                b.words
            ));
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
        if let (Some(from), Some(to)) = (&from.family, family)
            && !super::families::same_design(from, to)
        {
            warnings.push(Warning::FontFamily {
                entry: b.clone(),
                board: from.clone(),
                shot: to.clone(),
            });
        }
    }
    warnings
}

#[cfg(test)]
#[path = "geometry_tests.rs"]
mod tests;

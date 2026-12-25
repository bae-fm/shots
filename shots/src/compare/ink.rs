//! Ink: where a side's picture draws inside an area, which is where an element
//! draws whatever box the platform gives it.

use super::caret::carets;
use super::colour::{Contrast, Lab, Rgb, background_of, pixel, rgb_delta};
use super::cover;
use super::normalize::Entry;
use super::{DELTA_E_TOLERANCE, INK_TOLERANCE, Side};
use crate::shots::Picture;
use drawing::element_list::{Bounds, Element, Role};
use drawing::names::Platform;
use std::collections::HashMap;
use std::fmt;

/// A rectangle of a picture's pixels: right and bottom are past its last
/// pixel.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Rect {
    pub(super) left: i64,
    pub(super) top: i64,
    pub(super) right: i64,
    pub(super) bottom: i64,
}

/// The pixels of an area cut to the picture: that rectangle, and the shown
/// pixels in it as (x, y, colour), row by row.
struct ShownPixels {
    rect: Rect,
    pixels: Vec<(i64, i64, Rgb)>,
}

impl Rect {
    /// The pixels of <area>, in points, in <picture>, which is <scale> pixels
    /// to the point, cut to the picture.
    pub(super) fn of(picture: &Picture, scale: f64, area: Bounds) -> Self {
        Self::rounded(picture, scale, area, f64::round, f64::round)
    }

    /// The pixels of <area>, in points, in <picture>, which is <scale> pixels
    /// to the point, that the area covers any part of, cut to the picture.
    pub(super) fn covered_by(picture: &Picture, scale: f64, area: Bounds) -> Self {
        Self::rounded(picture, scale, area, f64::floor, f64::ceil)
    }

    /// The pixels of <area> in <picture>, cut to the picture, with the left
    /// and top edges rounded by <start> and the right and bottom edges by
    /// <end>.
    fn rounded(
        picture: &Picture,
        scale: f64,
        area: Bounds,
        start: fn(f64) -> f64,
        end: fn(f64) -> f64,
    ) -> Self {
        let at = |points: f64, round: fn(f64) -> f64, last: u32| {
            (round(points * scale) as i64).clamp(0, i64::from(last))
        };
        Self {
            left: at(area.x, start, picture.width),
            top: at(area.y, start, picture.height),
            right: at(area.x + area.width, end, picture.width),
            bottom: at(area.y + area.height, end, picture.height),
        }
    }

    /// The rectangle in points of a picture that is <scale> pixels to the
    /// point.
    pub(super) fn points(&self, scale: f64) -> Bounds {
        let at = |pixels: i64| pixels as f64 / scale;
        Bounds {
            x: at(self.left),
            y: at(self.top),
            width: at(self.width()),
            height: at(self.height()),
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.left >= self.right || self.top >= self.bottom
    }

    pub(super) fn width(&self) -> i64 {
        self.right - self.left
    }

    pub(super) fn height(&self) -> i64 {
        self.bottom - self.top
    }

    /// The part of this rectangle that lies in <other>.
    fn inside(&self, other: Self) -> Self {
        Self {
            left: self.left.max(other.left),
            top: self.top.max(other.top),
            right: self.right.min(other.right),
            bottom: self.bottom.min(other.bottom),
        }
    }

    pub(super) fn holds(&self, x: i64, y: i64) -> bool {
        (self.left..self.right).contains(&x) && (self.top..self.bottom).contains(&y)
    }

    /// <rect> grown to hold the pixel (<x>, <y>), or that pixel alone.
    pub(super) fn grown_to(rect: Option<Self>, x: i64, y: i64) -> Self {
        rect.map_or(
            Self {
                left: x,
                top: y,
                right: x + 1,
                bottom: y + 1,
            },
            |r| Self {
                left: r.left.min(x),
                top: r.top.min(y),
                right: r.right.max(x + 1),
                bottom: r.bottom.max(y + 1),
            },
        )
    }
}

/// Whether <element> is a progress indicator with no value, a spinner or a
/// bar that runs back and forth: a picture shows one moment of its
/// animation.
fn is_animated(element: &Element) -> bool {
    element.role == Role::Progress && element.value.as_deref().is_none_or(str::is_empty)
}

/// The areas of <side>, in its own frame, whose pixels say nothing of where
/// an element draws: those the other side does not draw ([`Side::unshot`]),
/// the boxes of the side's animated elements ([`is_animated`]) and its text
/// carets ([`carets`]), and the board's animated parts.
pub(crate) fn hidden<'a>(side: &'a Side<'a>) -> impl Iterator<Item = Bounds> + 'a {
    hidden_elements(side)
        .chain(side.slots.iter().copied())
        .chain(side.animated.iter().copied())
}

/// The areas the region grid omits by cell. The grid omits animated parts
/// inside a control by point, so it still compares the rest of the control.
pub(super) fn hidden_elements<'a>(side: &'a Side<'a>) -> impl Iterator<Item = Bounds> + 'a {
    side.unshot
        .iter()
        .copied()
        .chain(
            side.elements
                .iter()
                .filter(|e| is_animated(e))
                .map(|e| e.bounds),
        )
        .chain(carets(side))
}

/// Why the ink measure could not read an area of a picture.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) enum Unmeasured {
    /// The area covers no pixel of the picture: it lies outside the picture,
    /// or has no size.
    NoPixels,
    /// Every pixel of the ring around the area is hidden, so the measure has
    /// no background to read the area against.
    BackgroundHidden,
    /// Every pixel of the area is hidden.
    AreaHidden,
}

impl fmt::Display for Unmeasured {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NoPixels => "covers no pixel of the picture",
            Self::BackgroundHidden => "has every pixel around it hidden",
            Self::AreaHidden => "has every pixel hidden",
        })
    }
}

/// One side's picture, as the ink measure reads it.
pub(crate) struct Inked<'a> {
    pub(crate) side: &'a Side<'a>,
    /// The pixels the measure leaves out: each that a hidden area covers any
    /// part of, since its colour blends in what the area hides.
    hidden: Vec<Rect>,
}

/// Where ink takes its background samples.
#[derive(Clone, Copy)]
pub(super) enum Background<'a> {
    Ring,
    /// The column samples of a text or control label of <entry>, outside
    /// the text boxes that belong to other entries.
    TextColumns {
        entry: &'a Entry,
        platform: Platform,
    },
}

impl<'a> Background<'a> {
    /// The background for <entry>, an entry of the side that is measured.
    pub(super) fn for_role(entry: &'a Entry, platform: Platform) -> Self {
        if entry.kind == Role::Text {
            Self::TextColumns { entry, platform }
        } else {
            Self::Ring
        }
    }
}

/// The pictures of <first> and <second> as the ink measure reads them, each
/// with the areas that either side hides ([`hidden`]) left out: a hidden area
/// hides the same part of the drawing on both sides.
pub(crate) fn inked<'a>(first: &'a Side<'a>, second: &'a Side<'a>) -> (Inked<'a>, Inked<'a>) {
    let hidden: Vec<Bounds> = hidden(first).chain(hidden(second)).collect();
    (Inked::new(first, &hidden), Inked::new(second, &hidden))
}

impl<'a> Inked<'a> {
    /// <side>'s picture with the areas <hidden>, in its own frame, left out.
    fn new(side: &'a Side<'a>, hidden: &[Bounds]) -> Self {
        Self {
            side,
            hidden: Vec::new(),
        }
        .hiding(hidden.iter().copied())
    }

    /// This picture with the areas <also>, in its own frame, left out as
    /// well.
    pub(crate) fn hiding(&self, also: impl IntoIterator<Item = Bounds>) -> Inked<'a> {
        self.hiding_pixels(also.into_iter().map(|area| self.covered_by(area)))
    }

    /// This picture with the parts <also> of <area>, in its own frame, left out
    /// as well. A part's outermost pixels can lie past the area's edge, in the
    /// ring that gives the area's background ([`Inked::read`]), and those stay.
    pub(crate) fn hiding_inside(
        &self,
        area: Bounds,
        also: impl IntoIterator<Item = Bounds>,
    ) -> Inked<'a> {
        let area = Rect::of(self.side.picture, self.side.scale, area);
        self.hiding_pixels(
            also.into_iter()
                .map(|part| self.covered_by(part).inside(area)),
        )
    }

    /// The pixels of this picture that <area>, in its own frame, covers any
    /// part of.
    fn covered_by(&self, area: Bounds) -> Rect {
        Rect::covered_by(self.side.picture, self.side.scale, area)
    }

    /// This picture with the pixels <also> left out as well.
    fn hiding_pixels(&self, also: impl Iterator<Item = Rect>) -> Inked<'a> {
        let mut hidden = self.hidden.clone();
        hidden.extend(also.filter(|rect| !rect.is_empty()));
        Inked {
            side: self.side,
            hidden,
        }
    }

    /// This picture with the rim of each of <materials>, boxes the system
    /// fills with its material in its own frame, left out as well: the
    /// outermost pixels of a material blend in what lies past its edge, such
    /// as a glyph of the text a menu covers, which says nothing of where an
    /// element inside the material draws.
    pub(crate) fn hiding_rims(&self, materials: &[Bounds]) -> Inked<'a> {
        let mut hidden = self.hidden.clone();
        for material in materials {
            let rect = Rect::covered_by(self.side.picture, self.side.scale, *material);
            if rect.is_empty() {
                continue;
            }
            hidden.extend([
                Rect {
                    right: rect.left + 1,
                    ..rect
                },
                Rect {
                    left: rect.right - 1,
                    ..rect
                },
                Rect {
                    bottom: rect.top + 1,
                    ..rect
                },
                Rect {
                    top: rect.bottom - 1,
                    ..rect
                },
            ]);
        }
        Inked {
            side: self.side,
            hidden,
        }
    }

    /// Where the picture draws inside <area> ([`Ink`]), against the
    /// background around the area ([`Inked::read`]). None
    /// when no shown pixel of the area is far from the background: faint
    /// pixels alone, such as a second background that the area crosses, say
    /// nothing of where an element draws. An error when the measure cannot
    /// read the area.
    pub(super) fn ink(
        &self,
        area: Bounds,
        background: Background<'_>,
    ) -> Result<Option<Ink>, Unmeasured> {
        let (mut core, mut whole): (Option<Rect>, Option<Rect>) = (None, None);
        self.read(area, background, |x, y, _, contrast| {
            whole = Some(Rect::grown_to(whole, x, y));
            if contrast == Contrast::Far {
                core = Some(Rect::grown_to(core, x, y));
            }
        })?;
        let scale = self.side.scale;
        Ok(core.zip(whole).map(|(core, whole)| Ink {
            core: core.points(scale),
            whole: whole.points(scale),
        }))
    }

    /// The bounds of consecutive rows of text inside <area>, top to bottom.
    /// A glow can differ from the interpolated column background as much
    /// as a glyph does. At the ends of a row of ink, the colour also changes
    /// across the glyph edge, unless the visible picture ends there.
    pub(crate) fn lines(
        &self,
        area: Bounds,
        background: Background<'_>,
    ) -> Result<Vec<Bounds>, Unmeasured> {
        let mut ink = Vec::new();
        self.read(area, background, |x, y, colour, contrast| {
            if contrast == Contrast::Far {
                ink.push((x, y, colour));
            }
        })?;
        let mut lines: Vec<Rect> = Vec::new();
        for row in ink.chunk_by(|a, b| a.1 == b.1) {
            let y = row[0].1;
            let edge = |x, colour| {
                !self.is_shown(x, y)
                    || pixel(self.side.picture, x, y).is_none_or(|outside| {
                        colour != outside && rgb_delta(colour, outside) > DELTA_E_TOLERANCE
                    })
            };
            let left = row.iter().find(|&&(x, _, colour)| edge(x - 1, colour));
            let right = row.iter().rfind(|&&(x, _, colour)| edge(x + 1, colour));
            if let (Some(&(left, ..)), Some(&(right, ..))) = (left, right)
                && left <= right
            {
                for x in [left, right] {
                    match lines.last_mut() {
                        Some(line) if y <= line.bottom => *line = Rect::grown_to(Some(*line), x, y),
                        _ => lines.push(Rect::grown_to(None, x, y)),
                    }
                }
            }
        }
        let scale = self.side.scale;
        Ok(lines.iter().map(|line| line.points(scale)).collect())
    }

    /// The colours of the shown pixels of <area>, row by row
    /// ([`Inked::shown_pixels`]).
    pub(crate) fn shown(&self, area: Bounds) -> Result<Vec<Rgb>, Unmeasured> {
        let shown = self.shown_pixels(area)?;
        Ok(shown
            .pixels
            .into_iter()
            .map(|(_, _, colour)| colour)
            .collect())
    }

    /// Whether no hidden area holds the pixel at (`x`, `y`).
    fn is_shown(&self, x: i64, y: i64) -> bool {
        !self.hidden.iter().any(|h| h.holds(x, y))
    }

    /// The colour of a pixel the picture shows and the comparison reads.
    pub(super) fn shown_pixel(&self, x: i64, y: i64) -> Option<Rgb> {
        if self.is_shown(x, y) {
            pixel(self.side.picture, x, y)
        } else {
            None
        }
    }

    /// The pixels of <area> cut to the picture, as that rectangle, and each of
    /// them that no hidden area holds, row by row, with its colour ([`ShownPixels`]). An error
    /// when the area covers no pixel of the picture or hides every pixel.
    fn shown_pixels(&self, area: Bounds) -> Result<ShownPixels, Unmeasured> {
        let picture = self.side.picture;
        let rect = Rect::of(picture, self.side.scale, area);
        if rect.is_empty() {
            return Err(Unmeasured::NoPixels);
        }
        let pixels: Vec<(i64, i64, Rgb)> = (rect.top..rect.bottom)
            .flat_map(|y| (rect.left..rect.right).map(move |x| (x, y)))
            .filter(|(x, y)| self.is_shown(*x, *y))
            .map(|(x, y)| {
                let colour =
                    pixel(picture, x, y).expect("the area, cut to the picture, holds the pixel");
                (x, y, colour)
            })
            .collect();
        if pixels.is_empty() {
            return Err(Unmeasured::AreaHidden);
        }
        Ok(ShownPixels { rect, pixels })
    }

    /// The background colours at both ends of each column of text. The
    /// samples lie outside the boxes of other text that draws on the same
    /// surface. A rounded box of <entry> can extend onto a sample row.
    fn text_columns(
        &self,
        entry: &Entry,
        platform: Platform,
        rect: Rect,
        contrast: &mut impl FnMut(Rgb, Rgb) -> Contrast,
    ) -> Vec<Option<[Rgb; 2]>> {
        let picture = self.side.picture;
        if rect.top == 0 || rect.bottom == i64::from(picture.height) {
            return Vec::new();
        }
        let above = rect.top - 1;
        let below = rect.bottom;
        let list = self.side.elements;
        let scale = self.side.scale;
        let own = entry.elements(list);
        let dialog = cover::dialog_layer(list, entry.index).map(|i| {
            let order = cover::draw_order(platform, list, i);
            (order, Rect::of(picture, scale, list[i].bounds))
        });
        let text_boxes: Vec<_> = list
            .iter()
            .enumerate()
            .filter(|(index, element)| {
                !own.contains(index)
                    && element.role == Role::Text
                    && !element.bounds.is_empty()
                    && !(entry.kind.is_control() && cover::descends_from(list, *index, entry.index))
            })
            .map(|(i, element)| (i, Rect::covered_by(picture, scale, element.bounds)))
            .filter(|(_, text)| {
                text.left < rect.right
                    && text.right > rect.left
                    && text.top <= below
                    && text.bottom > above
            })
            .map(|(i, text)| {
                let cover = dialog
                    .filter(|(order, _)| cover::draw_order(platform, list, i) < *order)
                    .map(|(_, bounds)| bounds);
                (text, cover)
            })
            .collect();
        let sample = |x, y| {
            let glyph_box = text_boxes.iter().any(|&(text, cover)| {
                text.holds(x, y) && !cover.is_some_and(|bounds| bounds.holds(x, y))
            });
            (self.is_shown(x, y) && !glyph_box)
                .then(|| pixel(picture, x, y).expect("the picture contains the sample pixel"))
        };
        (rect.left..rect.right)
            .map(|x| {
                let (top, bottom) = (sample(x, above)?, sample(x, below)?);
                if contrast(top, bottom) != Contrast::Far {
                    return Some([top, bottom]);
                }
                // A border can lie on an outside row. When the inside row
                // matches the opposite sample, the change is at the edge,
                // not a gradient across the column.
                let mut matches = |inside: Option<Rgb>, opposite| {
                    inside.is_some_and(|colour| contrast(opposite, colour) == Contrast::Background)
                };
                let top_crosses = matches(sample(x, rect.top), bottom);
                let bottom_crosses = matches(sample(x, rect.bottom - 1), top);
                Some(match (top_crosses, bottom_crosses) {
                    (true, false) => [bottom; 2],
                    (false, true) => [top; 2],
                    _ => [top, bottom],
                })
            })
            .collect()
    }

    /// Whether an area extends outside the picture or crosses masked pixels.
    pub(super) fn cuts(&self, area: Bounds) -> bool {
        let rect = Rect::covered_by(self.side.picture, self.side.scale, area);
        rect.is_empty()
            || self.hidden.iter().any(|hidden| {
                rect.left < hidden.right
                    && rect.right > hidden.left
                    && rect.top < hidden.bottom
                    && rect.bottom > hidden.top
            })
            || area.x < 0.0
            || area.y < 0.0
            || (area.x + area.width) * self.side.scale > f64::from(self.side.picture.width)
            || (area.y + area.height) * self.side.scale > f64::from(self.side.picture.height)
    }

    /// Calls <visit> with each shown pixel of <area>, row by row, that differs
    /// from its background. Text interpolates between the samples of its
    /// column where available. Other pixels use the dominant colour in the
    /// ring around the area. At the picture's edge the ring runs along the
    /// area's own edge.
    fn read(
        &self,
        area: Bounds,
        background: Background<'_>,
        mut visit: impl FnMut(i64, i64, Rgb, Contrast),
    ) -> Result<(), Unmeasured> {
        let picture = self.side.picture;
        let ShownPixels { rect, pixels } = self.shown_pixels(area)?;
        let ring = Rect {
            left: (rect.left - 1).max(0),
            top: (rect.top - 1).max(0),
            right: (rect.right + 1).min(i64::from(picture.width)),
            bottom: (rect.bottom + 1).min(i64::from(picture.height)),
        };
        let mut counts: HashMap<Rgb, usize> = HashMap::new();
        let mut count = |x: i64, y: i64| {
            if self.is_shown(x, y)
                && let Some(colour) = pixel(picture, x, y)
            {
                *counts.entry(colour).or_default() += 1;
            }
        };
        for x in ring.left..ring.right {
            count(x, ring.top);
            count(x, ring.bottom - 1);
        }
        for y in ring.top + 1..ring.bottom - 1 {
            count(ring.left, y);
            count(ring.right - 1, y);
        }
        let (ring, centre) = background_of(&counts).ok_or(Unmeasured::BackgroundHidden)?;
        let mut labs = HashMap::from([(ring, centre)]);
        let mut judged = HashMap::new();
        let mut contrast = |background, colour| {
            if colour == background {
                Contrast::Background
            } else {
                *judged.entry((background, colour)).or_insert_with(|| {
                    let background = *labs
                        .entry(background)
                        .or_insert_with(|| Lab::of(background));
                    let colour = *labs.entry(colour).or_insert_with(|| Lab::of(colour));
                    Contrast::between(background, colour)
                })
            }
        };
        let columns = match background {
            Background::Ring => Vec::new(),
            Background::TextColumns { entry, platform } => {
                self.text_columns(entry, platform, rect, &mut contrast)
            }
        };
        let distance = rect.height() + 1;
        for (x, y, colour) in pixels {
            let local = match columns.get((x - rect.left) as usize).copied().flatten() {
                Some([top, bottom]) if top != bottom => {
                    let below_top = y - rect.top + 1;
                    std::array::from_fn(|channel| {
                        let weighted = i64::from(top[channel]) * (distance - below_top)
                            + i64::from(bottom[channel]) * below_top;
                        ((weighted + distance / 2) / distance) as u8
                    })
                }
                Some([top, _]) => top,
                None => ring,
            };
            let judged = contrast(local, colour);
            if judged != Contrast::Background {
                visit(x, y, colour, judged);
            }
        }
        Ok(())
    }
}

/// Where a side draws inside an area, in points of the side's frame, read
/// twice: two renderers draw the faint parts of one drawing, its fills,
/// shadings and hairlines, at contrasts on either side of any one threshold.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Ink {
    /// The bounds of the pixels far from the background ([`Contrast::Far`]).
    pub(crate) core: Bounds,
    /// The bounds of the pixels that differ from the background
    /// ([`Contrast::Faint`] and [`Contrast::Far`]), which hold the core.
    pub(crate) whole: Bounds,
}

/// The edges of one element's drawing on two sides, <first> and <second>, as
/// each side's bounds. Each edge is read the same way on both sides: at the
/// cores' edges, or, where those differ past the drawn-edge tolerance
/// ([`INK_TOLERANCE`]) and the wholes' edges lie within it, at the wholes'.
/// Where the edges so read still give the drawing two lengths on an axis
/// that differ past the tolerance, and the wholes give it one length within
/// it, both edges of the axis are read at the wholes: the drawing moved as a
/// whole. A fill or a rim that one side draws far from the background and the
/// other faint then moves no edge and resizes nothing.
pub(crate) fn edges(first: &Ink, second: &Ink) -> (Bounds, Bounds) {
    let axis = |start: fn(&Bounds) -> f64, length: fn(&Bounds) -> f64| {
        let end = |at: &Bounds| start(at) + length(at);
        let apart = |(one, other): (f64, f64)| (one - other).abs();
        let read = |edge: &dyn Fn(&Bounds) -> f64| {
            let cores = (edge(&first.core), edge(&second.core));
            let wholes = (edge(&first.whole), edge(&second.whole));
            if apart(cores) > INK_TOLERANCE && apart(wholes) <= INK_TOLERANCE {
                wholes
            } else {
                cores
            }
        };
        let (starts, ends) = (read(&start), read(&end));
        let lengths = (ends.0 - starts.0, ends.1 - starts.1);
        let whole_lengths = (length(&first.whole), length(&second.whole));
        let (starts, ends) =
            if apart(lengths) > INK_TOLERANCE && apart(whole_lengths) <= INK_TOLERANCE {
                (
                    (start(&first.whole), start(&second.whole)),
                    (end(&first.whole), end(&second.whole)),
                )
            } else {
                (starts, ends)
            };
        ((starts.0, ends.0 - starts.0), (starts.1, ends.1 - starts.1))
    };
    // Each axis gives the (start, length) of the first side, then the
    // second's.
    let across = axis(|at| at.x, |at| at.width);
    let down = axis(|at| at.y, |at| at.height);
    (
        Bounds::spanning(across.0, down.0),
        Bounds::spanning(across.1, down.1),
    )
}

#[cfg(test)]
#[path = "ink_tests.rs"]
pub(crate) mod tests;

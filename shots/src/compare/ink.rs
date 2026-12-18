//! Ink: where a side's picture draws inside an area, which is where an element
//! draws whatever box the platform gives it.

use super::Side;
use super::colour::{Rgb, background_of, is_foreground, pixel};
use crate::shots::{Bounds, Element, Picture, Role};
use std::collections::HashMap;
use std::fmt;

/// A rectangle of a picture's pixels: right and bottom are past its last
/// pixel.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Rect {
    left: i64,
    top: i64,
    right: i64,
    bottom: i64,
}

impl Rect {
    /// The pixels of <area>, in points, in <picture>, which is <scale> pixels
    /// to the point, cut to the picture.
    fn of(picture: &Picture, scale: f64, area: Bounds) -> Self {
        let at =
            |points: f64, last: u32| ((points * scale).round() as i64).clamp(0, i64::from(last));
        Self {
            left: at(area.x, picture.width),
            top: at(area.y, picture.height),
            right: at(area.x + area.width, picture.width),
            bottom: at(area.y + area.height, picture.height),
        }
    }

    fn is_empty(&self) -> bool {
        self.left >= self.right || self.top >= self.bottom
    }

    fn holds(&self, x: i64, y: i64) -> bool {
        (self.left..self.right).contains(&x) && (self.top..self.bottom).contains(&y)
    }

    fn meets(&self, other: &Self) -> bool {
        self.left < other.right
            && other.left < self.right
            && self.top < other.bottom
            && other.top < self.bottom
    }
}

/// Whether <element> is a progress indicator with no value, a spinner or a
/// bar that runs back and forth: a picture shows one moment of its
/// animation.
fn is_animated(element: &Element) -> bool {
    element.role == Role::Progress && element.value.as_deref().is_none_or(str::is_empty)
}

/// The areas of <side>, in its own frame, whose pixels say nothing of where
/// an element draws: those the other side does not draw ([`Side::unshot`])
/// and the boxes of the side's animated elements ([`is_animated`]).
pub(crate) fn hidden<'a>(side: &'a Side<'a>) -> impl Iterator<Item = Bounds> + 'a {
    side.unshot.iter().copied().chain(
        side.elements
            .iter()
            .filter(|e| is_animated(e))
            .map(|e| e.bounds),
    )
}

/// Why the ink measure could not read an area of a picture.
#[derive(Debug, Clone, Copy, PartialEq)]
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
    /// The pixels the measure leaves out.
    hidden: Vec<Rect>,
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
        let hidden = hidden
            .iter()
            .map(|area| Rect::of(side.picture, side.scale, *area))
            .filter(|rect| !rect.is_empty())
            .collect();
        Self { side, hidden }
    }

    /// Where the picture draws inside <area>, in points of the side's frame:
    /// the bounds of the pixels whose colour is foreground ([`is_foreground`])
    /// on the background around the area, the colour of most of the ring of
    /// pixels just outside it ([`background_of`]); where the area
    /// meets the picture's edge, the ring runs along the area's own edge
    /// there. None when no shown pixel of the area differs from the
    /// background, and an error when the measure cannot read the area.
    pub(crate) fn ink(&self, area: Bounds) -> Result<Option<Bounds>, Unmeasured> {
        let picture = self.side.picture;
        let rect = Rect::of(picture, self.side.scale, area);
        if rect.is_empty() {
            return Err(Unmeasured::NoPixels);
        }
        let ring = Rect {
            left: (rect.left - 1).max(0),
            top: (rect.top - 1).max(0),
            right: (rect.right + 1).min(i64::from(picture.width)),
            bottom: (rect.bottom + 1).min(i64::from(picture.height)),
        };
        let hidden: Vec<&Rect> = self.hidden.iter().filter(|h| h.meets(&ring)).collect();
        let shown = |x: i64, y: i64| !hidden.iter().any(|h| h.holds(x, y));
        let mut counts: HashMap<Rgb, usize> = HashMap::new();
        let mut count = |x: i64, y: i64| {
            if shown(x, y)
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
        let (background, centre) = background_of(&counts).ok_or(Unmeasured::BackgroundHidden)?;
        // Most of an area is its background, and a drawing has few colours,
        // so each colour is judged once.
        let mut judged: HashMap<Rgb, bool> = HashMap::new();
        let mut drawn_in = |colour: Rgb| {
            colour != background
                && *judged
                    .entry(colour)
                    .or_insert_with(|| is_foreground(centre, colour))
        };
        let mut drawn: Option<Rect> = None;
        let mut any_shown = false;
        for y in rect.top..rect.bottom {
            for x in rect.left..rect.right {
                if !shown(x, y) {
                    continue;
                }
                any_shown = true;
                if !pixel(picture, x, y).is_some_and(&mut drawn_in) {
                    continue;
                }
                drawn = Some(drawn.map_or(
                    Rect {
                        left: x,
                        top: y,
                        right: x + 1,
                        bottom: y + 1,
                    },
                    |d| Rect {
                        left: d.left.min(x),
                        top: d.top.min(y),
                        right: d.right.max(x + 1),
                        bottom: d.bottom.max(y + 1),
                    },
                ));
            }
        }
        if !any_shown {
            return Err(Unmeasured::AreaHidden);
        }
        let points = |pixels: i64| pixels as f64 / self.side.scale;
        Ok(drawn.map(|drawn| Bounds {
            x: points(drawn.left),
            y: points(drawn.top),
            width: points(drawn.right - drawn.left),
            height: points(drawn.bottom - drawn.top),
        }))
    }
}

#[cfg(test)]
#[path = "ink_tests.rs"]
pub(crate) mod tests;

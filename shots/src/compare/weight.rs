//! Weight from ink: a text's weight measured from its glyphs, where the shot
//! gives no weight (an iPhone shot gives no font for any text). Within a
//! text's box, the board's glyphs carry 1.13 to 1.27 times the ink of the
//! shot's at the same weight (the browser's font against the platform's), and
//! about 1.62 times when the board sets semibold and the shot regular; the
//! check warns when the ratio leaves the band of one weight.

use super::Warning;
use super::colour::{Rgb, pixel};
use super::ink::Rect;
use super::normalize::Entry;
use super::{EDGE_TOLERANCE, Side};
use crate::shots::{Bounds, Role};
use std::collections::HashMap;

/// The ratio of the board's ink to the shot's above which the shot draws the
/// text lighter than the board's weight: above the 1.27 of the same weight,
/// below the 1.62 of semibold against regular.
pub(crate) const LIGHTER: f64 = 1.45;
/// The ratio below which the shot draws the text heavier: below the 1.13 of
/// the same weight, above the 0.84 that regular against semibold gives.
pub(crate) const HEAVIER: f64 = 1.0;

/// The share of an area's pixels that its most common colour must fill for
/// the area to have one background: a text's glyphs and their antialiased
/// edges fill well under half of its box, and a gradient or a picture behind
/// it fills far more with colours other than its most common one.
const FLAT_BACKGROUND: f64 = 0.5;

/// The ink of <area> of <side>'s picture, in square points: each pixel counts
/// as far as it is from the area's most common colour, against the farthest
/// pixel, so a glyph's antialiased edge counts as part of a pixel. None for
/// an area with no ink, one that the picture's edge cuts, and one with no
/// one background ([`FLAT_BACKGROUND`]): a gradient or a picture behind a
/// text counts as ink.
pub(crate) fn ink(side: &Side, area: Bounds) -> Option<f64> {
    let (width, height) = (
        f64::from(side.picture.width) / side.scale,
        f64::from(side.picture.height) / side.scale,
    );
    if area.x < 0.0 || area.y < 0.0 || area.x + area.width > width || area.y + area.height > height
    {
        return None;
    }
    let rect = Rect::of(side.picture, side.scale, area);
    if rect.is_empty() {
        return None;
    }
    let colours: Vec<Rgb> = (rect.top..rect.bottom)
        .flat_map(|y| (rect.left..rect.right).map(move |x| (x, y)))
        .filter_map(|(x, y)| pixel(side.picture, x, y))
        .collect();
    let mut counts: HashMap<Rgb, usize> = HashMap::new();
    for colour in &colours {
        *counts.entry(*colour).or_default() += 1;
    }
    let (background, filled) = counts
        .iter()
        .max_by_key(|(colour, count)| (**count, **colour))?;
    if (*filled as f64) < FLAT_BACKGROUND * colours.len() as f64 {
        return None;
    }
    let distance = |colour: &Rgb| -> u32 {
        (0..3)
            .map(|channel| u32::from(colour[channel].abs_diff(background[channel])))
            .sum()
    };
    let farthest = colours.iter().map(distance).max()?;
    if farthest == 0 {
        return None;
    }
    let total: u32 = colours.iter().map(distance).sum();
    Some(f64::from(total) / f64::from(farthest) / side.scale / side.scale)
}

/// A warning for each matched text whose board gives a weight and whose shot
/// gives none, where the ratio of the board's ink to the shot's in the text's
/// box lies outside [`HEAVIER`] to [`LIGHTER`]. A text whose two boxes differ
/// in size by more than the edge tolerance holds other drawings on one side,
/// or other words, and is not compared.
pub(crate) fn warnings(board: &Side, shot: &Side, pairs: &[(Entry, Entry)]) -> Vec<Warning> {
    pairs
        .iter()
        .filter(|(b, _)| b.kind == Role::Text)
        .filter_map(|(b, s)| {
            let weight = board.elements[b.index].text.as_ref()?.weight?;
            if shot.elements[s.index]
                .text
                .as_ref()
                .is_some_and(|style| style.weight.is_some())
            {
                return None;
            }
            let (board_box, shot_box) = (b.bounds(board.elements), s.bounds(shot.elements));
            if (board_box.width - shot_box.width).abs() > EDGE_TOLERANCE
                || (board_box.height - shot_box.height).abs() > EDGE_TOLERANCE
            {
                return None;
            }
            let ratio = ink(board, board_box)? / ink(shot, shot_box)?;
            (!(HEAVIER..=LIGHTER).contains(&ratio)).then(|| Warning::InkWeight {
                entry: b.clone(),
                board: weight,
                ratio,
            })
        })
        .collect()
}

#[cfg(test)]
#[path = "weight_tests.rs"]
mod tests;

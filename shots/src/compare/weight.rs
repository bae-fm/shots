//! Weight from ink: a text's weight measured from its glyphs, where the shot
//! gives no weight (an iPhone shot gives no font for any text). Within a
//! text's box, the board's glyphs carry 1.13 to 1.27 times the ink of the
//! shot's at the same weight (the browser's font against the platform's), and
//! about 1.62 times when the board sets semibold and the shot regular; the
//! check warns when the ratio leaves the band of one weight.

use super::Warning;
use super::colour::Rgb;
use super::cover;
use super::ink::{Inked, Unmeasured, inked};
use super::normalize::Entry;
use super::{EDGE_TOLERANCE, Side};
use crate::names::Platform;
use crate::shots::{Bounds, Role};
use std::collections::HashMap;
use std::fmt;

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

/// Why the ink of a text's box gives no weight.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Unweighed {
    /// The ink measure could not read the area.
    Unmeasured(Unmeasured),
    /// The picture's edge cuts the area.
    Cut,
    /// No colour fills [`FLAT_BACKGROUND`] of the area: a gradient or a
    /// picture behind a text would count as ink.
    NoFlatBackground,
    /// Every shown pixel of the area is its background's colour.
    NoInk,
}

impl fmt::Display for Unweighed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unmeasured(why) => write!(f, "its box {why}"),
            Self::Cut => f.write_str("the picture's edge cuts its box"),
            Self::NoFlatBackground => f.write_str("its box has no one background colour"),
            Self::NoInk => f.write_str("its box draws nothing"),
        }
    }
}

/// The ink of <area> of <side>'s picture, in square points: each shown pixel
/// counts as far as it is from the area's most common colour, against the
/// farthest pixel, so a glyph's antialiased edge counts as part of a pixel.
pub(crate) fn ink(side: &Inked, area: Bounds) -> Result<f64, Unweighed> {
    let (picture, scale) = (side.side.picture, side.side.scale);
    let (width, height) = (
        f64::from(picture.width) / scale,
        f64::from(picture.height) / scale,
    );
    if area.x < 0.0 || area.y < 0.0 || area.x + area.width > width || area.y + area.height > height
    {
        return Err(Unweighed::Cut);
    }
    let colours = side.shown(area).map_err(Unweighed::Unmeasured)?;
    let mut counts: HashMap<Rgb, usize> = HashMap::new();
    for colour in &colours {
        *counts.entry(*colour).or_default() += 1;
    }
    let (background, filled) = counts
        .iter()
        .max_by_key(|(colour, count)| (**count, **colour))
        .expect("an area of shown pixels has a colour");
    if (*filled as f64) < FLAT_BACKGROUND * colours.len() as f64 {
        return Err(Unweighed::NoFlatBackground);
    }
    let distance = |colour: &Rgb| -> u32 {
        (0..3)
            .map(|channel| u32::from(colour[channel].abs_diff(background[channel])))
            .sum()
    };
    let farthest = colours
        .iter()
        .map(distance)
        .max()
        .expect("an area of shown pixels has a colour");
    if farthest == 0 {
        return Err(Unweighed::NoInk);
    }
    let total: u32 = colours.iter().map(distance).sum();
    Ok(f64::from(total) / f64::from(farthest) / scale / scale)
}

/// A warning for each matched text whose board gives a weight and whose shot
/// gives none, where the ratio of the board's ink to the shot's in the text's
/// box lies outside [`HEAVIER`] to [`LIGHTER`]. The ink measure leaves out the
/// areas that either side hides ([`inked`]). A text whose two boxes differ in
/// size by more than the edge tolerance holds other drawings on one side, or
/// other words, and a text that something covers or cuts ([`cover::over`])
/// holds pixels that are not its glyphs: neither is compared, and a note
/// names each text not compared and why. <pairs> lie outside the shot's
/// materials, whose colours come from what is behind them.
pub(crate) fn warnings(
    platform: Platform,
    board: &Side,
    shot: &Side,
    pairs: &[(Entry, Entry)],
) -> Vec<Warning> {
    let (board_ink, shot_ink) = inked(board, shot);
    let mut found = Vec::new();
    for (b, s) in pairs.iter().filter(|(b, _)| b.kind == Role::Text) {
        let Some(weight) = board.elements[b.index]
            .text
            .as_ref()
            .and_then(|style| style.weight)
        else {
            continue;
        };
        if shot.elements[s.index]
            .text
            .as_ref()
            .is_some_and(|style| style.weight.is_some())
        {
            continue;
        }
        let skip = |why: &dyn fmt::Display| {
            crate::log::note(format_args!(
                "weight of “{}” not compared from ink: {why}",
                b.words
            ));
        };
        if let Some(over) = cover::over(platform, board, shot, b, s) {
            skip(&over);
            continue;
        }
        let (board_box, shot_box) = (b.bounds(board.elements), s.bounds(shot.elements));
        if (board_box.width - shot_box.width).abs() > EDGE_TOLERANCE
            || (board_box.height - shot_box.height).abs() > EDGE_TOLERANCE
        {
            skip(&"its boxes differ in size");
            continue;
        }
        let ratio = match (ink(&board_ink, board_box), ink(&shot_ink, shot_box)) {
            (Ok(on_board), Ok(in_shot)) => on_board / in_shot,
            (Err(why), _) => {
                skip(&format_args!("on the board, {why}"));
                continue;
            }
            (_, Err(why)) => {
                skip(&format_args!("in the shot, {why}"));
                continue;
            }
        };
        if !(HEAVIER..=LIGHTER).contains(&ratio) {
            found.push(Warning::InkWeight {
                entry: b.clone(),
                board: weight,
                ratio,
            });
        }
    }
    found
}

#[cfg(test)]
#[path = "weight_tests.rs"]
mod tests;

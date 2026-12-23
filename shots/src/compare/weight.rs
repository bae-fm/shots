//! Weight from ink: a text's weight measured from its glyphs, where the shot
//! gives no weight (an iPhone shot gives no font for any text, and an Android
//! shot no weight for a native view's text). The check warns when the ratio
//! of the board's ink to the shot's, within a text's box, leaves the
//! platform's band of one weight (`Allowances::one_weight_ink`).

use super::Warning;
use super::colour::Rgb;
use super::cover;
use super::ink::{Inked, Unmeasured, inked};
use super::normalize::Entry;
use super::{EDGE_TOLERANCE, Side};
use crate::backend;
use drawing::element_list::{Bounds, Role};
use drawing::names::Platform;
use std::collections::HashMap;
use std::fmt;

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
/// box lies outside the platform's band (`Allowances::one_weight_ink`). The ink
/// measure leaves out the areas that either side hides ([`inked`]). Three kinds
/// of text are not compared, and a note names each one and why: a text of a
/// platform with no band; a text whose two boxes differ in size by more than
/// the edge tolerance, which holds other drawings on one side, or other words;
/// and a text that something covers or cuts ([`cover::over`]), whose box holds
/// pixels that are not its glyphs. <pairs> lie outside the shot's materials,
/// whose colours come from what is behind them.
pub(crate) fn warnings(
    platform: Platform,
    board: &Side,
    shot: &Side,
    pairs: &[(Entry, Entry)],
) -> Vec<Warning> {
    let one_weight = backend::of(platform).allowances().one_weight_ink;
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
            drawing::log::note(format_args!(
                "weight of “{}” not compared from ink: {why}",
                b.words
            ));
        };
        let Some(band) = one_weight else {
            skip(&"the shot gives no weight, and its platform has no band of one weight's ink");
            continue;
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
        if !(band.least..=band.most).contains(&ratio) {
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

//! Colour: a picture's colours in an element's box, and CIEDE2000 between
//! them.

use super::cover;
use super::geometry::Move;
use super::glass::{Face, Menu};
use super::ink::{Inked, inked};
use super::normalize::Entry;
use super::{DELTA_E_TOLERANCE, Part, PictureSide, Side, Warning, rgba};
use crate::shots::Picture;
use drawing::element_list::{Bounds, Element, Role};
use drawing::names::Platform;
use std::collections::HashMap;

pub(crate) type Rgb = [u8; 3];

/// CIE L*a*b* under D65.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Lab {
    pub(crate) l: f64,
    pub(crate) a: f64,
    pub(crate) b: f64,
}

fn linear(channel: u8) -> f64 {
    let c = f64::from(channel) / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

impl Lab {
    pub(crate) fn of(rgb: Rgb) -> Self {
        let (r, g, b) = (linear(rgb[0]), linear(rgb[1]), linear(rgb[2]));
        let x = (0.4124564 * r + 0.3575761 * g + 0.1804375 * b) / 0.95047;
        let y = 0.2126729 * r + 0.7151522 * g + 0.0721750 * b;
        let z = (0.0193339 * r + 0.1191920 * g + 0.9503041 * b) / 1.08883;
        let f = |t: f64| {
            if t > 216.0 / 24389.0 {
                t.cbrt()
            } else {
                (24389.0 / 27.0 * t + 16.0) / 116.0
            }
        };
        let (fx, fy, fz) = (f(x), f(y), f(z));
        Self {
            l: 116.0 * fy - 16.0,
            a: 500.0 * (fx - fy),
            b: 200.0 * (fy - fz),
        }
    }
}

/// The CIEDE2000 difference between two colours.
pub(crate) fn delta_e(first: Lab, second: Lab) -> f64 {
    let rad = f64::to_radians;
    let hue = |b: f64, a: f64| {
        if a == 0.0 && b == 0.0 {
            0.0
        } else {
            b.atan2(a).to_degrees().rem_euclid(360.0)
        }
    };
    let c1 = first.a.hypot(first.b);
    let c2 = second.a.hypot(second.b);
    let mean_c = (c1 + c2) / 2.0;
    let g = 0.5 * (1.0 - (mean_c.powi(7) / (mean_c.powi(7) + 25f64.powi(7))).sqrt());
    let (a1, a2) = ((1.0 + g) * first.a, (1.0 + g) * second.a);
    let (c1, c2) = (a1.hypot(first.b), a2.hypot(second.b));
    let (h1, h2) = (hue(first.b, a1), hue(second.b, a2));
    let dl = second.l - first.l;
    let dc = c2 - c1;
    let dh_angle = if c1 * c2 == 0.0 {
        0.0
    } else if (h2 - h1).abs() <= 180.0 {
        h2 - h1
    } else if h2 - h1 > 180.0 {
        h2 - h1 - 360.0
    } else {
        h2 - h1 + 360.0
    };
    let dh = 2.0 * (c1 * c2).sqrt() * rad(dh_angle / 2.0).sin();
    let mean_l = (first.l + second.l) / 2.0;
    let mean_c = (c1 + c2) / 2.0;
    let mean_h = if c1 * c2 == 0.0 {
        h1 + h2
    } else if (h1 - h2).abs() <= 180.0 {
        (h1 + h2) / 2.0
    } else if h1 + h2 < 360.0 {
        (h1 + h2 + 360.0) / 2.0
    } else {
        (h1 + h2 - 360.0) / 2.0
    };
    let t = 1.0 - 0.17 * rad(mean_h - 30.0).cos()
        + 0.24 * rad(2.0 * mean_h).cos()
        + 0.32 * rad(3.0 * mean_h + 6.0).cos()
        - 0.20 * rad(4.0 * mean_h - 63.0).cos();
    let shift = 30.0 * (-((mean_h - 275.0) / 25.0).powi(2)).exp();
    let rc = 2.0 * (mean_c.powi(7) / (mean_c.powi(7) + 25f64.powi(7))).sqrt();
    let sl = 1.0 + 0.015 * (mean_l - 50.0).powi(2) / (20.0 + (mean_l - 50.0).powi(2)).sqrt();
    let sc = 1.0 + 0.045 * mean_c;
    let sh = 1.0 + 0.015 * mean_c * t;
    let rt = -rad(2.0 * shift).sin() * rc;
    ((dl / sl).powi(2) + (dc / sc).powi(2) + (dh / sh).powi(2) + rt * (dc / sc) * (dh / sh)).sqrt()
}

/// The difference between two sRGB colours.
pub(crate) fn rgb_delta(first: Rgb, second: Rgb) -> f64 {
    delta_e(Lab::of(first), Lab::of(second))
}

/// How far from the background a colour must be to count as foreground.
pub(crate) const FAR_FROM_BACKGROUND: f64 = 10.0;

/// How far a colour lies from the background around it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Contrast {
    /// Within [`DELTA_E_TOLERANCE`]: the checker reads the two colours as one.
    Background,
    /// Past [`DELTA_E_TOLERANCE`] and within [`FAR_FROM_BACKGROUND`]: a fill,
    /// a shading, a shadow or an edge's faint pixels.
    Faint,
    /// Past [`FAR_FROM_BACKGROUND`]: foreground, such as a text, a stroke or
    /// a solid shape.
    Far,
}

impl Contrast {
    /// How far <colour> lies from the background <background>.
    pub(crate) fn of(background: Lab, colour: Rgb) -> Self {
        Self::between(background, Lab::of(colour))
    }

    pub(super) fn between(background: Lab, colour: Lab) -> Self {
        let delta = delta_e(background, colour);
        if delta > FAR_FROM_BACKGROUND {
            Self::Far
        } else if delta > DELTA_E_TOLERANCE {
            Self::Faint
        } else {
            Self::Background
        }
    }
}

/// Whether <colour> is foreground on the background <background>: farther
/// from it than [`FAR_FROM_BACKGROUND`] ([`Contrast::Far`]).
pub(crate) fn is_foreground(background: Lab, colour: Rgb) -> bool {
    Contrast::of(background, colour) == Contrast::Far
}

/// The pixel at (`x`, `y`), when the picture has it.
pub(crate) fn pixel(picture: &Picture, x: i64, y: i64) -> Option<Rgb> {
    rgba(picture, x, y).map(|[r, g, b, _]| [r, g, b])
}

/// The colour that fills most of a box, counting
/// colours within [`DELTA_E_TOLERANCE`] of each other as one: a background
/// drawn as a glow of many near shades counts as a whole, and a text's one
/// fill never wins over it for being the most frequent single shade. Returns
/// the most frequent colour of the biggest group, and that group's centre.
pub(super) fn background_of(counts: &HashMap<Rgb, usize>) -> Option<(Rgb, Lab)> {
    groups_of(counts.iter().map(|(colour, count)| (*colour, *count)))
        .into_iter()
        .max_by_key(|group| (group.total, group.colour))
        .map(|group| (group.colour, group.centre))
}

/// Colours within [`DELTA_E_TOLERANCE`] of each other, counted as one.
struct Group {
    /// The most frequent colour of the group, which is its centre.
    colour: Rgb,
    centre: Lab,
    /// The pixels of every colour in the group.
    total: usize,
}

/// The groups of <counts>, the one of the most frequent colour first.
fn groups_of(counts: impl Iterator<Item = (Rgb, usize)>) -> Vec<Group> {
    let mut by_count: Vec<(Rgb, usize)> = counts.collect();
    // The most frequent colour first, ties by colour, so a group's centre is
    // always its most frequent colour and the result never depends on the
    // hash map's order.
    by_count.sort_by_key(|(colour, count)| (std::cmp::Reverse(*count), std::cmp::Reverse(*colour)));
    let mut groups: Vec<Group> = Vec::new();
    for (colour, count) in by_count {
        let lab = Lab::of(colour);
        match groups
            .iter_mut()
            .find(|group| delta_e(group.centre, lab) <= DELTA_E_TOLERANCE)
        {
            Some(group) => group.total += count,
            None => groups.push(Group {
                colour,
                centre: lab,
                total: count,
            }),
        }
    }
    groups.sort_by_key(|group| {
        (
            std::cmp::Reverse(group.total),
            std::cmp::Reverse(group.colour),
        )
    });
    groups
}

fn dot(first: [i32; 3], second: [i32; 3]) -> i32 {
    first.into_iter().zip(second).map(|(a, b)| a * b).sum()
}

/// The share of an element's box that a foreground colour covers to count as
/// a drawn part (a label, an edge, a switch) and not as antialiasing.
const DRAWN_PART_SHARE: f64 = 0.1;

/// The share of an element's foreground pixels that a glyph colour fills for
/// the glyphs to reach their full coverage: a thin glyph's strokes are less
/// than a pixel wide, so no pixel shows the colour in full, and the pixels
/// nearest it are a few of the many partial coverages.
const FULL_COVERAGE_SHARE: f64 = 0.25;

/// The least share of a drawn colour that a thin glyph's brightest pixel
/// shows. Thin glyphs measured at 0.78 to 0.92; a peak below this is another
/// colour.
const THIN_GLYPH_PEAK: f64 = 0.7;

/// The least share of the pixels on a box's border that lie within
/// [`DELTA_E_TOLERANCE`] of its background for the background to be flat.
/// A text on a material's blur or a gradient has no one colour around it.
const FLAT_BORDER_SHARE: f64 = 0.5;

/// The least share of a box's border that a group of colours within
/// [`DELTA_E_TOLERANCE`] of each other covers to be part of a varied
/// backdrop, and not the few pixels of a glyph that touches the border.
const BACKDROP_SHARE: f64 = 0.05;

/// What a box's glyphs are drawn over.
enum Backdrop {
    /// One colour, the palette's background, fills the box's border.
    Flat,
    /// The centres of the groups of colours that fill the box's border, which
    /// vary past [`DELTA_E_TOLERANCE`] from the background.
    Varied(Vec<Lab>),
}

struct Palette {
    background: Rgb,
    backdrop: Backdrop,
    foreground: Vec<(Rgb, usize)>,
    /// Every colour of the box, background included, with its pixels.
    colours: Vec<(Rgb, usize)>,
    /// The pixels of the box.
    pixels: usize,
}

impl Palette {
    fn mode(&self) -> Option<(Rgb, usize)> {
        self.foreground
            .iter()
            .copied()
            .max_by_key(|(colour, count)| (*count, *colour))
    }

    /// The foreground colours the element draws as parts, the one with the
    /// most pixels first: each group of colours within [`DELTA_E_TOLERANCE`]
    /// of each other that covers at least [`DRAWN_PART_SHARE`] of the box.
    fn parts(&self) -> Vec<Group> {
        let least = (self.pixels as f64 * DRAWN_PART_SHARE).ceil() as usize;
        let mut groups = groups_of(self.foreground.iter().copied());
        groups.retain(|group| group.total >= least);
        groups
    }

    /// Whether the box draws <colour>, or one within [`DELTA_E_TOLERANCE`] of
    /// it, at any share.
    fn draws(&self, colour: Rgb) -> bool {
        let lab = Lab::of(colour);
        self.colours
            .iter()
            .any(|(drawn, _)| delta_e(Lab::of(*drawn), lab) <= DELTA_E_TOLERANCE)
    }

    /// Whether the glyphs reach their full coverage in `glyph`: the pixels
    /// within one step of it in every channel are at least
    /// [`FULL_COVERAGE_SHARE`] of the foreground.
    fn reaches_full_coverage(&self, glyph: Rgb) -> bool {
        let foreground: usize = self.foreground.iter().map(|(_, count)| count).sum();
        let near: usize = self
            .foreground
            .iter()
            .filter(|(colour, _)| colour.iter().zip(glyph).all(|(a, b)| a.abs_diff(b) <= 1))
            .map(|(_, count)| count)
            .sum();
        near as f64 >= foreground as f64 * FULL_COVERAGE_SHARE
    }

    /// Whether <seen> lies on the line from the background to the colour that
    /// is <drawn> from it, [`THIN_GLYPH_PEAK`] of the way or more, within
    /// [`DELTA_E_TOLERANCE`].
    fn is_on_blend(&self, seen: Rgb, drawn: [i32; 3]) -> bool {
        let length = dot(drawn, drawn);
        if length == 0 {
            return false;
        }
        let peak = f64::from(dot(self.offset(seen), drawn)) / f64::from(length);
        if !(THIN_GLYPH_PEAK..=1.0).contains(&peak) {
            return false;
        }
        let expected: Rgb = std::array::from_fn(|channel| {
            (f64::from(self.background[channel]) + peak * f64::from(drawn[channel]))
                .round()
                .clamp(0.0, 255.0) as u8
        });
        rgb_delta(seen, expected) <= DELTA_E_TOLERANCE
    }

    /// How far each channel of `colour` is from the background.
    fn offset(&self, colour: Rgb) -> [i32; 3] {
        std::array::from_fn(|channel| {
            i32::from(colour[channel]) - i32::from(self.background[channel])
        })
    }

    /// The colour of the glyph pixels with the highest coverage.
    fn glyph_colour(&self) -> Option<Rgb> {
        match &self.backdrop {
            Backdrop::Flat => self.glyph_on_flat(),
            Backdrop::Varied(border) => self.glyph_on_varied(border),
        }
    }

    /// On a varied backdrop the most frequent colour of the box can be the
    /// glyphs' or a shade of the backdrop. The glyphs draw what the backdrop
    /// lacks: of the box's colours farther than [`FAR_FROM_BACKGROUND`] from
    /// each of the backdrop's colours, the most frequent group's colour.
    fn glyph_on_varied(&self, backdrop: &[Lab]) -> Option<Rgb> {
        let far = self.colours.iter().copied().filter(|(colour, _)| {
            let lab = Lab::of(*colour);
            backdrop
                .iter()
                .all(|shade| delta_e(*shade, lab) > FAR_FROM_BACKGROUND)
        });
        groups_of(far).first().map(|group| group.colour)
    }

    /// Follow the dominant foreground colour away from the background to find
    /// the glyph pixels with the highest coverage. Another colour inside the
    /// text box can have more contrast without lying on that blend line.
    fn glyph_on_flat(&self) -> Option<Rgb> {
        let (mode, count) = self.mode()?;
        let offset = |colour: Rgb| self.offset(colour);
        let dominant = offset(mode);
        let mut strongest = (dot(dominant, dominant), count, mode);
        for &(colour, count) in &self.foreground {
            let candidate = offset(colour);
            let distance = dot(candidate, candidate);
            let key = (distance, count, colour);
            if key <= strongest {
                continue;
            }
            let coverage = f64::from(dot(dominant, candidate)) / f64::from(distance);
            // The dominant colour can be a partial blend of this candidate
            // with the background. Allow one RGB step for 8-bit rounding.
            if coverage >= 0.0
                && dominant.into_iter().zip(candidate).all(|(sample, full)| {
                    (f64::from(sample) - coverage * f64::from(full)).abs() <= 1.0
                })
            {
                strongest = key;
            }
        }
        Some(strongest.2)
    }
}

/// The centres of the second surfaces that the box from (`left`, `top`) to
/// before (`right`, `bottom`), in pixels, crosses besides its <background>:
/// each group of colours within [`DELTA_E_TOLERANCE`] of each other that
/// fills the whole of the box's left or right edge column, such as the
/// unfilled part of a progress chip that a label spans. A glyph fills no
/// whole column of a text's box, whose line leaves rows above and below it,
/// even where the box ends on one of its stems.
fn surfaces(
    sample: &impl Fn(i64, i64) -> Option<Rgb>,
    (left, top, right, bottom): (i64, i64, i64, i64),
    background: Lab,
) -> Vec<Lab> {
    [left, right - 1]
        .into_iter()
        .flat_map(|x| {
            let mut column: HashMap<Rgb, usize> = HashMap::new();
            for y in top..bottom {
                if let Some(colour) = sample(x, y) {
                    *column.entry(colour).or_default() += 1;
                }
            }
            let height: usize = column.values().sum();
            groups_of(column.into_iter())
                .into_iter()
                .filter(move |group| group.total == height)
                .map(|group| group.centre)
        })
        .filter(|centre| delta_e(*centre, background) > DELTA_E_TOLERANCE)
        .collect()
}

/// The dominant background and the foreground colours in `bounds`, in points
/// from the picture's top-left. With `ink`, the foreground leaves out each
/// row at the top or bottom edge of the box in which one colour far from the
/// background fills more than half of the row, and the rows inside it of the
/// same kind: a border of a neighbouring control, which a corner or a
/// neighbour's edge can leave short of the box's whole width. It also leaves
/// out the colours of each second surface the box crosses ([`surfaces`]),
/// which a text's glyphs are drawn over and not in.
///
/// On glass of the colour <tint>, a colour that is foreground on the tint is a
/// fill drawn on the glass, not the background, even where it covers most of
/// the box: the background is then the tint.
fn palette(
    sample: impl Fn(i64, i64) -> Option<Rgb>,
    scale: f64,
    bounds: Bounds,
    ink: bool,
    tint: Option<Rgb>,
) -> Option<Palette> {
    let (left, top) = (
        (bounds.x * scale).round() as i64,
        (bounds.y * scale).round() as i64,
    );
    let right = ((bounds.x + bounds.width) * scale).round() as i64;
    let bottom = ((bounds.y + bounds.height) * scale).round() as i64;
    let mut counts: HashMap<Rgb, usize> = HashMap::new();
    for y in top..bottom {
        for x in left..right {
            if let Some(colour) = sample(x, y) {
                *counts.entry(colour).or_default() += 1;
            }
        }
    }
    let most = background_of(&counts)?;
    let (background, lab) = tint
        .map(|tint| (tint, Lab::of(tint)))
        .filter(|(_, tint)| is_foreground(*tint, most.0))
        .unwrap_or(most);
    let pixels = counts.values().sum();
    let backdrop = backdrop_of(&sample, (left, top, right, bottom), lab);
    let is_foreground = |colour: Rgb| is_foreground(lab, colour);
    let mut ink_counts = counts.clone();
    if ink {
        // Whether one foreground colour fills more than half of the row.
        let line = |y: i64| -> bool {
            let mut row: HashMap<Rgb, usize> = HashMap::new();
            for x in left..right {
                if let Some(colour) = sample(x, y) {
                    *row.entry(colour).or_default() += 1;
                }
            }
            let visible: usize = row.values().sum();
            row.into_iter()
                .any(|(colour, count)| count * 2 > visible && is_foreground(colour))
        };
        let mut drop_row = |y: i64| {
            for x in left..right {
                if let Some(colour) = sample(x, y)
                    && let Some(count) = ink_counts.get_mut(&colour)
                {
                    *count -= 1;
                }
            }
        };
        for rows in [
            Box::new(top..bottom) as Box<dyn Iterator<Item = i64>>,
            Box::new((top..bottom).rev()),
        ] {
            for y in rows {
                if !line(y) {
                    break;
                }
                drop_row(y);
            }
        }
        ink_counts.retain(|_, count| *count > 0);
    }
    let surfaces = if ink {
        surfaces(&sample, (left, top, right, bottom), lab)
    } else {
        Vec::new()
    };
    let on_surface = |colour: Rgb| {
        let colour = Lab::of(colour);
        surfaces
            .iter()
            .any(|surface| delta_e(*surface, colour) <= DELTA_E_TOLERANCE)
    };
    let foreground = ink_counts
        .iter()
        .map(|(colour, count)| (*colour, *count))
        .filter(|(colour, _)| is_foreground(*colour) && !on_surface(*colour))
        .collect();
    Some(Palette {
        background,
        backdrop,
        foreground,
        colours: counts.into_iter().collect(),
        pixels,
    })
}

/// The palette of <bounds> in the picture of <side>. In an element on the glass
/// <face>, each pixel of the glass reads as the glass's tint, whatever shows
/// through it. A faint fill on the glass keeps its colour.
fn palette_on(side: &Inked, bounds: Bounds, ink: bool, face: Option<&Face>) -> Option<Palette> {
    let sample = |x, y| {
        let colour = side.shown_pixel(x, y)?;
        Some(match face {
            Some(face) if face.is_glass((x, y)) => face.tint(),
            _ => colour,
        })
    };
    palette(sample, side.side.scale, bounds, ink, face.map(Face::tint))
}

/// What the box from (`left`, `top`) to before (`right`, `bottom`), in
/// pixels, draws its glyphs over, given its background `background`: flat
/// when at least [`FLAT_BORDER_SHARE`] of its border's pixels lie within
/// [`DELTA_E_TOLERANCE`] of the background, else the groups of the border's
/// colours that each cover at least [`BACKDROP_SHARE`] of it.
fn backdrop_of(
    sample: &impl Fn(i64, i64) -> Option<Rgb>,
    (left, top, right, bottom): (i64, i64, i64, i64),
    background: Lab,
) -> Backdrop {
    let mut border: HashMap<Rgb, usize> = HashMap::new();
    for y in top..bottom {
        for x in left..right {
            if (x == left || x == right - 1 || y == top || y == bottom - 1)
                && let Some(colour) = sample(x, y)
            {
                *border.entry(colour).or_default() += 1;
            }
        }
    }
    let total: usize = border.values().sum();
    let near: usize = border
        .iter()
        .filter(|(colour, _)| delta_e(background, Lab::of(**colour)) <= DELTA_E_TOLERANCE)
        .map(|(_, count)| count)
        .sum();
    if near as f64 >= total as f64 * FLAT_BORDER_SHARE {
        return Backdrop::Flat;
    }
    let least = total as f64 * BACKDROP_SHARE;
    Backdrop::Varied(
        groups_of(border.into_iter())
            .into_iter()
            .filter(|group| group.total as f64 >= least)
            .map(|group| group.centre)
            .collect(),
    )
}

/// `#RRGGBB`.
pub(crate) fn hex(colour: Rgb) -> String {
    format!("#{:02X}{:02X}{:02X}", colour[0], colour[1], colour[2])
}

/// The colour warnings of the pairs, measured from each element's picture,
/// in the areas [`read_areas`] gives with the pairs' <moves>. <glass> holds the
/// glass faces that match.
pub(super) fn pairs(
    platform: Platform,
    board: &Side,
    shot: &Side,
    pairs: &[(Entry, Entry)],
    moves: &[Move],
    glass: &[Menu],
) -> Vec<Warning> {
    let (board_ink, shot_ink) = inked(board, shot);
    let mut warnings = Vec::new();
    let differ = |entry: &Entry, part: Part, from: Rgb, to: Rgb| {
        let delta = rgb_delta(from, to);
        (delta > DELTA_E_TOLERANCE).then(|| Warning::Colour {
            entry: entry.clone(),
            part,
            board: from,
            shot: to,
            delta,
        })
    };
    for (b, s) in pairs {
        // A clipped element's box holds part of its glyphs, and a covered
        // one's the covering view's pixels.
        if let Some(over) = cover::over(platform, board, shot, b, s) {
            drawing::log::note(format_args!(
                "colours of {:?} “{}” skipped: {over}",
                b.kind, b.words
            ));
            continue;
        }
        let shift = moves
            .iter()
            .find(|m| m.shot_index == s.index)
            .and_then(|m| m.shift);
        let [board_face, shot_face] = glass
            .iter()
            .find_map(|menu| menu.faces_around(b.index))
            .map_or([None, None], |faces| faces.map(Some));
        for (board_area, shot_area) in read_areas(board, shot, b, s, shift) {
            let text = b.kind == Role::Text;
            let from = palette_on(&board_ink, board_area, text, board_face);
            let to = palette_on(&shot_ink, shot_area, text, shot_face);
            if let (Some(from), Some(to)) = (&from, &to) {
                // A box that fits its glyph tightly is mostly glyph, and a looser
                // box is mostly surface, so one side's majority colour can be the
                // other's glyph. The backgrounds differ when each side's lacks in
                // the other's box.
                if !from.draws(to.background) && !to.draws(from.background) {
                    warnings.extend(differ(b, Part::Background, from.background, to.background));
                }
            }
            match b.kind {
                Role::Text => warnings.extend(
                    match (
                        from.as_ref().and_then(Palette::glyph_colour),
                        to.as_ref().and_then(Palette::glyph_colour),
                    ) {
                        (Some(drawn), Some(measured))
                            if matches!((&from, &to), (Some(from), Some(to))
                                if is_partial_coverage(to, measured, from, drawn)
                                    || is_partial_coverage(from, drawn, to, measured)) =>
                        {
                            None
                        }
                        (Some(from), Some(to)) => differ(b, Part::Text, from, to),
                        (None, Some(_)) => {
                            Some(unmeasured(b, PictureSide::Board, &board.elements[b.index]))
                        }
                        (Some(_), None) => {
                            Some(unmeasured(b, PictureSide::Shot, &shot.elements[s.index]))
                        }
                        (None, None) => None,
                    },
                ),
                _ => {
                    if let (Some(from), Some(to)) = (&from, &to) {
                        warnings.extend(unmatched(b, from, to));
                    }
                }
            }
        }
    }
    warnings
}

/// How many times the area of one side's box a text's box on the other side
/// covers, more than which it holds more than the text: a whole strip, an
/// avatar, or a second text.
const WIDE_BOX: f64 = 2.0;

/// The areas, (board, shot), in which the colours of the pair <b>, <s> are
/// read: the two boxes, except for a text whose box on one side is more than
/// [`WIDE_BOX`] times the size of its box on the other. The text draws in the
/// smaller box, so both sides read there, the larger side's area moved by the
/// pair's measured <shift> (`geometry::Move::shift`). When the shot's box is
/// more than that times each board text's box, as it is for a run of texts the
/// shot reads as one, each board text reads apart in its own box: a run may
/// set its texts in several colours.
fn read_areas(
    board: &Side,
    shot: &Side,
    b: &Entry,
    s: &Entry,
    shift: Option<(f64, f64)>,
) -> Vec<(Bounds, Bounds)> {
    let (board_box, shot_box) = (b.bounds(board.elements), shot.elements[s.index].bounds);
    if b.kind != Role::Text {
        return vec![(board_box, shot_box)];
    }
    let area = |bounds: Bounds| bounds.width * bounds.height;
    // The move to read the other side's area by, in place when no shift was
    // measured.
    let measured = || {
        shift.unwrap_or_else(|| {
            drawing::log::note(format_args!(
                "colours of {:?} “{}” read in place: no shift was measured",
                b.kind, b.words
            ));
            (0.0, 0.0)
        })
    };
    let moved = |bounds: Bounds, (dx, dy): (f64, f64)| Bounds {
        x: bounds.x + dx,
        y: bounds.y + dy,
        ..bounds
    };
    let texts: Vec<Bounds> = std::iter::once(b.index)
        .chain(b.folded.iter().copied())
        .map(|index| board.elements[index].bounds)
        .collect();
    if texts
        .iter()
        .all(|text| area(shot_box) > WIDE_BOX * area(*text))
    {
        let shift = measured();
        texts
            .into_iter()
            .map(|text| (text, moved(text, shift)))
            .collect()
    } else if area(board_box) > WIDE_BOX * area(shot_box) {
        let (dx, dy) = measured();
        vec![(moved(shot_box, (-dx, -dy)), shot_box)]
    } else {
        vec![(board_box, shot_box)]
    }
}

/// Whether the glyph colour `thin` of `partial` is a glyph drawn in `full` of
/// `whole` that no pixel covers in full: `partial` reaches no full coverage,
/// and `thin` lies on the line from its background to `full`'s colour,
/// [`THIN_GLYPH_PEAK`] of the way or more, within [`DELTA_E_TOLERANCE`].
fn is_partial_coverage(partial: &Palette, thin: Rgb, whole: &Palette, full: Rgb) -> bool {
    !partial.reaches_full_coverage(thin) && partial.is_on_blend(thin, whole.offset(full))
}

/// The foreground colours that one of <board> and <shot> draws as a part of
/// the element and the other draws no colour within [`DELTA_E_TOLERANCE`] of,
/// its background included and at any share of its box: a part that covers
/// just under the share on one side still matches, and so does a glyph that
/// the other side's tighter box makes its background.
fn unmatched(entry: &Entry, board: &Palette, shot: &Palette) -> Vec<Warning> {
    let lacking = |drawn: &Palette, other: &Palette, side: PictureSide| {
        drawn
            .parts()
            .into_iter()
            .filter(|part| !other.draws(part.colour))
            .map(|part| Warning::ForegroundColour {
                entry: entry.clone(),
                side,
                colour: part.colour,
            })
            .collect::<Vec<_>>()
    };
    let mut found = lacking(board, shot, PictureSide::Board);
    found.extend(lacking(shot, board, PictureSide::Shot));
    found
}

fn unmeasured(entry: &Entry, side: PictureSide, element: &Element) -> Warning {
    Warning::TextColourUnavailable {
        entry: entry.clone(),
        side,
        recorded: element.text.as_ref().and_then(|style| style.color.clone()),
    }
}

#[cfg(test)]
#[path = "colour_tests.rs"]
mod tests;

//! Glass menus and alerts. The board's role gives the face's bounds there. The
//! elements inside the face give the places where the shot may draw it, and the
//! face's rims show which of them it is.
//! Where both pictures show the same tint and rim, compare the foreground
//! without comparing the colours the glass picks up from behind it.

use super::colour::{Lab, Rgb, delta_e, is_foreground, rgb_delta};
use super::ink::{Inked, Rect, Unmeasured, inked};
use super::normalize::Entry;
use super::{DELTA_E_TOLERANCE, PictureSide, Side, cover, geometry};
use crate::backend::Glass;
use drawing::element_list::{Bounds, Cover};
use std::collections::{HashSet, VecDeque};

#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub(crate) struct UnreadGlass {
    picture: PictureSide,
    sample: Bounds,
    reason: Unmeasured,
    glass: Glass,
}

impl UnreadGlass {
    pub(crate) fn sentence(&self) -> String {
        let picture = match self.picture {
            PictureSide::Board => "board",
            PictureSide::Shot => "shot",
        };
        let Bounds {
            x,
            y,
            width,
            height,
        } = self.sample;
        let face = match self.glass {
            Glass::Menu => "menu",
            Glass::Alert => "alert",
        };
        format!(
            "The checker compared the glass {face} as a picture because the {width:.1} by \
             {height:.1} pt {picture} sample at ({x:.1}, {y:.1}) {}.",
            self.reason
        )
    }
}

pub(super) struct Menu {
    /// The matched elements inside the face, by index in the board's list.
    elements: Vec<usize>,
    board: Face,
    shot: Face,
}

impl Menu {
    pub(super) fn matching(
        glass: Glass,
        board: &Side,
        shot: &Side,
        pairs: &[(Entry, Entry)],
        system: &[Bounds],
        unread: &mut Vec<UnreadGlass>,
    ) -> Vec<Self> {
        let pictures = std::cell::LazyCell::new(|| {
            let (board, shot) = inked(board, shot);
            (
                board.hiding(system.iter().copied()),
                shot.hiding(system.iter().copied()),
            )
        });
        board
            .elements
            .iter()
            .enumerate()
            .filter(|(_, e)| match glass {
                Glass::Menu => e.native == "menu" && e.parent.is_none() && e.cover == Cover::Clear,
                Glass::Alert => e.native == "alertdialog",
            })
            .map(|(index, e)| (index, e.bounds))
            .filter(|(_, bounds)| !system.iter().any(|area| bounds.middle_within(*area)))
            .filter_map(|(index, bounds)| {
                let inside: Vec<&(Entry, Entry)> = pairs
                    .iter()
                    .filter(|(b, _)| cover::descends_from(board.elements, b.index, index))
                    .collect();
                let moves: Vec<(f64, f64)> = inside
                    .iter()
                    .map(|(b, s)| {
                        geometry::shared_move(b.bounds(board.elements), s.bounds(shot.elements))
                    })
                    .collect();
                let read = |side: &Inked, picture, places: &[Bounds]| {
                    let (place, rims) = Rims::find(side, places, picture, glass)?;
                    Face::read(side, place, rims, picture, glass).map_err(|sample| vec![sample])
                };
                let pair = read(&pictures.0, PictureSide::Board, &[bounds]).and_then(|board| {
                    read(
                        &pictures.1,
                        PictureSide::Shot,
                        &places(bounds, &moves, shot.scale),
                    )
                    .map(|shot| (board, shot))
                });
                match pair {
                    Ok((board, shot)) => board.matches(&shot, glass).then(|| Self {
                        elements: inside.iter().map(|(b, _)| b.index).collect(),
                        board,
                        shot,
                    }),
                    Err(samples) => {
                        unread.extend(samples);
                        None
                    }
                }
            })
            .collect()
    }

    /// Whether both pictures show bare glass at the pixels <board> and
    /// <shot>. Keep an icon, text or other foreground on either side, even if
    /// the other picture shows bare glass at that point.
    pub(super) fn background(&self, [board, shot]: [(i64, i64); 2]) -> bool {
        self.board.is_bare(board) && self.shot.is_bare(shot)
    }

    /// The face on each side, the board's first, when the board's element
    /// <index> is inside it.
    pub(super) fn faces_around(&self, index: usize) -> Option<[&Face; 2]> {
        self.elements
            .contains(&index)
            .then_some([&self.board, &self.shot])
    }
}

/// Where the shot may draw the face that the board draws at <bounds>, given the
/// <moves> of the elements inside it: at the board's bounds, or as far from
/// them as one of the elements. The move that the most elements share, to the
/// pixel at <scale> pixels to the point, comes last: the rims do not tell apart
/// two places that differ across, and [`Rims::find`] takes the last of those.
fn places(bounds: Bounds, moves: &[(f64, f64)], scale: f64) -> Vec<Bounds> {
    if moves.is_empty() {
        crate::log::note(format_args!(
            "the glass at ({:.1}, {:.1}) read in place: no element inside it matched",
            bounds.x, bounds.y
        ));
    }
    let pixels = |(dx, dy): (f64, f64)| ((dx * scale).round(), (dy * scale).round());
    let mut by_shared = moves.to_vec();
    by_shared.sort_by_key(|&by| {
        moves
            .iter()
            .filter(|&&other| pixels(other) == pixels(by))
            .count()
    });
    std::iter::once(bounds)
        .chain(by_shared.into_iter().map(|(dx, dy)| Bounds {
            x: bounds.x + dx,
            y: bounds.y + dy,
            ..bounds
        }))
        .collect()
}

/// The middle colour of the area <sample> of a glass face's picture.
fn read_sample(
    side: &Inked,
    sample: Bounds,
    picture: PictureSide,
    glass: Glass,
) -> Result<Rgb, UnreadGlass> {
    median(side, sample).map_err(|reason| UnreadGlass {
        picture,
        sample,
        reason,
        glass,
    })
}

pub(super) struct Face {
    tint: Rgb,
    rims: Rims,
    bare: Bare,
}

impl Face {
    fn read(
        side: &Inked,
        bounds: Bounds,
        rims: Rims,
        picture: PictureSide,
        glass: Glass,
    ) -> Result<Self, UnreadGlass> {
        let tint = read_sample(side, bounds, picture, glass)?;
        let bare = Bare::read(side, bounds, tint, &rims);
        Ok(Self { tint, rims, bare })
    }

    fn matches(&self, other: &Self, glass: Glass) -> bool {
        rgb_delta(self.tint, other.tint) <= DELTA_E_TOLERANCE
            && self.rims.top.matches(&other.rims.top, glass)
            && self.rims.bottom.matches(&other.rims.bottom, glass)
    }

    /// The colour that the glass has with nothing behind it.
    pub(super) fn tint(&self) -> Rgb {
        self.tint
    }

    /// Whether the picture shows bare glass, or the face's rim, at the pixel.
    pub(super) fn is_bare(&self, pixel: (i64, i64)) -> bool {
        self.bare.holds(pixel)
    }
}

/// The pixels where a picture shows a face's glass and nothing drawn on it.
struct Bare {
    rect: Rect,
    /// Whether each pixel of `rect` is bare, row by row.
    pixels: Vec<bool>,
    /// The pixels outside the face's edge that show no more than the line that
    /// the glass darkens the page with ([`edge_line`]).
    edge_line: HashSet<(i64, i64)>,
}

impl Bare {
    /// A pixel is bare where its colour is no foreground on the glass around
    /// it ([`glass_around`]), or on the rim at the face's straight edge.
    fn read(side: &Inked, bounds: Bounds, tint: Rgb, rims: &Rims) -> Self {
        let scale = side.side.scale;
        let rect = Rect::of(side.side.picture, scale, bounds);
        let shown: Vec<Option<Rgb>> = (rect.top..rect.bottom)
            .flat_map(|y| (rect.left..rect.right).map(move |x| (x, y)))
            .map(|(x, y)| side.shown_pixel(x, y))
            .collect();
        let point = (scale.round() as i64).max(1);
        let around = glass_around(&shown, rect.width(), point, tint);
        let columns = rect.width() as usize;
        let pixels = shown
            .iter()
            .zip(around)
            .enumerate()
            .map(|(at, (shown, around))| {
                let Some(colour) = *shown else {
                    return false;
                };
                // Inside the face the rim's colour can also be an icon's or a
                // separator's, even near a corner.
                let from_top = ((rect.top + (at / columns) as i64) as f64 + 0.5) / scale - bounds.y;
                let from_bottom = bounds.height - from_top;
                let (distance, rim) = if from_top < from_bottom {
                    (from_top, &rims.top)
                } else {
                    (from_bottom, &rims.bottom)
                };
                around.is_some_and(|glass| !is_foreground(glass, colour))
                    || (distance <= 1.0 && !is_foreground(rim.edge, colour))
            })
            .collect();
        Self {
            rect,
            pixels,
            edge_line: edge_line(side, rect, point),
        }
    }

    fn holds(&self, (x, y): (i64, i64)) -> bool {
        if self.rect.holds(x, y) {
            let at = (y - self.rect.top) * self.rect.width() + (x - self.rect.left);
            self.pixels[at as usize]
        } else {
            self.edge_line.contains(&(x, y))
        }
    }
}

/// The pixels within one point (<point> pixels) outside the edges of the face
/// <rect> that are no lighter than the page one point farther out. iOS's glass
/// darkens the page in a line there, which a board's glass does not draw. A
/// lighter pixel is something that the page or the app draws.
fn edge_line(side: &Inked, rect: Rect, point: i64) -> HashSet<(i64, i64)> {
    let beside = (rect.top..rect.bottom).flat_map(|y| {
        (1..=point).flat_map(move |out| {
            [
                ((rect.left - out, y), (-point, 0)),
                ((rect.right - 1 + out, y), (point, 0)),
            ]
        })
    });
    let above_and_below = (rect.left..rect.right).flat_map(|x| {
        (1..=point).flat_map(move |out| {
            [
                ((x, rect.top - out), (0, -point)),
                ((x, rect.bottom - 1 + out), (0, point)),
            ]
        })
    });
    beside
        .chain(above_and_below)
        .filter(|&((x, y), (dx, dy))| {
            let pixels = (side.shown_pixel(x, y), side.shown_pixel(x + dx, y + dy));
            let (Some(colour), Some(page)) = pixels else {
                return false;
            };
            colour
                .iter()
                .zip(page)
                .all(|(colour, page)| *colour <= page)
                || rgb_delta(colour, page) <= DELTA_E_TOLERANCE
        })
        .map(|(pixel, _)| pixel)
        .collect()
}

/// The colour of the glass at each pixel of a face <columns> pixels wide,
/// whose pixels are <shown>, none where hidden, at <point> pixels to the
/// point. None where no gradual pixel of the face is near the glass's <tint>.
///
/// Glass blurs what is behind it, so its colour changes gradually, however
/// far from the tint it gets, while a label, a symbol, a separator or a fill
/// drawn on the glass ends at an edge. So the glass is each gradual pixel that
/// is no foreground on the tint, and each that a path of gradual pixels joins
/// to one of those. A pixel is gradual when the pixels one point from it,
/// across and down, differ from it by at most [`DELTA_E_TOLERANCE`]. Each
/// other pixel has the glass's colour at the nearest pixel of glass.
fn glass_around(shown: &[Option<Rgb>], columns: i64, point: i64, tint: Rgb) -> Vec<Option<Lab>> {
    let rows = shown.len() as i64 / columns;
    let colours: Vec<Option<Lab>> = shown.iter().map(|rgb| rgb.map(Lab::of)).collect();
    let beside = |at: usize, reach: i64| {
        let (x, y) = (at as i64 % columns, at as i64 / columns);
        [(-reach, 0), (reach, 0), (0, -reach), (0, reach)]
            .into_iter()
            .map(move |(dx, dy)| (x + dx, y + dy))
            .filter(move |(x, y)| (0..columns).contains(x) && (0..rows).contains(y))
            .map(move |(x, y)| (y * columns + x) as usize)
    };
    let gradual: Vec<bool> = colours
        .iter()
        .enumerate()
        .map(|(at, colour)| {
            colour.is_some_and(|colour| {
                beside(at, point)
                    .filter_map(|near| colours[near])
                    .all(|near| delta_e(colour, near) <= DELTA_E_TOLERANCE)
            })
        })
        .collect();
    let tint = Lab::of(tint);
    let mut around: Vec<Option<Lab>> = vec![None; shown.len()];
    let mut glass: Vec<usize> = (0..shown.len())
        .filter(|&at| gradual[at] && shown[at].is_some_and(|c| !is_foreground(tint, c)))
        .collect();
    for &at in &glass {
        around[at] = colours[at];
    }
    let mut next = 0;
    while let Some(&at) = glass.get(next) {
        next += 1;
        for near in beside(at, 1) {
            if gradual[near] && around[near].is_none() {
                around[near] = colours[near];
                glass.push(near);
            }
        }
    }
    let mut spreading = VecDeque::from(glass);
    while let Some(at) = spreading.pop_front() {
        for near in beside(at, 1) {
            if around[near].is_none() {
                around[near] = around[at];
                spreading.push_back(near);
            }
        }
    }
    around
}

/// The highlights along a face's top and bottom edges.
struct Rims {
    top: Rim,
    bottom: Rim,
}

impl Rims {
    /// The place among <places> where the picture shows a face's rims, and the
    /// rims there. A face has a light rim at its top and at its bottom, so it is
    /// where the fainter of the two stands out the most, and at the last such
    /// place when several show them alike. When the picture can be read at none
    /// of the places, gives why for each.
    fn find(
        side: &Inked,
        places: &[Bounds],
        picture: PictureSide,
        glass: Glass,
    ) -> Result<(Bounds, Self), Vec<UnreadGlass>> {
        let mut found: Option<(Bounds, Self)> = None;
        let mut unread = Vec::new();
        for &place in places {
            match Self::read(side, place, picture, glass) {
                Ok(rims) => {
                    if found
                        .as_ref()
                        .is_none_or(|(_, best)| rims.contrast() >= best.contrast())
                    {
                        found = Some((place, rims));
                    }
                }
                Err(sample) => {
                    crate::log::note(format_args!(
                        "no glass looked for at ({:.1}, {:.1}): the rim sample {}",
                        place.x, place.y, sample.reason
                    ));
                    unread.push(sample);
                }
            }
        }
        found.ok_or(unread)
    }

    fn read(
        side: &Inked,
        bounds: Bounds,
        picture: PictureSide,
        glass: Glass,
    ) -> Result<Self, UnreadGlass> {
        // The straight middle of each edge carries the highlight. At
        // the corners iOS fades it into the page. Compare the highlight
        // against the local glass, a few points in from the edge.
        let colour = |y| {
            let strip = Bounds {
                x: bounds.x + bounds.width / 4.0,
                y,
                width: bounds.width / 2.0,
                height: 1.0,
            };
            read_sample(side, strip, picture, glass).map(Lab::of)
        };
        let rim = |y, inset| -> Result<Rim, UnreadGlass> {
            Ok(Rim {
                edge: colour(y)?,
                inside: colour(y + inset)?,
            })
        };
        Ok(Self {
            top: rim(bounds.y, 3.0)?,
            bottom: rim(bounds.y + bounds.height - 1.0, -3.0)?,
        })
    }

    /// How much lighter than the glass inside it the fainter rim is.
    fn contrast(&self) -> f64 {
        let lighter = |rim: &Rim| rim.edge.l - rim.inside.l;
        lighter(&self.top).min(lighter(&self.bottom))
    }
}

struct Rim {
    edge: Lab,
    inside: Lab,
}

impl Rim {
    fn matches(&self, other: &Self, glass: Glass) -> bool {
        let first = delta_e(self.edge, self.inside);
        let second = delta_e(other.edge, other.inside);
        self.edge.l > self.inside.l
            && other.edge.l > other.inside.l
            && first > DELTA_E_TOLERANCE
            && second > DELTA_E_TOLERANCE
            && (matches!(glass, Glass::Alert) || (first - second).abs() <= DELTA_E_TOLERANCE)
    }
}

/// The median of each channel keeps a reflection or a line of text
/// covering less than half the area from deciding the colour.
fn median(side: &Inked, bounds: Bounds) -> Result<Rgb, Unmeasured> {
    let colours = side.shown(bounds)?;
    let mut channels = std::array::from_fn(|_| Vec::with_capacity(colours.len()));
    for rgb in colours {
        for (channel, value) in channels.iter_mut().zip(rgb) {
            channel.push(value);
        }
    }
    Ok(channels.map(|mut values| {
        let middle = values.len() / 2;
        *values.select_nth_unstable(middle).1
    }))
}

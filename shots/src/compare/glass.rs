//! Glass menus and alerts. The board's role gives the face's bounds there. The
//! elements inside the face give the places where the shot may draw it, and the
//! face's rims show which of them it is.
//! Where both pictures show the same tint and rim, compare the foreground
//! without comparing the colours the glass picks up from behind it.

use super::colour::{Lab, Rgb, delta_e, is_foreground, rgb_delta};
use super::components::components;
use super::ink::{Inked, Rect, Unmeasured, inked};
use super::normalize::Entry;
use super::regions::one_point;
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
/// <moves> of the elements inside it. A rim runs across the face, so the rims
/// show how far down the face is and not how far across: the glass behind a rim
/// changes its contrast from one column to the next. So each place is as far
/// across as the most elements moved, and either at the board's height or as far
/// down as one of the elements moved. The move down that the most elements
/// share, to the pixel at <scale> pixels to the point, comes last:
/// [`Rims::find`] takes the last of the places that show the rims alike.
fn places(bounds: Bounds, moves: &[(f64, f64)], scale: f64) -> Vec<Bounds> {
    let (across, down): (Vec<f64>, Vec<f64>) = moves.iter().copied().unzip();
    let Some(&across) = by_shared(across, scale).last() else {
        crate::log::note(format_args!(
            "the glass at ({:.1}, {:.1}) read in place: no element inside it matched",
            bounds.x, bounds.y
        ));
        return vec![bounds];
    };
    std::iter::once(0.0)
        .chain(by_shared(down, scale))
        .map(|down| bounds.moved((across, down)))
        .collect()
}

/// The <moves> along one axis, the one that the most of them share last, to the
/// pixel at <scale> pixels to the point. Of moves that as many share, the
/// shortest comes last.
fn by_shared(mut moves: Vec<f64>, scale: f64) -> Vec<f64> {
    let pixels: Vec<i64> = moves.iter().map(|by| (by * scale).round() as i64).collect();
    moves.sort_by_key(|by| {
        let by = (by * scale).round() as i64;
        let shared = pixels.iter().filter(|&&other| other == by).count();
        (shared, std::cmp::Reverse(by.abs()))
    });
    moves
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

    /// Whether the glass, its rim or its edge line gives the pixel its colour. A
    /// faint fill is bare ([`Self::is_bare`]) and not this.
    pub(super) fn is_glass(&self, pixel: (i64, i64)) -> bool {
        self.bare.shows(pixel) == Shows::Glass
    }

    /// The colour that the glass has with nothing behind it.
    pub(super) fn tint(&self) -> Rgb {
        self.tint
    }

    /// Whether the picture shows no foreground at the pixel.
    fn is_bare(&self, pixel: (i64, i64)) -> bool {
        self.bare.shows(pixel) != Shows::Foreground
    }
}

/// What a picture shows at a pixel of a face.
#[derive(Clone, Copy, PartialEq)]
enum Shows {
    /// The glass, with the colour it picks up from behind it, or its rim.
    Glass,
    /// A colour near the glass's tint, parted by an edge from glass of another
    /// colour: a faint fill drawn on the glass, or the glass past the end of a
    /// thing behind it. The picture does not tell which.
    Faint,
    /// A thing drawn on the glass, or a pixel that is hidden or off the face.
    Foreground,
}

/// What a picture shows at the pixels of a face.
struct Bare {
    rect: Rect,
    /// What each pixel of `rect` shows, row by row.
    pixels: Vec<Shows>,
    /// The pixels outside the face's edge that show no more than the line that
    /// the glass darkens the page with ([`edge_line`]).
    edge_line: HashSet<(i64, i64)>,
}

impl Bare {
    /// A pixel is no foreground where its colour is none on the glass around it
    /// ([`glass_around`]), or on the rim at the face's straight edge
    /// ([`along_rim`]).
    fn read(side: &Inked, bounds: Bounds, tint: Rgb, rims: &Rims) -> Self {
        let scale = side.side.scale;
        let rect = Rect::of(side.side.picture, scale, bounds);
        let shown: Vec<Option<Rgb>> = (rect.top..rect.bottom)
            .flat_map(|y| (rect.left..rect.right).map(move |x| (x, y)))
            .map(|(x, y)| side.shown_pixel(x, y))
            .collect();
        let point = one_point(side.side);
        let around = glass_around(&shown, rect.width() as usize, point, tint);
        let columns = rect.width() as usize;
        let on_rim: Vec<bool> = shown
            .chunks(columns)
            .enumerate()
            .flat_map(|(row, colours)| {
                // Inside the face the rim's colour can also be an icon's or a
                // separator's, even near a corner.
                let from_top = ((rect.top + row as i64) as f64 + 0.5) / scale - bounds.y;
                let from_bottom = bounds.height - from_top;
                let (distance, rim) = if from_top < from_bottom {
                    (from_top, &rims.top)
                } else {
                    (from_bottom, &rims.bottom)
                };
                if distance <= 1.0 {
                    along_rim(colours, rim.edge, point)
                } else {
                    vec![false; columns]
                }
            })
            .collect();
        let pixels = shown
            .iter()
            .zip(around)
            .zip(on_rim)
            .map(|((shown, around), on_rim)| {
                let Some(colour) = *shown else {
                    return Shows::Foreground;
                };
                if on_rim {
                    return Shows::Glass;
                }
                match around {
                    Some(around) if !is_foreground(around.colour, colour) => {
                        if around.faint {
                            Shows::Faint
                        } else {
                            Shows::Glass
                        }
                    }
                    _ => Shows::Foreground,
                }
            })
            .collect();
        Self {
            rect,
            pixels,
            edge_line: edge_line(side, rect, point),
        }
    }

    fn shows(&self, (x, y): (i64, i64)) -> Shows {
        if self.rect.holds(x, y) {
            let at = (y - self.rect.top) * self.rect.width() + (x - self.rect.left);
            self.pixels[at as usize]
        } else if self.edge_line.contains(&(x, y)) {
            Shows::Glass
        } else {
            Shows::Foreground
        }
    }
}

/// Which pixels of a row of a face's rim, whose pixels are <shown>, none where
/// hidden, at <point> pixels to the point, are the rim: those that are no
/// foreground on the rim's colour <edge>, and each run of [`gradual`] pixels
/// that has one of those. The rim bends in light from past the face's edge, so
/// a thing there colours it gradually along the edge, however far from <edge>,
/// while a thing drawn on the rim ends at an edge of its own.
fn along_rim(shown: &[Option<Rgb>], edge: Lab, point: i64) -> Vec<bool> {
    let colours: Vec<Option<Lab>> = shown.iter().map(|rgb| rgb.map(Lab::of)).collect();
    let mut rim: Vec<bool> = shown
        .iter()
        .map(|rgb| rgb.is_some_and(|rgb| !is_foreground(edge, rgb)))
        .collect();
    let gradual = gradual(&colours, shown.len(), point);
    let along: Vec<usize> = (0..shown.len()).collect();
    for run in along.chunk_by(|&a, &b| gradual[a] == gradual[b]) {
        if gradual[run[0]] && run.iter().any(|&at| rim[at]) {
            rim[run[0]..=run[run.len() - 1]].fill(true);
        }
    }
    rim
}

/// The pixels <reach> pixels left and right of and above and below the pixel
/// <at> in a picture <columns> by <rows> pixels, those that the picture has.
fn beside((columns, rows): (usize, usize), at: usize, reach: i64) -> impl Iterator<Item = usize> {
    let (x, y) = ((at % columns) as i64, (at / columns) as i64);
    [(-reach, 0), (reach, 0), (0, -reach), (0, reach)]
        .into_iter()
        .map(move |(dx, dy)| (x + dx, y + dy))
        .filter(move |(x, y)| (0..columns as i64).contains(x) && (0..rows as i64).contains(y))
        .map(move |(x, y)| y as usize * columns + x as usize)
}

/// Which pixels of a picture <columns> wide, whose colours are <colours>, none
/// where hidden, are gradual: the pixels one point (<point> pixels) from it,
/// across and down, differ from it by at most [`DELTA_E_TOLERANCE`].
fn gradual(colours: &[Option<Lab>], columns: usize, point: i64) -> Vec<bool> {
    let size = (columns, colours.len() / columns);
    colours
        .iter()
        .enumerate()
        .map(|(at, colour)| {
            colour.is_some_and(|colour| {
                beside(size, at, point)
                    .filter_map(|near| colours[near])
                    .all(|near| delta_e(colour, near) <= DELTA_E_TOLERANCE)
            })
        })
        .collect()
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

/// The glass at a pixel, or at the nearest pixel that shows glass.
#[derive(Clone, Copy)]
struct Around {
    colour: Lab,
    /// Whether an edge parts this glass from glass of another colour
    /// ([`Shows::Faint`]).
    faint: bool,
}

/// The glass around each pixel of a face <columns> pixels wide, whose pixels
/// are <shown>, none where hidden, at <point> pixels to the point. None where
/// no gradual pixel of the face is near the glass's <tint>.
///
/// Glass blurs what is behind it, so its colour changes gradually, however
/// far from the tint it gets, while a label, a symbol, a separator or a fill
/// drawn on the glass ends at an edge. So the glass is each group of
/// [`gradual`] pixels that share edges and of which one is no foreground on the
/// tint. Each other pixel has the glass at the nearest pixel of glass.
///
/// The largest group is the face's own glass, and so is each group with a pixel
/// within [`DELTA_E_TOLERANCE`] of the tint. The largest can be without one: the
/// median that gives the tint can mix the channels of several colours. In
/// another group, a pixel is faint when it is farther than that from the
/// nearest pixel of the face's own glass, as a fill is. A pocket of
/// glass that a closed letter cuts off has the colour of the glass outside the
/// letter.
fn glass_around(
    shown: &[Option<Rgb>],
    columns: usize,
    point: i64,
    tint: Rgb,
) -> Vec<Option<Around>> {
    let rows = shown.len() / columns;
    let colours: Vec<Option<Lab>> = shown.iter().map(|rgb| rgb.map(Lab::of)).collect();
    let gradual = gradual(&colours, columns, point);
    let tint_lab = Lab::of(tint);
    let near_tint = |at: usize| shown[at].is_some_and(|rgb| !is_foreground(tint_lab, rgb));
    let at_tint =
        |at: usize| colours[at].is_some_and(|lab| delta_e(tint_lab, lab) <= DELTA_E_TOLERANCE);
    let groups: Vec<Vec<usize>> = components(columns, rows, |x, y| gradual[y * columns + x])
        .into_iter()
        .map(|group| group.cells.iter().map(|(x, y)| y * columns + x).collect())
        .filter(|group: &Vec<usize>| group.iter().any(|&at| near_tint(at)))
        .collect();
    let largest = groups.iter().map(Vec::len).max();
    let (own, parted): (Vec<_>, Vec<_>) = groups
        .into_iter()
        .partition(|group| Some(group.len()) == largest || group.iter().any(|&at| at_tint(at)));
    // Gives each pixel without a value the one of the nearest pixel with one.
    let spread = |mut values: Vec<Option<Around>>| {
        let mut spreading: VecDeque<usize> = (0..values.len())
            .filter(|&at| values[at].is_some())
            .collect();
        while let Some(at) = spreading.pop_front() {
            for near in beside((columns, rows), at, 1) {
                if values[near].is_none() {
                    values[near] = values[at];
                    spreading.push_back(near);
                }
            }
        }
        values
    };
    let mut glass: Vec<Option<Around>> = vec![None; shown.len()];
    for at in own.into_iter().flatten() {
        glass[at] = colours[at].map(|colour| Around {
            colour,
            faint: false,
        });
    }
    if parted.is_empty() {
        return spread(glass);
    }
    let nearest_own = spread(glass.clone());
    let nearest = |at: usize| {
        nearest_own[at]
            .expect("the largest group is the face's own glass and spreads to each pixel")
    };
    for at in parted.into_iter().flatten() {
        glass[at] = colours[at].map(|colour| Around {
            colour,
            faint: delta_e(nearest(at).colour, colour) > DELTA_E_TOLERANCE,
        });
    }
    spread(glass)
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

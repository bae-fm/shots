//! Glass menus and alerts. The board's role gives the face's bounds there,
//! and the elements inside the face show how far from them the shot draws it.
//! Where both pictures show the same tint and rim, compare the foreground
//! without comparing the colours the glass picks up from behind it.

use super::colour::{Lab, Rgb, delta_e, is_foreground};
use super::ink::{Inked, Unmeasured, inked};
use super::normalize::Entry;
use super::{DELTA_E_TOLERANCE, PictureSide, REGION_CELL, Side, cover, geometry};
use crate::backend::Glass;
use drawing::element_list::{Bounds, Cover};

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
                let shifts = pairs
                    .iter()
                    .filter(|(b, _)| cover::descends_from(board.elements, b.index, index))
                    .map(|(b, s)| {
                        geometry::shared_move(b.bounds(board.elements), s.bounds(shot.elements))
                    })
                    .collect();
                let in_shot = moved(bounds, shifts);
                let pair =
                    Face::read(&pictures.0, bounds, PictureSide::Board, glass).and_then(|board| {
                        Face::read(&pictures.1, in_shot, PictureSide::Shot, glass)
                            .map(|shot| (board, shot))
                    });
                match pair {
                    Ok((board, shot)) => {
                        board.matches(&shot, glass).then_some(Self { board, shot })
                    }
                    Err(sample) => {
                        unread.push(sample);
                        None
                    }
                }
            })
            .collect()
    }

    /// Keep an icon, text or other foreground on either side, even if
    /// the other picture shows bare glass at that point.
    pub(super) fn background(
        &self,
        here: (f64, f64),
        there: (f64, f64),
        colours: (Rgb, Rgb),
    ) -> bool {
        self.board.background(here, colours.0) && self.shot.background(there, colours.1)
    }
}

/// <bounds> moved, on each axis, by the median of <shifts>, or in place when
/// there are none. The median leaves out an element that moved inside the
/// face.
fn moved(bounds: Bounds, shifts: Vec<(f64, f64)>) -> Bounds {
    let (across, down): (Vec<f64>, Vec<f64>) = shifts.into_iter().unzip();
    let median = |mut shifts: Vec<f64>| {
        shifts.sort_by(f64::total_cmp);
        shifts.get(shifts.len() / 2).copied().unwrap_or(0.0)
    };
    Bounds {
        x: bounds.x + median(across),
        y: bounds.y + median(down),
        ..bounds
    }
}

struct Face {
    bounds: Bounds,
    tint: Lab,
    top: Rim,
    bottom: Rim,
}

impl Face {
    fn read(
        side: &Inked,
        bounds: Bounds,
        picture: PictureSide,
        glass: Glass,
    ) -> Result<Self, UnreadGlass> {
        // The straight middle of each edge carries the highlight. At
        // the corners iOS fades it into the page. Compare the highlight
        // against the local glass, a few points in from the edge.
        let strip = |y| Bounds {
            x: bounds.x + bounds.width / 4.0,
            y,
            width: bounds.width / 2.0,
            height: 1.0,
        };
        let sample = |sample| {
            median(side, sample).map_err(|reason| UnreadGlass {
                picture,
                sample,
                reason,
                glass,
            })
        };
        let rim = |y, inset| -> Result<Rim, UnreadGlass> {
            Ok(Rim {
                edge: sample(strip(y))?,
                inside: sample(strip(y + inset))?,
            })
        };
        Ok(Self {
            bounds,
            tint: sample(bounds)?,
            top: rim(bounds.y, 3.0)?,
            bottom: rim(bounds.y + bounds.height - 1.0, -3.0)?,
        })
    }

    fn matches(&self, other: &Self, glass: Glass) -> bool {
        delta_e(self.tint, other.tint) <= DELTA_E_TOLERANCE
            && self.top.matches(&other.top, glass)
            && self.bottom.matches(&other.bottom, glass)
    }

    fn background(&self, (x, y): (f64, f64), colour: Rgb) -> bool {
        if !self.bounds.contains(x, y) {
            return false;
        }
        if !is_foreground(self.tint, colour) {
            return true;
        }
        // Rim colour identifies the straight edge here. Inside the menu it
        // can also be an icon or a separator, even near a corner.
        let top = y - self.bounds.y;
        let bottom = self.bounds.height - top;
        let (distance, rim) = if top < bottom {
            (top, &self.top)
        } else {
            (bottom, &self.bottom)
        };
        distance < REGION_CELL
            && (!is_foreground(rim.inside, colour)
                || (distance <= 1.0 && !is_foreground(rim.edge, colour)))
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
fn median(side: &Inked, bounds: Bounds) -> Result<Lab, Unmeasured> {
    let colours = side.shown(bounds)?;
    let mut channels = std::array::from_fn(|_| Vec::with_capacity(colours.len()));
    for rgb in colours {
        for (channel, value) in channels.iter_mut().zip(rgb) {
            channel.push(value);
        }
    }
    Ok(Lab::of(channels.map(|mut values| {
        let middle = values.len() / 2;
        *values.select_nth_unstable(middle).1
    })))
}

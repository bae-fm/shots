//! Glass menus that the app draws itself. The board's menu role gives
//! the bounds, while the shot lists the buttons without a system menu.
//! Where both pictures show the same tint and rim, compare the foreground
//! without comparing the colours the glass picks up from behind it.

use super::colour::{Lab, Rgb, delta_e, is_foreground};
use super::ink::{Inked, Unmeasured, inked};
use super::{DELTA_E_TOLERANCE, PictureSide, REGION_CELL, Side};
use crate::shots::{Bounds, Cover};

#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub(crate) struct UnreadGlass {
    picture: PictureSide,
    sample: Bounds,
    reason: Unmeasured,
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
        format!(
            "The checker compared the glass menu as a picture because the {width:.1} by \
             {height:.1} pt {picture} sample at ({x:.1}, {y:.1}) {}.",
            self.reason
        )
    }
}

pub(super) struct Menu {
    bounds: Bounds,
    board: Face,
    shot: Face,
}

impl Menu {
    pub(super) fn matching(
        board: &Side,
        shot: &Side,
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
            .filter(|e| e.native == "menu" && e.parent.is_none() && e.cover == Cover::Clear)
            .map(|e| e.bounds)
            .filter(|bounds| !system.iter().any(|area| bounds.middle_within(*area)))
            .filter_map(|bounds| {
                let pair = Face::read(&pictures.0, bounds, PictureSide::Board).and_then(|board| {
                    Face::read(&pictures.1, bounds, PictureSide::Shot).map(|shot| (board, shot))
                });
                match pair {
                    Ok((board, shot)) => board.matches(&shot).then_some(Self {
                        bounds,
                        board,
                        shot,
                    }),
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
        self.bounds.contains(here.0, here.1)
            && self.bounds.contains(there.0, there.1)
            && self.board.background(self.bounds, here, colours.0)
            && self.shot.background(self.bounds, there, colours.1)
    }
}

struct Face {
    tint: Lab,
    top: Rim,
    bottom: Rim,
}

impl Face {
    fn read(side: &Inked, bounds: Bounds, picture: PictureSide) -> Result<Self, UnreadGlass> {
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
            })
        };
        let rim = |y, inset| -> Result<Rim, UnreadGlass> {
            Ok(Rim {
                edge: sample(strip(y))?,
                inside: sample(strip(y + inset))?,
            })
        };
        Ok(Self {
            tint: sample(bounds)?,
            top: rim(bounds.y, 3.0)?,
            bottom: rim(bounds.y + bounds.height - 1.0, -3.0)?,
        })
    }

    fn matches(&self, other: &Self) -> bool {
        delta_e(self.tint, other.tint) <= DELTA_E_TOLERANCE
            && self.top.matches(&other.top)
            && self.bottom.matches(&other.bottom)
    }

    fn background(&self, bounds: Bounds, (_, y): (f64, f64), colour: Rgb) -> bool {
        if !is_foreground(self.tint, colour) {
            return true;
        }
        // Rim colour identifies the straight edge here. Inside the menu it
        // can also be an icon or a separator, even near a corner.
        let top = y - bounds.y;
        let bottom = bounds.height - top;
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
    fn matches(&self, other: &Self) -> bool {
        let first = delta_e(self.edge, self.inside);
        let second = delta_e(other.edge, other.inside);
        self.edge.l > self.inside.l
            && other.edge.l > other.inside.l
            && first > DELTA_E_TOLERANCE
            && second > DELTA_E_TOLERANCE
            && (first - second).abs() <= DELTA_E_TOLERANCE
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

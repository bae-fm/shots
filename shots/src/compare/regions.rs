//! Regions: what the text checks do not compare (icons, dividers, images and
//! what a control draws inside its box), compared as pictures. A grid over the
//! aligned pictures outside the boxes of the texts those checks compare; a
//! cell whose mean difference passes the tolerance is marked, and neighbouring
//! marked cells merge into rectangles.

use super::Mask;
use super::colour::{Lab, Rgb, delta_e};
use super::components::components;
use super::geometry::Move;
use super::ink::{Rect, hidden_elements};
use super::{DELTA_E_TOLERANCE, INK_TOLERANCE, PictureSide, REGION_CELL, Side, past_tolerance};
use drawing::element_list::Bounds;
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::HashMap;

/// Two pictures are alike when no pixel is more than this many levels (a
/// channel's level is 0 to 255) outside the range of the other picture's
/// pixels near it, and those distances average [`RESIDUAL_LEVELS`] or fewer:
/// ink in the same places on both sides, differing by the antialiasing of its
/// edges or a colour rounded by a level, which neither the board nor the app
/// can change. Against the board, a pixel's neighbourhood reaches one point
/// (`Placed::difference`), since two renderers smooth the same glyphs and
/// shapes up to a point apart; between two shots of the app, it reaches one
/// pixel (`apart`).
pub(super) const EDGE_LEVELS: u8 = 48;
/// The mean difference, in levels, of a region that is alike.
pub(super) const RESIDUAL_LEVELS: f64 = 2.0;
/// How far, in points, content may be from where the before run's shot drew it
/// and still count as the same content, moved.
pub(super) const SHIFT_POINTS: f64 = 4.0;

/// A marked area of the board's frame, in points.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Region {
    pub(crate) bounds: Bounds,
    /// The area of the shot's frame that the comparison read for it.
    pub(crate) shot: Bounds,
    /// The move of a group of elements at which the shot draws what the
    /// board draws in the area, when the area differs only by that move: the
    /// shot moved content that no element of the board names, such as a
    /// picture beside the texts that moved with it.
    pub(crate) moved: Option<(f64, f64)>,
    /// The greatest mean difference of a cell in it.
    pub(crate) delta: f64,
    /// The grid cells (columns and rows) that make it up, which are not
    /// every cell of its bounds.
    pub(crate) cells: Vec<(usize, usize)>,
}

/// Whether `bounds` meets the cell at (`x`, `y`).
fn meets(bounds: Bounds, x: f64, y: f64) -> bool {
    bounds.x < x + REGION_CELL
        && bounds.x + bounds.width > x
        && bounds.y < y + REGION_CELL
        && bounds.y + bounds.height > y
}

/// Where the shot draws each point of the board's frame.
#[derive(Clone, Copy)]
pub(crate) enum Placement<'a> {
    /// As the matched elements moved ([`Measured`]).
    Measured(&'a Measured),
    /// Every point moved by the one move.
    Uniform((f64, f64)),
}

impl Placement<'_> {
    /// The move at the point (`x`, `y`) of the board's frame.
    fn at(self, point: (f64, f64)) -> (f64, f64) {
        match self {
            Self::Measured(measured) => measured.at(point),
            Self::Uniform(by) => by,
        }
    }

    /// The shot's place of the point (`x`, `y`) of the board's frame.
    fn shot_point(self, (x, y): (f64, f64)) -> (f64, f64) {
        let by = self.at((x, y));
        (x + by.0, y + by.1)
    }
}

/// The placement that the matched elements' moves give: each point of the
/// board's frame moved as the innermost matched element that draws there on
/// either side moved past the tolerance, and in place where none does. Each
/// side's frame is its picture, so content that moved with its element is
/// compared where the shot draws it, and content that stayed is compared where
/// it is, whichever there is more of.
pub(crate) struct Measured {
    columns: usize,
    rows: usize,
    /// The move at each point of the grid, row by row: the cell of a point
    /// of the board's frame is the whole point it lies in. A point past the
    /// grid is in place.
    at: Vec<(f64, f64)>,
    /// The move of each matched element of the shot, by its index in the
    /// shot's list.
    shot: Vec<(usize, (f64, f64))>,
    /// The moves of the groups of elements that moved, as measured: the
    /// pairs whose shifts round to one half point are a group, which moved by
    /// the shift of the first of them. A group that rounds to no move is left
    /// out, and the group of most pairs comes first.
    groups: Vec<(f64, f64)>,
}

/// The moves of the groups of elements that moved (`Measured::groups`).
fn groups(moves: &[Move]) -> Vec<(f64, f64)> {
    let half_points = |(dx, dy): (f64, f64)| ((dx * 2.0).round(), (dy * 2.0).round());
    let mut groups: Vec<((f64, f64), usize)> = Vec::new();
    for shift in moves.iter().filter_map(|m| m.shift) {
        if half_points(shift) == (0.0, 0.0) {
            continue;
        }
        match groups
            .iter_mut()
            .find(|(first, _)| half_points(*first) == half_points(shift))
        {
            Some((_, count)) => *count += 1,
            None => groups.push((shift, 1)),
        }
    }
    groups.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
    groups.into_iter().map(|(shift, _)| shift).collect()
}

impl Measured {
    /// The placement of the board's frame by the <moves> of its pairs. An
    /// element's box on the board takes what it drew there, and its box in the
    /// shot takes what it now covers; where boxes overlap, the smaller one,
    /// the element inside the other, decides.
    pub(crate) fn of(board: &Side, moves: &[Move]) -> Self {
        let columns = (f64::from(board.picture.width) / board.scale).ceil() as usize;
        let rows = (f64::from(board.picture.height) / board.scale).ceil() as usize;
        let mut at = vec![(0.0, 0.0); columns * rows];
        let mut boxes: Vec<(Bounds, (f64, f64))> = moves
            .iter()
            .flat_map(|m| [(m.board, m.by), (m.shot, m.by)])
            .collect();
        boxes.sort_by(|(a, _), (b, _)| (b.width * b.height).total_cmp(&(a.width * a.height)));
        // The whole points whose middles lie in <start> to <start> + <length>,
        // up to <count>.
        let span = |start: f64, length: f64, count: usize| {
            let first = (start - 0.5).ceil().max(0.0) as usize;
            let past = ((start + length - 0.5).ceil().max(0.0) as usize).min(count);
            first..past.max(first)
        };
        for (bounds, by) in boxes {
            for row in span(bounds.y, bounds.height, rows) {
                for column in span(bounds.x, bounds.width, columns) {
                    at[row * columns + column] = by;
                }
            }
        }
        Self {
            columns,
            rows,
            at,
            shot: moves.iter().map(|m| (m.shot_index, m.by)).collect(),
            groups: groups(moves),
        }
    }

    /// The move at the point (`x`, `y`) of the board's frame.
    fn at(&self, (x, y): (f64, f64)) -> (f64, f64) {
        if x < 0.0 || y < 0.0 {
            return (0.0, 0.0);
        }
        let (column, row) = (x as usize, y as usize);
        if column >= self.columns || row >= self.rows {
            return (0.0, 0.0);
        }
        self.at[row * self.columns + column]
    }

    /// The move of the shot's element <index>: none for one with no pair.
    fn of_shot(&self, index: usize) -> (f64, f64) {
        self.shot
            .iter()
            .find(|(at, _)| *at == index)
            .map_or((0.0, 0.0), |(_, by)| *by)
    }
}

/// The pixels of the two pictures at the point `point` of the board's frame,
/// as (column, row) of each picture: none where the mask leaves the point
/// out. The shot draws the point where `placement` puts it.
fn pixels_at(
    board: &Side,
    shot: &Side,
    placement: Placement,
    mask: &Mask,
    point: (f64, f64),
) -> Option<[(i64, i64); 2]> {
    let there = placement.shot_point(point);
    if board
        .animated
        .iter()
        .chain(shot.animated)
        .any(|area| area.contains(point.0, point.1) || area.contains(there.0, there.1))
    {
        return None;
    }
    let at =
        |scale: f64, (x, y): (f64, f64)| ((x * scale).floor() as i64, (y * scale).floor() as i64);
    let pixels = [at(board.scale, point), at(shot.scale, there)];
    if let Some(window) = &mask.window
        && (!window.compares(PictureSide::Board, board, point.0, point.1)
            || !window.compares(PictureSide::Shot, shot, there.0, there.1))
    {
        return None;
    }
    Some(pixels)
}

/// The colours of the two pictures at the pixels `pixels_at` gives, when both
/// pictures have them.
fn colours_of(board: &Side, shot: &Side, [b, s]: [(i64, i64); 2]) -> Option<(Rgb, Rgb)> {
    Some((board.pixel(b.0, b.1)?, shot.pixel(s.0, s.1)?))
}

/// Matching glass counts as equal, so the foreground of a menu
/// contributes as much to a cell's mean as it would on a solid fill.
fn glass_at(menus: &[super::glass::Menu], pixels: [(i64, i64); 2]) -> bool {
    menus.iter().any(|menu| menu.background(pixels))
}

/// How far each channel of `colour` lies outside the range of that channel
/// over the pixels within <reach> pixels of (`x`, `y`) in <side>'s picture,
/// leaving out positions past its edge and in its stand-ins ([`Side::pixel`]).
fn outside_neighbourhood(side: &Side, at: (i64, i64), reach: i64, colour: Rgb) -> [u8; 3] {
    let nearest = nearest_in_neighbourhood(side, at, reach, colour);
    std::array::from_fn(|channel| colour[channel].abs_diff(nearest[channel]))
}

/// `colour` with each channel brought inside the range of that channel over
/// the pixels within <reach> pixels of (`x`, `y`) in <side>'s picture, leaving
/// out positions past its edge and in its stand-ins: the nearest colour that
/// the neighbourhood's channels hold.
fn nearest_in_neighbourhood(side: &Side, (x, y): (i64, i64), reach: i64, colour: Rgb) -> Rgb {
    let mut low = [u8::MAX; 3];
    let mut high = [u8::MIN; 3];
    for ny in y - reach..=y + reach {
        for nx in x - reach..=x + reach {
            if let Some(near) = side.pixel(nx, ny) {
                for channel in 0..3 {
                    low[channel] = low[channel].min(near[channel]);
                    high[channel] = high[channel].max(near[channel]);
                }
            }
        }
    }
    std::array::from_fn(|channel| {
        if low[channel] > high[channel] {
            colour[channel]
        } else {
            colour[channel].clamp(low[channel], high[channel])
        }
    })
}

/// How far the colours <a> of the board's pixel <at> and <b> of the shot's
/// pixel <there> lie from what the other picture draws within the drawn-edge
/// tolerance ([`INK_TOLERANCE`]) of its own: the larger difference of each
/// colour from the nearest colour that the other's neighbourhood holds
/// ([`nearest_in_neighbourhood`]). An edge that two renderers set within the
/// tolerance of each other, as the element checks allow, differs by none of
/// it.
fn unheld(board: &Side, shot: &Side, [at, there]: [(i64, i64); 2], (a, b): (Rgb, Rgb)) -> f64 {
    let from = |colour: Rgb, other: &Side, near: (i64, i64)| {
        let reach = (INK_TOLERANCE * other.scale).round() as i64;
        delta_e(
            Lab::of(colour),
            Lab::of(nearest_in_neighbourhood(other, near, reach, colour)),
        )
    };
    from(a, shot, there).max(from(b, board, at))
}

/// The points along one side of a cell.
const CELL_STEPS: usize = REGION_CELL as usize;

/// One row or column of a cell's points: the sum of their differences, how
/// many the pictures draw, and how many of those differ past the tolerance.
#[derive(Debug, Clone, Copy, Default)]
struct Line {
    sum: f64,
    points: u32,
    differing: u32,
}

/// The rows and columns of a cell's points, with each point's difference, for
/// finding a line in the cell.
#[derive(Default)]
struct CellLines {
    rows: [Line; CELL_STEPS],
    columns: [Line; CELL_STEPS],
    total: f64,
    count: u32,
}

impl CellLines {
    /// How far the mean difference along any one row or column of the cell's
    /// points that the pictures draw at least half of, and that differs past
    /// the tolerance at three of each four of those points, passes the mean
    /// over the cell's other points.
    fn excess(&self) -> f64 {
        self.rows
            .iter()
            .chain(&self.columns)
            .filter(|line| {
                line.points as usize * 2 >= CELL_STEPS && line.differing * 4 >= line.points * 3
            })
            .map(|line| {
                let rest = self.count - line.points;
                let rest_mean = if rest == 0 {
                    0.0
                } else {
                    (self.total - line.sum) / f64::from(rest)
                };
                line.sum / f64::from(line.points) - rest_mean
            })
            .fold(0.0, f64::max)
    }

    /// Whether the cell has a line that counts: one that stands out from the
    /// rest of the cell past the tolerance.
    fn counts(&self) -> bool {
        self.excess() > DELTA_E_TOLERANCE
    }
}

/// The lines of the cell (column and row of the grid), sampled every point:
/// <difference> gives the difference at a point of the board's frame, none
/// where the point is not compared. In a window, the frame's outermost row
/// and column of points make no line: the system draws the window's rim
/// there.
fn cell_lines(
    board: &Side,
    mask: &Mask,
    (column, row): (usize, usize),
    mut difference: impl FnMut((f64, f64)) -> Option<f64>,
) -> CellLines {
    let (x, y) = (column as f64 * REGION_CELL, row as f64 * REGION_CELL);
    let (last_column, last_row) = (
        f64::from(board.picture.width) / board.scale - 1.0,
        f64::from(board.picture.height) / board.scale - 1.0,
    );
    let rim = |at: f64, last: f64| mask.window.is_some() && (at < 1.0 || at >= last);
    let mut lines = CellLines::default();
    for dy in 0..CELL_STEPS {
        for dx in 0..CELL_STEPS {
            let point = (x + dx as f64 + 0.5, y + dy as f64 + 0.5);
            let Some(value) = difference(point) else {
                continue;
            };
            lines.total += value;
            lines.count += 1;
            let (at_x, at_y) = (x + dx as f64, y + dy as f64);
            let along = [
                (!rim(at_y, last_row)).then_some(&mut lines.rows[dy]),
                (!rim(at_x, last_column)).then_some(&mut lines.columns[dx]),
            ];
            for line in along.into_iter().flatten() {
                line.sum += value;
                line.points += 1;
                line.differing += u32::from(value > DELTA_E_TOLERANCE);
            }
        }
    }
    lines
}

/// How much the two pictures differ over the cell (column and row of the
/// grid), sampled every point; the shot draws each point where `placed` puts
/// it. It is the larger of the mean difference over the cell and how far a
/// line stands out in it ([`CellLines::excess`]): a line 1 pt thick, such as
/// a divider or a border in another colour, covers a sixteenth of the cell,
/// and its difference would vanish in the cell's mean. A row or column reads
/// each point's difference from what the other picture draws within the
/// drawn-edge tolerance of it ([`unheld`]), so an edge that two renderers set
/// that close makes no line, and a row of a picture that they scale differs
/// at scattered points and about as much as the rows around it, so it stands
/// out from none.
fn cell_delta(board: &Side, placed: &Placed, cell: (usize, usize)) -> Option<f64> {
    let (mut total, mut count) = (0.0, 0_u32);
    let lines = cell_lines(board, placed.mask, cell, |point| {
        let (delta, unheld) = placed.point_difference(board, point)?;
        total += delta;
        count += 1;
        Some(unheld)
    });
    (count > 0).then(|| (total / f64::from(count)).max(lines.excess()))
}

/// Whether the pictures of the cell differ by a line that counts.
fn differs_by_line(board: &Side, placed: &Placed, cell: (usize, usize)) -> bool {
    cell_lines(board, placed.mask, cell, |point| {
        placed
            .point_difference(board, point)
            .map(|(_, unheld)| unheld)
    })
    .counts()
}

/// How two pictures differ at a pixel of each, in each channel: the larger of
/// how far one's value lies outside the other's range within one pixel of its
/// pixel, either way round. None where a picture has no such pixel
/// ([`Side::pixel`]).
fn apart(
    (first, at): (&Side, (i64, i64)),
    (second, there): (&Side, (i64, i64)),
) -> Option<[u8; 3]> {
    let a = first.pixel(at.0, at.1)?;
    let b = second.pixel(there.0, there.1)?;
    Some(apart_within((first, at, 1), (second, there, 1), (a, b)))
}

/// `apart`, with each picture's neighbourhood reaching its own number of
/// pixels from its pixel.
fn apart_within(
    (first, at, first_reach): (&Side, (i64, i64), i64),
    (second, there, second_reach): (&Side, (i64, i64), i64),
    (a, b): (Rgb, Rgb),
) -> [u8; 3] {
    let first_outside = outside_neighbourhood(second, there, second_reach, a);
    let second_outside = outside_neighbourhood(first, at, first_reach, b);
    std::array::from_fn(|channel| first_outside[channel].max(second_outside[channel]))
}

/// A block of a marked picture, in the board's frame.
#[derive(PartialEq, Eq, Hash)]
struct PictureBlock {
    picture: usize,
    left: i64,
    top: i64,
}

/// A shot placed against the board: `placement` says where it draws each
/// point of the board's frame, and `mask` leaves out what the checker measures separately.
pub(super) struct Placed<'a> {
    pub(super) shot: &'a Side<'a>,
    pub(super) placement: Placement<'a>,
    pub(super) mask: &'a Mask,
    // The averages of each 4 pt block within each marked picture.
    pictures: RefCell<HashMap<PictureBlock, (Rgb, Rgb)>>,
}

/// A pixel of one shot, and the pixels of another that say what changed there:
/// where the other draws the same point of the board's frame, where content
/// that moved with its element is, and at the same place of its picture, where
/// content that did not move is.
struct Counterparts {
    here: (i64, i64),
    there: [Option<(i64, i64)>; 2],
}

/// The cells of a region, and those of them where the shot adds or removes a
/// line (`adds_line`).
#[derive(Clone, Copy)]
struct Marked<'a> {
    cells: &'a [(usize, usize)],
    lines: &'a [(usize, usize)],
}

/// A scroll view of both shots: the box each shows its content in.
#[derive(Debug, Clone, Copy)]
pub(super) struct ScrollView {
    pub(super) now: Bounds,
    pub(super) base: Bounds,
}

/// The area that the boxes <a> and <b> share.
pub(crate) fn shared_area(a: &Bounds, b: &Bounds) -> f64 {
    a.inside(*b).map_or(0.0, |both| both.width * both.height)
}

/// The scroll views of a shot, whose boxes are <now>, each with the box of the
/// before shot's, among <base>, that shares the most of it. One that shares
/// none of any is not the before shot's.
pub(super) fn scroll_views(now: &[Bounds], base: &[Bounds]) -> Vec<ScrollView> {
    now.iter()
        .filter_map(|now| {
            let base = base
                .iter()
                .filter(|base| shared_area(now, base) > 0.0)
                .max_by(|a, b| shared_area(now, a).total_cmp(&shared_area(now, b)))?;
            Some(ScrollView {
                now: *now,
                base: *base,
            })
        })
        .collect()
}

/// The width and height of a block compared inside a marked picture.
const PICTURE_BLOCK: i64 = 4;

/// How deep, in points, the edge of a marked picture is, where a border or the
/// page beside a picture at another place shows as a line.
const PICTURE_EDGE: f64 = 1.0;

#[derive(Default)]
struct AverageColour {
    sum: [u32; 3],
    count: u32,
}

impl AverageColour {
    fn add(&mut self, rgb: Rgb) {
        for (total, channel) in self.sum.iter_mut().zip(rgb) {
            *total += u32::from(channel);
        }
        self.count += 1;
    }

    fn colour(self) -> Option<Rgb> {
        (self.count != 0).then(|| {
            self.sum
                .map(|total| ((total + self.count / 2) / self.count) as u8)
        })
    }
}

/// The pixels within the point's square, averaged at the picture's own scale.
fn point_colour(side: &Side, (x, y): (f64, f64)) -> Option<Rgb> {
    let bounds = Bounds {
        x: x - 0.5,
        y: y - 0.5,
        width: 1.0,
        height: 1.0,
    };
    let rect = Rect::of(side.picture, side.scale, bounds);
    let mut average = AverageColour::default();
    for y in rect.top..rect.bottom {
        for x in rect.left..rect.right {
            if let Some(rgb) = side.pixel(x, y) {
                average.add(rgb);
            }
        }
    }
    average.colour()
}

/// The way from <at>, a place along one axis, to the inside of a picture's box,
/// which starts at <start> and is <length> long there: 1 or -1 on the box's
/// edge ([`PICTURE_EDGE`]) or before it, and 0 inside.
fn inward(start: f64, length: f64, at: f64) -> f64 {
    if at < start + PICTURE_EDGE {
        1.0
    } else if at >= start + length - PICTURE_EDGE {
        -1.0
    } else {
        0.0
    }
}

impl<'a> Placed<'a> {
    pub(super) fn new(shot: &'a Side<'a>, placement: Placement<'a>, mask: &'a Mask) -> Self {
        Self {
            shot,
            placement,
            mask,
            pictures: RefCell::default(),
        }
    }

    /// The two averages for the point's 4 pt block inside one picture box.
    /// Both frames must show a point inside that box's edge ([`PICTURE_EDGE`]).
    fn picture_colours(&self, board: &Side, point: (f64, f64)) -> Option<(Rgb, Rgb)> {
        let there = self.placement.shot_point(point);
        let interior = |area: &Bounds, (x, y): (f64, f64)| {
            inward(area.x, area.width, x) == 0.0 && inward(area.y, area.height, y) == 0.0
        };
        let (index, area) = board
            .pictures
            .iter()
            .enumerate()
            .find(|(_, area)| interior(area, point) && interior(area, there))?;
        let start = |at: f64| (at.floor() as i64).div_euclid(PICTURE_BLOCK) * PICTURE_BLOCK;
        let (left, top) = (start(point.0), start(point.1));
        let key = PictureBlock {
            picture: index,
            left,
            top,
        };
        if let Some(colours) = self.pictures.borrow().get(&key) {
            return Some(*colours);
        }
        let mut board_average = AverageColour::default();
        let mut shot_average = AverageColour::default();
        for y in top..top + PICTURE_BLOCK {
            for x in left..left + PICTURE_BLOCK {
                let here = (x as f64 + 0.5, y as f64 + 0.5);
                let there = self.placement.shot_point(here);
                if !interior(area, here)
                    || !interior(area, there)
                    || pixels_at(board, self.shot, self.placement, self.mask, here).is_none()
                {
                    continue;
                }
                if let (Some(a), Some(b)) =
                    (point_colour(board, here), point_colour(self.shot, there))
                {
                    board_average.add(a);
                    shot_average.add(b);
                }
            }
        }
        let colours = (board_average.colour()?, shot_average.colour()?);
        self.pictures.borrow_mut().insert(key, colours);
        Some(colours)
    }

    /// How far apart the two pictures' average colours are at the point on a
    /// marked picture's edge, over the edge and as deep again inside it, and
    /// [`PICTURE_BLOCK`] along it. Two filters that scale one picture move its
    /// detail by up to a point, which leaves this average as it is, while a line
    /// that one side draws there alone changes it. None where the box of no
    /// marked picture holds the point in both frames.
    fn edge_difference(&self, board: &Side, point: (f64, f64)) -> Option<f64> {
        let held = |area: &Bounds, here: (f64, f64)| {
            let there = self.placement.shot_point(here);
            area.contains(here.0, here.1) && area.contains(there.0, there.1)
        };
        let area = board.pictures.iter().find(|area| held(area, point))?;
        let along = |at: f64| {
            let start = (at.floor() as i64).div_euclid(PICTURE_BLOCK) * PICTURE_BLOCK;
            (start..start + PICTURE_BLOCK).map(|step| step as f64 + 0.5)
        };
        let (x, y) = point;
        let across = inward(area.x, area.width, x);
        let strip: Vec<(f64, f64)> = if across == 0.0 {
            let deeper = y + inward(area.y, area.height, y) * PICTURE_EDGE;
            along(x).flat_map(|x| [(x, y), (x, deeper)]).collect()
        } else {
            let deeper = x + across * PICTURE_EDGE;
            along(y).flat_map(|y| [(x, y), (deeper, y)]).collect()
        };
        let mut board_average = AverageColour::default();
        let mut shot_average = AverageColour::default();
        for here in strip {
            if held(area, here)
                && pixels_at(board, self.shot, self.placement, self.mask, here).is_some()
                && let (Some(a), Some(b)) = (
                    point_colour(board, here),
                    point_colour(self.shot, self.placement.shot_point(here)),
                )
            {
                board_average.add(a);
                shot_average.add(b);
            }
        }
        Some(delta_e(
            Lab::of(board_average.colour()?),
            Lab::of(shot_average.colour()?),
        ))
    }

    /// The colour difference of the two pictures at the point of the board's
    /// frame, and how much of it the other picture does not draw within the
    /// drawn-edge tolerance ([`unheld`]). On a marked picture's edge, the second
    /// is at most what the averages there differ by ([`Self::edge_difference`]).
    /// None where the comparison reads no pixel.
    fn point_difference(&self, board: &Side, point: (f64, f64)) -> Option<(f64, f64)> {
        let pixels = pixels_at(board, self.shot, self.placement, self.mask, point)?;
        let colours = colours_of(board, self.shot, pixels)?;
        let averaged = self.picture_colours(board, point);
        let delta = if glass_at(&self.mask.glass, pixels) {
            0.0
        } else {
            let (a, b) = averaged.unwrap_or(colours);
            delta_e(Lab::of(a), Lab::of(b))
        };
        let unheld = if delta == 0.0 || averaged.is_some() {
            0.0
        } else {
            let unheld = unheld(board, self.shot, pixels, colours);
            match self.edge_difference(board, point) {
                Some(averaged) if unheld > 0.0 => unheld.min(averaged),
                _ => unheld,
            }
        };
        Some((delta, unheld))
    }

    /// How the pictures differ at the point of the board's frame, in each
    /// channel: the larger of how far the board's value lies outside the
    /// shot's range within one point of the pixel it maps to, and how far the
    /// shot's value lies outside the board's range within one point of the
    /// board's pixel. None where the comparison reads no pixel.
    fn difference(&self, board: &Side, point: (f64, f64)) -> Option<[u8; 3]> {
        let pixels = pixels_at(board, self.shot, self.placement, self.mask, point)?;
        let colours = colours_of(board, self.shot, pixels)?;
        if glass_at(&self.mask.glass, pixels) {
            return Some([0; 3]);
        }
        if let Some((a, b)) = self.picture_colours(board, point) {
            return Some(std::array::from_fn(|channel| {
                a[channel].abs_diff(b[channel])
            }));
        }
        let [board_pixel, shot_pixel] = pixels;
        Some(apart_within(
            (board, board_pixel, one_point(board)),
            (self.shot, shot_pixel, one_point(self.shot)),
            colours,
        ))
    }

    /// How this shot differs from <other> at the point of the board's frame,
    /// as `difference` measures two pictures. Each channel takes the smaller
    /// of the readings of <other> (`counterparts`).
    fn change(&self, other: &Placed, board: &Side, point: (f64, f64)) -> Option<[u8; 3]> {
        let Counterparts { here, there } = self.counterparts(other, board, point)?;
        there
            .into_iter()
            .flatten()
            .filter_map(|there| apart((self.shot, here), (other.shot, there)))
            .reduce(|a, b| std::array::from_fn(|channel| a[channel].min(b[channel])))
    }

    /// The pixels that say how this shot differs from <other> at the point of
    /// the board's frame.
    fn counterparts(
        &self,
        other: &Placed,
        board: &Side,
        point: (f64, f64),
    ) -> Option<Counterparts> {
        let [_, here] = pixels_at(board, self.shot, self.placement, self.mask, point)?;
        let there = [other.placement, self.placement].map(|placement| {
            let [_, there] = pixels_at(board, other.shot, placement, other.mask, point)?;
            Some(there)
        });
        Some(Counterparts { here, there })
    }
}

/// The pixels of <side>'s picture in one point, at least one.
pub(super) fn one_point(side: &Side) -> i64 {
    (side.scale.round() as i64).max(1)
}

/// The middle of every pixel of the board's picture in the cells (columns and
/// rows of the grid), as points of the board's frame.
fn points<'a>(board: &Side, cells: &'a [(usize, usize)]) -> impl Iterator<Item = (f64, f64)> + 'a {
    let scale = board.scale;
    let steps = (REGION_CELL * scale) as i64;
    cells.iter().flat_map(move |&(column, row)| {
        let left = (column as f64 * REGION_CELL * scale).floor() as i64;
        let top = (row as f64 * REGION_CELL * scale).floor() as i64;
        (0..steps).flat_map(move |dy| {
            (0..steps).map(move |dx| {
                (
                    ((left + dx) as f64 + 0.5) / scale,
                    ((top + dy) as f64 + 0.5) / scale,
                )
            })
        })
    })
}

fn mean(difference: [u8; 3]) -> f64 {
    difference.iter().map(|&d| f64::from(d)).sum::<f64>() / 3.0
}

/// Whether a pixel's difference is more than two edges one pixel apart give.
fn past(difference: [u8; 3]) -> bool {
    difference.iter().any(|&d| d > EDGE_LEVELS)
}

/// Whether <differences>, one for each pixel compared, are only a residual:
/// none is `past`, and they average [`RESIDUAL_LEVELS`] or fewer.
fn alike(mut differences: impl Iterator<Item = [u8; 3]>) -> bool {
    let (mut levels, mut count) = (0.0, 0_u32);
    differences.all(|difference| {
        levels += mean(difference);
        count += 1;
        !past(difference)
    }) && count > 0
        && levels / f64::from(count) <= RESIDUAL_LEVELS
}

/// Whether the pictures of the cells differ only by a residual: every pixel
/// of the board's picture in them is [`alike`] (`Placed::difference`), and no
/// cell has a line that counts (`differs_by_line`), which covers too little of
/// its cell to show in the mean.
fn residual(board: &Side, shot: &Placed, cells: &[(usize, usize)]) -> bool {
    alike(points(board, cells).filter_map(|point| shot.difference(board, point)))
        && !cells.iter().any(|&cell| differs_by_line(board, shot, cell))
}

/// Whether the shot <now> differs from the board in the cells where the shot
/// <base> did not, by more than a residual. What a pixel adds is how much
/// farther from the board <now> is than <base>, and no more than the two
/// shots differ there: where the shot stayed the same, within the one pixel
/// that `apart` allows, nothing is new. The cells differ more when a pixel is
/// more than [`EDGE_LEVELS`] from the board where the base's was within them
/// and the shot changed by more than them, or when what the pixels add passes
/// [`RESIDUAL_LEVELS`] on average. Where the base's shot gives no pixel, all
/// of <now>'s difference is new. Cells that differ more in these terms do not
/// when their content only moved (`only_moved`). A pixel at a place of the
/// window where the base's shot has the system's material, whose boxes are
/// <base_materials>, was never compared there, so what <now> shows is seen for
/// the first time and adds nothing. A cell also differs more when what the
/// pixels add draws a line that counts (`adds_line`): a line the branch adds
/// or removes is new, though its levels are too few to show otherwise.
pub(super) fn differs_more(
    board: &Side,
    now: &Placed,
    base: &Placed,
    scroll_views: &[ScrollView],
    base_materials: &[Bounds],
    cells: &[(usize, usize)],
) -> bool {
    let lines: Vec<(usize, usize)> = cells
        .iter()
        .copied()
        .filter(|&cell| {
            adds_line(board, now, base, base_materials, cell, |point, here| {
                now.counterparts(base, board, point)
                    .into_iter()
                    .flat_map(|counterparts| counterparts.there)
                    .flatten()
                    .filter_map(|there| between(now, base, here, there))
                    .reduce(f64::min)
                    // The base's shot draws nothing there.
                    .unwrap_or(f64::MAX)
            })
        })
        .collect();
    (!lines.is_empty() || differs_more_in_place(board, now, base, base_materials, cells))
        && !only_moved(
            board,
            now,
            base,
            scroll_views,
            base_materials,
            Marked {
                cells,
                lines: &lines,
            },
        )
}

/// Whether the place <at> of the board's frame is one where the base's shot has
/// the system's material, whose boxes are <base_materials>.
fn was_material(now: &Placed, base_materials: &[Bounds], at: (f64, f64)) -> bool {
    let (x, y) = now.placement.shot_point(at);
    base_materials.iter().any(|area| area.contains(x, y))
}

/// The difference of the pixel <here> of the shot <now> and the pixel <there>
/// of the shot <base> that neither draws within the drawn-edge tolerance
/// ([`unheld`]). None where a picture has no such pixel.
fn between(now: &Placed, base: &Placed, here: (i64, i64), there: (i64, i64)) -> Option<f64> {
    let colours = colours_of(now.shot, base.shot, [here, there])?;
    Some(unheld(now.shot, base.shot, [here, there], colours))
}

/// Whether the cell has a line that counts among what the points of the shot
/// <now> add to what the shot <base> drew. A point adds how much farther from
/// the board <now> is there than <base> was, and no more than the two shots
/// differ there, which <differ> gives from the point of the board's frame and
/// the pixel of <now> there. Nothing is added where the base's shot had the
/// system's material.
fn adds_line(
    board: &Side,
    now: &Placed,
    base: &Placed,
    base_materials: &[Bounds],
    cell: (usize, usize),
    differ: impl Fn((f64, f64), (i64, i64)) -> f64,
) -> bool {
    cell_lines(board, now.mask, cell, |point| {
        let (_, unheld) = now.point_difference(board, point)?;
        if unheld == 0.0 || was_material(now, base_materials, point) {
            return Some(0.0);
        }
        let had = base
            .point_difference(board, point)
            .map_or(0.0, |(_, unheld)| unheld);
        let farther = (unheld - had).max(0.0);
        if farther == 0.0 {
            return Some(0.0);
        }
        let [_, here] = pixels_at(board, now.shot, now.placement, now.mask, point)?;
        Some(farther.min(differ(point, here)))
    })
    .counts()
}

/// Whether the shots <now> and <base> draw the area <at> of the window alike
/// ([`alike`]), each read at the same place of its picture.
pub(super) fn drawn_alike(now: &Side, base: &Side, at: Bounds) -> bool {
    let span = |from: f64, length: f64| {
        (from * now.scale).floor() as i64..((from + length) * now.scale).ceil() as i64
    };
    alike(span(at.y, at.height).flat_map(|y| {
        span(at.x, at.width).filter_map(move |x| apart((now, (x, y)), (base, (x, y))))
    }))
}

/// Whether the cells of the shot <now> hold what the shot <base> drew up to
/// [`SHIFT_POINTS`] away, and are no farther from the board than that content
/// was where <base> drew it. Some one shift, across or down by whole pixels,
/// gives every pixel of the cells: each is the base's pixel at its own place,
/// which content that did not move has, or else at that shift, and those
/// distances are a residual ([`alike`]). A pixel the move brought into view
/// takes no part: one that did not stay, in a scroll view of <scroll_views>,
/// whose place at the shift is past that scroll view's box in the base's shot,
/// where the base could draw none of the content.
/// That holds only when some pixel of the cells shows the content moved by the
/// shift. The shift must also account for each line the shot adds or removes
/// in the cells (`adds_line`): the shot draws there what the base
/// drew at the same place or at the shift, and what the base drew there the
/// shot draws at the same place or at the shift.
fn only_moved(
    board: &Side,
    now: &Placed,
    base: &Placed,
    scroll_views: &[ScrollView],
    base_materials: &[Bounds],
    marked: Marked,
) -> bool {
    let reach = (SHIFT_POINTS * now.shot.scale) as i64;
    (1..=reach)
        .flat_map(|by| [(0, by), (0, -by), (by, 0), (-by, 0)])
        .any(|shift| {
            moved_by(
                board,
                now,
                base,
                scroll_views,
                base_materials,
                marked,
                shift,
            )
        })
}

/// `only_moved` for the one <shift>, in pixels from a place of <now> to the
/// place where <base> drew its content.
fn moved_by(
    board: &Side,
    now: &Placed,
    base: &Placed,
    scroll_views: &[ScrollView],
    base_materials: &[Bounds],
    Marked { cells, lines }: Marked,
    (across, down): (i64, i64),
) -> bool {
    let scale = now.shot.scale;
    // How far <now> and the base's content are from the board, over the cells.
    let (mut differs, mut had, mut count) = (0.0, 0.0, 0_u32);
    // Whether a pixel shows the content moved, and whether the move brought
    // one into view.
    let (mut moved, mut revealed) = (false, false);
    let holds = |clip: &Bounds, (x, y): (i64, i64)| {
        clip.contains((x as f64 + 0.5) / scale, (y as f64 + 0.5) / scale)
    };
    // Whether a scroll view of the shot <now> shows at <here> what was past
    // the box of the base's at <there>.
    let brought_into_view = |here, there| {
        scroll_views
            .iter()
            .any(|view| holds(&view.now, here) && !holds(&view.base, there))
    };
    // Whether what the base's scroll view shows at <here> is past the box of
    // the shot's at <there>.
    let taken_out_of_view = |here, there| {
        scroll_views
            .iter()
            .any(|view| holds(&view.base, here) && !holds(&view.now, there))
    };
    let content = points(board, cells).filter_map(|point| {
        let difference = now.difference(board, point)?;
        let [_, here] = pixels_at(board, now.shot, now.placement, now.mask, point)?;
        let read = |at: (i64, i64)| {
            let change = apart((now.shot, here), (base.shot, at))?;
            Some((at, change))
        };
        let there = (here.0 + across, here.1 + down);
        let stayed = read(here);
        let did_not_stay = stayed.is_none_or(|(_, change)| past(change));
        if did_not_stay && brought_into_view(here, there) {
            revealed = true;
            return None;
        }
        // The base's pixel at the same place, unless the one at the shift is
        // nearer: a tie is content that did not move.
        let nearest = [stayed, read(there)]
            .into_iter()
            .flatten()
            .min_by(|(_, a), (_, b)| {
                (past(*a), mean(*a))
                    .partial_cmp(&(past(*b), mean(*b)))
                    .expect("means are finite")
            });
        // A pixel the base's picture has at neither place is not its content.
        let Some((from, change)) = nearest else {
            return Some([u8::MAX; 3]);
        };
        moved |= did_not_stay && from == there && !past(change);
        // The point of the board's frame where the base's shot has that
        // pixel, by the base's move at the point.
        let by = base.placement.at(point);
        let source = (
            (from.0 as f64 + 0.5) / scale - by.0,
            (from.1 as f64 + 0.5) / scale - by.1,
        );
        differs += mean(difference);
        had += base.difference(board, source).map_or(0.0, mean);
        count += 1;
        Some(change)
    });
    alike(content)
        && (moved || !revealed)
        && (differs - had) / f64::from(count) <= RESIDUAL_LEVELS
        && !lines.iter().any(|&cell| {
            adds_line(board, now, base, base_materials, cell, |_, here| {
                let from = (here.0 + across, here.1 + down);
                let to = (here.0 - across, here.1 - down);
                let stayed = between(now, base, here, here);
                let least =
                    |shifted: Option<f64>| [stayed, shifted].into_iter().flatten().reduce(f64::min);
                // What the shot draws here, the base drew here or at <from>.
                let drawn = if moved && brought_into_view(here, from) {
                    0.0
                } else {
                    least(between(now, base, here, from)).unwrap_or(f64::MAX)
                };
                // What the base drew here, the shot draws here or at <to>. A
                // base with no pixel here drew nothing to keep.
                let kept = if moved && taken_out_of_view(here, to) {
                    0.0
                } else {
                    least(between(now, base, to, here)).unwrap_or(0.0)
                };
                drawn.max(kept)
            })
        })
}

/// `differs_more` for content judged where it is.
fn differs_more_in_place(
    board: &Side,
    now: &Placed,
    base: &Placed,
    base_materials: &[Bounds],
    cells: &[(usize, usize)],
) -> bool {
    let (mut added, mut count) = (0.0, 0_u32);
    for point in points(board, cells) {
        let Some(difference) = now.difference(board, point) else {
            continue;
        };
        count += 1;
        // Most pixels match the board, and add nothing.
        if difference == [0; 3] || was_material(now, base_materials, point) {
            continue;
        }
        let had = base.difference(board, point).unwrap_or([0; 3]);
        let change = now.change(base, board, point).unwrap_or(difference);
        if past(difference) && !past(had) && past(change) {
            return true;
        }
        added += mean(std::array::from_fn(|channel| {
            difference[channel]
                .saturating_sub(had[channel])
                .min(change[channel])
        }));
    }
    count > 0 && added / f64::from(count) > RESIDUAL_LEVELS
}

/// The grid covers the board's pixels, including a partial cell at an edge.
pub(crate) fn grid((width, height): (u32, u32), scale: f64) -> (usize, usize) {
    let cells = |pixels| (f64::from(pixels) / scale / REGION_CELL).ceil() as usize;
    (cells(width), cells(height))
}

/// The regions where the pictures differ outside the compared texts and the
/// areas whose pixels say nothing of what either side draws ([`super::ink::hidden`]): the
/// areas one side's picture alone draws, the boxes of spinners and other
/// animated progress indicators, which a picture shows at one moment of their
/// turn, and the text carets. Each region has the move of a group of elements
/// that it differs by alone, when one does. An area that differs alone by a move within the
/// tolerance of a box's edge is no region, as such a move of an element is no
/// warning.
pub(super) fn regions(
    board: &Side,
    shot: &Side,
    [board_text, shot_text]: &[Vec<usize>; 2],
    placement: &Measured,
    mask: &Mask,
) -> Vec<Region> {
    let left_out: Vec<Bounds> = board_text
        .iter()
        .map(|&index| board.elements[index].bounds)
        // A shot's text that moved is left out where the shot draws it and
        // where the board draws its pair.
        .chain(shot_text.iter().flat_map(|&index| {
            let bounds = shot.elements[index].bounds;
            let (dx, dy) = placement.of_shot(index);
            [bounds, bounds.moved((-dx, -dy))]
        }))
        .chain(hidden_elements(board))
        .chain(hidden_elements(shot))
        .collect();
    let (columns, rows) = grid((board.picture.width, board.picture.height), board.scale);
    let placed = Placed::new(shot, Placement::Measured(placement), mask);
    let mut marked: Vec<Vec<Option<f64>>> = vec![vec![None; columns]; rows];
    for (row, cells) in marked.iter_mut().enumerate() {
        for (column, cell) in cells.iter_mut().enumerate() {
            let (x, y) = (column as f64 * REGION_CELL, row as f64 * REGION_CELL);
            if left_out.iter().any(|b| meets(*b, x, y)) {
                continue;
            }
            *cell = cell_delta(board, &placed, (column, row)).filter(|d| *d > DELTA_E_TOLERANCE);
        }
    }

    let alike_at = |placement: Placement, cells: &[(usize, usize)]| {
        residual(board, &Placed::new(shot, placement, mask), cells)
    };
    // A cell whose content moved with a group by no more than the tolerance
    // is no difference, as such a move of an element is no warning; another
    // difference beside it stays its own.
    let within = |(dx, dy): &(f64, f64)| past_tolerance(*dx) == 0.0 && past_tolerance(*dy) == 0.0;
    let small: Vec<Placement> = placement
        .groups
        .iter()
        .filter(|by| within(by))
        .map(|by| Placement::Uniform(*by))
        .collect();
    for (row, cells) in marked.iter_mut().enumerate() {
        for (column, cell) in cells.iter_mut().enumerate() {
            if cell.is_some() && small.iter().any(|at| alike_at(*at, &[(column, row)])) {
                *cell = None;
            }
        }
    }
    // Neighbouring marked cells (sharing an edge) are one region.
    components(columns, rows, |column, row| marked[row][column].is_some())
        .into_iter()
        .filter(|component| !alike_at(Placement::Measured(placement), &component.cells))
        .filter_map(|component| {
            let moved = placement
                .groups
                .iter()
                .copied()
                .find(|by| alike_at(Placement::Uniform(*by), &component.cells));
            if moved.as_ref().is_some_and(within) {
                return None;
            }
            // The move as a moved element's warning gives it.
            let named = moved.map(|(dx, dy)| (past_tolerance(dx), past_tolerance(dy)));
            let (left, top, right, bottom) = component.extent();
            let delta = component
                .cells
                .iter()
                .filter_map(|&(column, row)| marked[row][column])
                .fold(0.0, f64::max);
            // Each cell where the shot draws its middle.
            let mut shot_cells = component.cells.iter().map(|&(column, row)| {
                let (x, y) = (column as f64 * REGION_CELL, row as f64 * REGION_CELL);
                let half = REGION_CELL / 2.0;
                let by = moved.unwrap_or_else(|| placement.at((x + half, y + half)));
                Bounds {
                    x: x + by.0,
                    y: y + by.1,
                    width: REGION_CELL,
                    height: REGION_CELL,
                }
            });
            let first = shot_cells.next().expect("a component has a cell");
            let shot = Bounds::union(first, shot_cells);
            Some(Region {
                bounds: Bounds {
                    x: left as f64 * REGION_CELL,
                    y: top as f64 * REGION_CELL,
                    width: (right - left + 1) as f64 * REGION_CELL,
                    height: (bottom - top + 1) as f64 * REGION_CELL,
                },
                shot,
                moved: named,
                delta,
                cells: component.cells,
            })
        })
        .collect()
}

#[cfg(test)]
#[path = "regions_tests.rs"]
mod tests;

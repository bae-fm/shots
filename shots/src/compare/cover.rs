//! Covers: what draws over an element or cuts it, so that the pixels of its
//! box are not all its own.

use super::normalize::Entry;
use super::{EDGE_TOLERANCE, PictureSide, Side};
use crate::backend::{self, Reading, WindowOrder};
use crate::names::Platform;
use crate::shots::{Bounds, Cover, Element};
use std::fmt;

/// Why a matched pair's box holds pixels that are not the element's own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Over {
    /// The board's page draws something over part of the board's box.
    Covered,
    /// A clipping ancestor or the board's frame cuts part of the board's box.
    Clipped,
    /// The board's page could not say whether it draws something over the
    /// box.
    Untested,
    /// The element at this index of this side's list is drawn over the box
    /// ([`covering_area`]).
    Element(PictureSide, usize),
}

impl Over {
    /// Whether something draws over the element, so that its box shows that
    /// thing's pixels: a cut box shows the element's own pixels, fewer of them,
    /// and an untested one shows no sign of a cover.
    pub(crate) fn is_drawn_over(self) -> bool {
        matches!(self, Self::Covered | Self::Element(..))
    }
}

impl fmt::Display for Over {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Covered => write!(f, "the board draws something over it"),
            Self::Clipped => write!(f, "the board cuts it"),
            Self::Untested => write!(
                f,
                "the page could not say whether the board draws something over it"
            ),
            Self::Element(side, index) => {
                write!(f, "element {index} of the {side:?} list covers it")
            }
        }
    }
}

/// What makes the pixels of the pair <board_entry>, <shot_entry> not all the
/// element's own, or none. The board reader marks an element that something
/// drawn over it hides part of, or that a clipping ancestor cuts, as the Mac
/// board's modal has no element of its own to say so. Past that, an element of
/// either list drawn over the pair covers it on both sides: the side without
/// it draws the same view there. The Android harness records no window in its
/// list (it writes Compose roles, never menu or dialog), so a shot's list there
/// says nothing of what covers what: the board's does.
pub(crate) fn over(
    platform: Platform,
    board: &Side,
    shot: &Side,
    board_entry: &Entry,
    shot_entry: &Entry,
) -> Option<Over> {
    let cover = board.elements[board_entry.index].cover;
    if cover == Cover::Covered {
        return Some(Over::Covered);
    }
    let drawn_over = [
        (PictureSide::Board, board.elements, board_entry),
        (PictureSide::Shot, shot.elements, shot_entry),
    ]
    .into_iter()
    .find_map(|(side, list, entry)| {
        covering_area(
            platform,
            side,
            list,
            entry,
            entry.bounds(list),
            EDGE_TOLERANCE,
        )
        .map(|index| Over::Element(side, index))
    });
    drawn_over.or(match cover {
        Cover::Clipped => Some(Over::Clipped),
        Cover::Untested => Some(Over::Untested),
        Cover::Clear | Cover::Covered => None,
    })
}

/// The index of an element drawn over <entry>, and no part of it, that
/// overlaps the area by more than `tolerance` in each direction: a
/// sheet, popover or scrim over it. The box shows that element's pixels where
/// they overlap, and a glyph the overlap cuts has no colour of its own to
/// measure. A list holds an element after the elements under it, and each
/// parent before its children (`Shot::problems`), except a table's column,
/// which a Mac tree lists after the rows whose cells it holds and which draws
/// nothing over them (`Reading::column_role`). See [`draw_order`] for windows
/// that the reader lists before the page. A shot list without window roles
/// cannot establish this order.
pub(super) fn covering_area(
    platform: Platform,
    side: PictureSide,
    list: &[Element],
    entry: &Entry,
    at: Bounds,
    tolerance: f64,
) -> Option<usize> {
    let reading = backend::of(platform).reading();
    if side == PictureSide::Shot && !reading.shot_lists_windows {
        return None;
    }
    let own = |index: usize| index == entry.index || entry.folded.contains(&index);
    let last = entry
        .folded
        .iter()
        .fold(entry.index, |last, i| last.max(*i));
    let part_of_entry = |index: usize| chain(list, Some(index)).into_iter().any(own);
    let (window, _) = draw_order(&reading, list, entry.index);
    (0..list.len()).find(|&index| {
        let over = list[index].bounds;
        over.x + over.width > at.x + tolerance
            && over.x < at.x + at.width - tolerance
            && over.y + over.height > at.y + tolerance
            && over.y < at.y + at.height - tolerance
            && !(reading.column_role)(&list[index].native)
            && draw_order(&reading, list, index) > (window, last)
            && !part_of_entry(index)
    })
}

/// Whether the element at <index> descends from <parent> in the element list.
pub(super) fn descends_from(list: &[Element], index: usize, parent: usize) -> bool {
    chain(list, list[index].parent).contains(&parent)
}

/// Whether a window of <board>'s list hides <entry> of <list>, one side's
/// list, so that its picture cannot show the element: the board lists a tree
/// whose root's role hides the page under the window's box
/// (`Reading::hiding_role`), the window's box holds the middle of the entry's
/// box, and the entry lies outside the window. On the board, an entry lies
/// outside a window when it lies outside the window's tree. A shot may list a
/// window in a tree of its own or inside the page's tree, so the shot's window
/// is the nearest element that holds the parents of each shot element that
/// <pairs> match to one of the window's, or the trees that hold them when no
/// one element does: the window draws the same on both sides.
pub(crate) fn under_window(
    platform: Platform,
    board: &[Element],
    side: PictureSide,
    list: &[Element],
    pairs: &[(Entry, Entry)],
    entry: &Entry,
) -> Option<usize> {
    let reading = backend::of(platform).reading();
    let at = entry.bounds(list);
    if reading.window_order == WindowOrder::AfterPage {
        // GPUI lists the overlay roots in paint order on both sides. A
        // dialog underneath a menu cannot hide a missing menu command.
        let overlays = |elements: &[Element], index: usize| {
            elements[index].parent.is_none() && (reading.hiding_role)(&elements[index].native)
        };
        let layer = (0..=entry.index).filter(|&i| overlays(list, i)).count();
        return (0..board.len())
            .filter(|&i| overlays(board, i))
            .skip(layer)
            .find(|&i| at.middle_within(board[i].bounds));
    }
    let outside = |window: usize| match side {
        PictureSide::Board => root(list, entry.index) != window,
        PictureSide::Shot => {
            let matched: Vec<usize> = pairs
                .iter()
                .filter(|(b, _)| root(board, b.index) == window)
                .map(|(_, s)| s.index)
                .collect();
            let holders = |index: usize| chain(list, list[index].parent);
            let held = |holder: usize| chain(list, Some(entry.index)).contains(&holder);
            match matched.split_first() {
                None => true,
                Some((first, rest)) => holders(*first)
                    .into_iter()
                    .find(|holder| rest.iter().all(|i| holders(*i).contains(holder)))
                    .map_or_else(
                        || {
                            let tree = root(list, entry.index);
                            !matched.iter().any(|i| root(list, *i) == tree)
                        },
                        |holder| !held(holder),
                    ),
            }
        }
    };
    (0..board.len())
        .filter(|&window| {
            board[window].parent.is_none() && (reading.hiding_role)(&board[window].native)
        })
        .find(|&window| at.middle_within(board[window].bounds) && outside(window))
}

/// <start> and the elements above it in <list>, nearest first.
fn chain(list: &[Element], start: Option<usize>) -> Vec<usize> {
    let mut found = Vec::new();
    let mut at = start;
    while let Some(index) = at {
        found.push(index);
        at = list[index].parent;
    }
    found
}

/// The element at the top of <index>'s chain of parents in <list>.
fn root(list: &[Element], index: usize) -> usize {
    *chain(list, Some(index))
        .last()
        .expect("a chain holds its start")
}

/// Elements draw in list order within the page and within the windows.
/// When the reader lists window trees before the page, those trees still
/// draw above it.
pub(super) fn draw_order(reading: &Reading, list: &[Element], index: usize) -> (bool, usize) {
    let window = reading.window_order == WindowOrder::BeforePage
        && (reading.window_role)(&list[root(list, index)].native);
    (window, index)
}

/// The nearest dialog that draws the element at <index>.
pub(super) fn dialog_layer(list: &[Element], index: usize) -> Option<usize> {
    chain(list, Some(index)).into_iter().find(|&i| {
        matches!(
            list[i].native.as_str(),
            "dialog" | "alertdialog" | "AXSheet"
        )
    })
}

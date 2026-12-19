//! Covers: what draws over an element or cuts it, so that the pixels of its
//! box are not all its own.

use super::normalize::Entry;
use super::{EDGE_TOLERANCE, PictureSide, Side};
use crate::backend;
use crate::names::Platform;
use crate::shots::{Cover, Element};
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
    /// ([`covering`]).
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
    let shot_covers = backend::of(platform).reading().shot_lists_windows;
    let drawn_over = [
        (PictureSide::Board, board.elements, board_entry),
        (PictureSide::Shot, shot.elements, shot_entry),
    ]
    .into_iter()
    .filter(|(side, ..)| shot_covers || *side == PictureSide::Board)
    .find_map(|(side, list, entry)| {
        covering(platform, list, entry).map(|index| Over::Element(side, index))
    });
    drawn_over.or(match cover {
        Cover::Clipped => Some(Over::Clipped),
        Cover::Untested => Some(Over::Untested),
        Cover::Clear | Cover::Covered => None,
    })
}

/// The index of an element drawn over <entry>, and no part of it, that
/// overlaps its box by more than [`EDGE_TOLERANCE`] in each direction: a
/// sheet, popover or scrim over it. The box shows that element's pixels where
/// they overlap, and a glyph the overlap cuts has no colour of its own to
/// measure. A list holds an element after the elements under it, and each
/// parent before its children (`Shot::problems`), except a table's column,
/// which a Mac tree lists after the rows whose cells it holds and which draws
/// nothing over them (`Reading::column_role`). On Android the reader lists
/// each window (a menu or a dialog, a tree of its own whose root's native role
/// says so, as the board reader writes it) before the page it opens over, the
/// outer window before the windows inside it (`render::read::build`): a window
/// covers the page's texts wherever it is listed, a later window covers an
/// earlier one, and the page, lying under every window, covers none of theirs.
pub(super) fn covering(platform: Platform, list: &[Element], entry: &Entry) -> Option<usize> {
    let reading = backend::of(platform).reading();
    let at = entry.bounds(list);
    let own = |index: usize| index == entry.index || entry.folded.contains(&index);
    let last = entry
        .folded
        .iter()
        .fold(entry.index, |last, i| last.max(*i));
    let part_of_entry = |index: usize| {
        let mut at = Some(index);
        while let Some(i) = at {
            if own(i) {
                return true;
            }
            at = list[i].parent;
        }
        false
    };
    let tolerance = EDGE_TOLERANCE;
    let root = |index: usize| {
        let mut top = index;
        while let Some(parent) = list[top].parent {
            top = parent;
        }
        top
    };
    let is_window =
        |top: usize| !reading.shot_lists_windows && (reading.window_role)(&list[top].native);
    let tree = root(entry.index);
    let drawn_over = |index: usize| {
        if index > last {
            !is_window(tree) || root(index) == tree || is_window(root(index))
        } else {
            !is_window(tree) && is_window(root(index))
        }
    };
    (0..list.len()).find(|&index| {
        let over = list[index].bounds;
        drawn_over(index)
            && !(reading.column_role)(&list[index].native)
            && !part_of_entry(index)
            && over.x + over.width > at.x + tolerance
            && over.x < at.x + at.width - tolerance
            && over.y + over.height > at.y + tolerance
            && over.y < at.y + at.height - tolerance
    })
}

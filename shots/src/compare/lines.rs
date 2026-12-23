//! Line breaks: a text of several lines that breaks them at other words in
//! the shot than on the board, read from the width of each line's ink.

use super::INK_TOLERANCE;
use super::ink::{Background, Inked, Unmeasured};
use drawing::element_list::Bounds;

/// A run of ink rows lower than this share of the font size is part of a
/// line, not a line: an accent or a dot over a letter, which some renderers
/// draw apart from it.
const MARK_HEIGHT: f64 = 0.35;

/// A line whose width differs by more than this share of the font size, past
/// what the two sides' scale explains, has gained or lost a word: the
/// narrowest word with its space is about half an em wide.
const WORD_WIDTH: f64 = 0.5;

/// The widths of a text's lines on each side, top to bottom, in points.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct Breaks {
    pub(crate) board: Vec<f64>,
    pub(crate) shot: Vec<f64>,
}

/// The lines of a text of the font <size> inside <area>, as their ink's
/// bounds ([`Inked::lines`]), with each run of rows lower than
/// [`MARK_HEIGHT`] joined to the line below it, or above it for the last.
pub(super) fn lines(
    ink: &Inked,
    area: Bounds,
    background: Background<'_>,
    size: f64,
) -> Result<Vec<Bounds>, Unmeasured> {
    let mut joined: Vec<Bounds> = Vec::new();
    let mut mark: Option<Bounds> = None;
    for line in ink.lines(area, background)? {
        let line = mark
            .take()
            .map_or(line, |above| Bounds::union(above, [line]));
        if line.height < MARK_HEIGHT * size {
            mark = Some(line);
        } else {
            joined.push(line);
        }
    }
    if let Some(below) = mark {
        match joined.last_mut() {
            Some(last) => *last = Bounds::union(*last, [below]),
            None => joined.push(below),
        }
    }
    Ok(joined)
}

/// The line widths of a text of the font <size> that both sides set on the
/// same number of lines, two or more, when a line's width differs by more
/// than a word ([`WORD_WIDTH`]) once the shot's widths are scaled to the
/// board's total: a font a little wider or narrower widens every line alike,
/// and a word that moves to another line takes its width from one line and
/// gives it to the next. None when the lines break at the same words, when
/// either side draws one line, or when the sides draw another number of
/// lines, which the text's height speaks for. An error when the measure
/// cannot read an area.
pub(crate) fn breaks(
    (board_ink, board_area, board_background): (&Inked, Bounds, Background<'_>),
    (shot_ink, shot_area, shot_background): (&Inked, Bounds, Background<'_>),
    size: f64,
) -> Result<Option<Breaks>, Unmeasured> {
    let board = lines(board_ink, board_area, board_background, size)?;
    let shot = lines(shot_ink, shot_area, shot_background, size)?;
    Ok(changed(&board, &shot, size))
}

pub(super) fn changed(board: &[Bounds], shot: &[Bounds], size: f64) -> Option<Breaks> {
    if board.len() < 2 || board.len() != shot.len() {
        return None;
    }
    let widths = |lines: &[Bounds]| lines.iter().map(|line| line.width).collect::<Vec<_>>();
    let board = widths(board);
    let shot = widths(shot);
    let scale = board.iter().sum::<f64>() / shot.iter().sum::<f64>();
    let word = (WORD_WIDTH * size).max(INK_TOLERANCE);
    let moved = board
        .iter()
        .zip(&shot)
        .any(|(board, shot)| (board - shot * scale).abs() > word);
    moved.then_some(Breaks { board, shot })
}

#[cfg(test)]
#[path = "lines_tests.rs"]
mod tests;

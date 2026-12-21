use super::*;
use crate::compare::Side;
use crate::compare::ink::tests::{WHITE, at, painted};
use crate::compare::ink::{Background, inked};
use crate::compare::normalize::Entry;
use crate::shots::{Picture, Role};

/// A picture 600 by 120 points that draws each of <lines>, a left edge and a
/// right edge in points, as a white bar 16 pt high, the first at y 24 and
/// each next 26 pt lower, under each of <marks>, bars 2 pt high.
fn lines_at(lines: &[(f64, f64)], marks: &[Bounds]) -> Picture {
    let mut shapes: Vec<(Bounds, [u8; 3])> = lines
        .iter()
        .enumerate()
        .map(|(n, (left, right))| (at(*left, 24.0 + 26.0 * n as f64, right - left, 16.0), WHITE))
        .collect();
    shapes.extend(marks.iter().map(|mark| (*mark, WHITE)));
    painted(600.0, 120.0, 2.0, &shapes)
}

/// The text area all of whose lines [`lines_at`] draws.
const AREA: Bounds = Bounds {
    x: 100.0,
    y: 16.0,
    width: 480.0,
    height: 96.0,
};

/// The breaks of a 22 pt text whose board draws <board> and whose shot draws
/// <shot>, both read in [`AREA`].
fn breaks_of(board: &Picture, shot: &Picture) -> Option<Breaks> {
    let side = |picture| Side {
        elements: &[],
        picture,
        scale: 2.0,
        unshot: &[],
    };
    let (board_side, shot_side) = (side(board), side(shot));
    let (board_ink, shot_ink) = inked(&board_side, &shot_side);
    let entry = Entry {
        index: 0,
        folded: Vec::new(),
        kind: Role::Text,
        words: String::new(),
        value: String::new(),
        enabled: None,
        selected: false,
        focused: None,
        selection: None,
    };
    breaks(
        (&board_ink, AREA, Background::TextColumns { entry: &entry }),
        (&shot_ink, AREA, Background::TextColumns { entry: &entry }),
        22.0,
    )
    .expect("the area is read")
}

#[test]
fn a_title_that_breaks_after_another_word_has_other_line_widths() {
    // "Check that your other / device shows this code" on the board, "Check
    // that your other device shows / this code" in the shot.
    let board = lines_at(&[(234.5, 456.5), (227.0, 463.5)], &[]);
    let shot = lines_at(&[(168.0, 522.5), (299.0, 390.0)], &[]);
    assert_eq!(
        breaks_of(&board, &shot),
        Some(Breaks {
            board: vec![222.0, 236.5],
            shot: vec![354.5, 91.0],
        })
    );
}

#[test]
fn a_last_word_that_moves_down_a_line_is_another_break() {
    // "Remove Home music from this / Mac?" against "Remove Home music from /
    // this Mac?", at 22 pt: 24 pt of "this " moves down.
    let board = lines_at(&[(330.0, 524.5), (330.0, 380.0)], &[]);
    let shot = lines_at(&[(329.0, 496.5), (329.0, 405.0)], &[]);
    assert!(breaks_of(&board, &shot).is_some());
}

#[test]
fn lines_a_font_widens_alike_break_at_the_same_words() {
    // Every line 4 % wider in the shot.
    let board = lines_at(&[(200.0, 450.0), (200.0, 300.0)], &[]);
    let shot = lines_at(&[(200.0, 460.0), (200.0, 304.0)], &[]);
    assert_eq!(breaks_of(&board, &shot), None);
}

#[test]
fn a_mark_over_a_letter_is_part_of_its_line() {
    // An accent 2 pt high, 1 pt above the first line on the board alone.
    let board = lines_at(
        &[(234.5, 456.5), (227.0, 463.5)],
        &[at(240.0, 21.0, 6.0, 2.0)],
    );
    let shot = lines_at(&[(234.5, 456.5), (227.0, 463.5)], &[]);
    assert_eq!(breaks_of(&board, &shot), None);
}

#[test]
fn a_text_on_one_line_has_no_breaks_to_compare() {
    let board = lines_at(&[(200.0, 450.0)], &[]);
    let shot = lines_at(&[(200.0, 380.0)], &[]);
    assert_eq!(breaks_of(&board, &shot), None);
}

#[test]
fn a_text_on_another_number_of_lines_leaves_its_breaks_to_its_height() {
    let board = lines_at(&[(200.0, 450.0), (200.0, 420.0), (200.0, 260.0)], &[]);
    let shot = lines_at(&[(200.0, 450.0), (200.0, 480.0)], &[]);
    assert_eq!(breaks_of(&board, &shot), None);
}

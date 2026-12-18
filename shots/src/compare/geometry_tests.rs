use super::*;
use crate::compare::Slots;
use crate::compare::caret::tests::{PINK, PLACEHOLDER};
use crate::compare::compare;
use crate::compare::ink::tests::{FILL, WHITE, at, painted};
use crate::compare::normalize::tests::element;
use crate::names::Platform;
use crate::shots::{Picture, TextStyle};

fn boxed(role: Role, words: &str, x: f64, y: f64, width: f64, height: f64) -> Element {
    let mut e = element(role, Some(words), None);
    e.bounds = at(x, y, width, height);
    e
}

/// One side of a comparison: its elements and its picture, in which each
/// element draws a white rectangle, or nothing.
struct Drawing {
    elements: Vec<Element>,
    picture: Picture,
}

const SCALE: f64 = 2.0;

impl Drawing {
    /// <elements>, each drawing the rectangle at its place in <inks>.
    fn new(elements: Vec<Element>, inks: &[Option<Bounds>]) -> Self {
        let shapes: Vec<(Bounds, [u8; 3])> =
            inks.iter().flatten().map(|ink| (*ink, WHITE)).collect();
        Self {
            elements,
            picture: painted(420.0, 320.0, SCALE, &shapes),
        }
    }

    /// <elements>, each drawing its own box.
    fn boxes(elements: Vec<Element>) -> Self {
        let inks: Vec<Option<Bounds>> = elements.iter().map(|e| Some(e.bounds)).collect();
        Self::new(elements, &inks)
    }

    fn side(&self) -> Side<'_> {
        Side {
            elements: &self.elements,
            picture: &self.picture,
            scale: SCALE,
            unshot: &[],
        }
    }
}

/// The moves of the pairs of two sides of <platform> and their drawn-place
/// warnings, with `slack` points of glyph rounding and, with `wraps`, the
/// board's text in another font.
fn places_on(
    platform: Platform,
    board: &Drawing,
    shot: &Drawing,
    slack: f64,
    wraps: bool,
) -> (Vec<Move>, Vec<Warning>) {
    let pairs = compare(
        platform,
        &board.elements,
        &shot.elements,
        Slots::NONE,
        false,
    )
    .pairs;
    drawn_places(&board.side(), &shot.side(), &pairs, slack, wraps)
}

/// The drawn-place warnings of two sides of <platform> ([`places_on`]).
fn warnings_on(
    platform: Platform,
    board: &Drawing,
    shot: &Drawing,
    slack: f64,
    wraps: bool,
) -> Vec<String> {
    places_on(platform, board, shot, slack, wraps)
        .1
        .iter()
        .map(Warning::sentence)
        .collect()
}

fn warnings(board: &Drawing, shot: &Drawing) -> Vec<String> {
    warnings_on(Platform::Android, board, shot, 0.0, false)
}

/// Three buttons, each a label drawn inside its box.
fn buttons() -> Vec<Element> {
    vec![
        boxed(Role::Button, "One", 10.0, 10.0, 100.0, 30.0),
        boxed(Role::Button, "Two", 10.0, 50.0, 100.0, 30.0),
        boxed(Role::Button, "Three", 10.0, 90.0, 100.0, 30.0),
    ]
}

/// Where the label of a button of `buttons` draws.
fn label(button: &Element) -> Bounds {
    at(button.bounds.x + 20.0, button.bounds.y + 8.0, 60.0, 14.0)
}

fn labelled(elements: Vec<Element>) -> Drawing {
    let inks: Vec<Option<Bounds>> = elements.iter().map(|e| Some(label(e))).collect();
    Drawing::new(elements, &inks)
}

/// The buttons, the label of the one at `index` drawn at `ink`.
fn with_label(index: usize, ink: Bounds) -> Drawing {
    let elements = buttons();
    let mut inks: Vec<Option<Bounds>> = elements.iter().map(|e| Some(label(e))).collect();
    inks[index] = Some(ink);
    Drawing::new(elements, &inks)
}

fn shifted(list: &[Element], dx: f64, dy: f64) -> Vec<Element> {
    list.iter()
        .map(|e| {
            let mut e = e.clone();
            e.bounds.x += dx;
            e.bounds.y += dy;
            e
        })
        .collect()
}

#[test]
fn each_element_is_measured_against_the_board_however_many_moved_with_it() {
    let board = labelled(buttons());
    let shot = labelled(shifted(&buttons(), 6.0, -3.0));
    assert_eq!(
        warnings(&board, &shot),
        ["One", "Two", "Three"]
            .map(|words| format!("“{words}” moved 6 pt right and 3 pt up in the shot"))
    );
}

#[test]
fn a_drawing_may_sit_a_point_and_a_half_off_and_two_points_warn() {
    let board = labelled(buttons());
    let one = label(&buttons()[0]);
    let lower = |by: f64| with_label(0, at(one.x, one.y + by, one.width, one.height));
    assert!(warnings(&board, &lower(1.5)).is_empty());
    assert_eq!(
        warnings(&board, &lower(2.0)),
        ["“One” moved 2 pt down in the shot"]
    );
}

#[test]
fn a_drawing_that_grew_on_one_side_is_resized_not_moved() {
    let board = labelled(buttons());
    let two = label(&buttons()[1]);
    let shot = with_label(1, at(two.x, two.y, two.width + 5.0, two.height));
    assert_eq!(warnings(&board, &shot), ["“Two” is 5 pt wider in the shot"]);
}

#[test]
fn a_drawing_that_grew_about_its_middle_is_only_resized() {
    let board = labelled(buttons());
    let two = label(&buttons()[1]);
    let shot = with_label(1, at(two.x - 3.0, two.y, two.width + 6.0, two.height));
    assert_eq!(warnings(&board, &shot), ["“Two” is 6 pt wider in the shot"]);
}

#[test]
fn boxes_of_another_size_around_the_same_drawing_say_nothing() {
    // A slider boxed by its 6 pt track on the board and by its 34 pt touch
    // area in the shot, a link boxed by its row on the board and by its text
    // in the shot, and a title the shot boxes by its whole bar.
    let track = at(20.0, 100.0, 300.0, 6.0);
    let text = at(20.0, 140.0, 80.0, 16.0);
    let title = at(150.0, 200.0, 100.0, 20.0);
    let board = vec![
        boxed(Role::Slider, "Volume", 20.0, 100.0, 300.0, 6.0),
        boxed(Role::Link, "Musicians", 20.0, 136.0, 380.0, 24.0),
        boxed(Role::Text, "Library", 150.0, 200.0, 100.0, 20.0),
    ];
    let shot = vec![
        boxed(Role::Slider, "Volume", 20.0, 86.0, 300.0, 34.0),
        boxed(Role::Link, "Musicians", 20.0, 140.0, 80.0, 16.0),
        boxed(Role::Text, "Library", 0.0, 184.0, 420.0, 52.0),
    ];
    let inks = [Some(track), Some(text), Some(title)];
    assert!(warnings(&Drawing::new(board, &inks), &Drawing::new(shot, &inks)).is_empty());
}

#[test]
fn a_drawing_that_moved_inside_a_box_that_did_not_moved() {
    // A clock right-aligned in a wider box in the shot.
    let mut board = buttons();
    board.push(boxed(Role::Text, "1:42", 0.0, 200.0, 21.0, 14.0));
    let mut shot = buttons();
    shot.push(boxed(Role::Text, "1:42", 0.0, 200.0, 23.5, 14.0));
    let inks = |clock: Bounds| -> Vec<Option<Bounds>> {
        buttons()
            .iter()
            .map(|e| Some(label(e)))
            .chain([Some(clock)])
            .collect()
    };
    let (board, shot) = (
        Drawing::new(board, &inks(at(0.5, 203.0, 19.0, 9.0))),
        Drawing::new(shot, &inks(at(4.0, 203.0, 19.0, 9.0))),
    );
    assert_eq!(
        warnings(&board, &shot),
        ["“1:42” moved 3.5 pt right in the shot"]
    );
    // Its move is what it draws, and it covers both of its boxes.
    let (moves, _) = places_on(Platform::Android, &board, &shot, 0.0, false);
    let clock = moves.iter().find(|m| m.shot_index == 3).unwrap();
    assert_eq!(clock.by, (3.5, 0.0));
    assert_eq!(clock.shift, (3.5, 0.0));
    assert_eq!(clock.board, at(0.0, 200.0, 21.0, 14.0));
    assert_eq!(clock.shot, at(0.0, 200.0, 23.5, 14.0));
}

#[test]
fn a_text_that_a_wider_box_holds_is_measured_in_that_box_on_both_sides() {
    // The shot boxes a clock 58 pt wide, right-aligned, and the board by its
    // text; a dot that no element names draws just right of both boxes.
    let board = vec![boxed(Role::Text, "1:42", 100.0, 250.0, 22.0, 13.0)];
    let shot = vec![boxed(Role::Text, "1:42", 65.0, 250.0, 58.0, 14.0)];
    let inks = [
        Some(at(102.0, 252.0, 18.0, 9.0)),
        Some(at(126.0, 254.0, 5.0, 5.0)),
    ];
    assert!(warnings(&Drawing::new(board, &inks), &Drawing::new(shot, &inks)).is_empty());
}

#[test]
fn a_track_drawn_thinner_is_resized() {
    let mut board = buttons();
    board.push(boxed(Role::Slider, "Position", 30.0, 200.0, 300.0, 6.0));
    let mut shot = buttons();
    shot.push(boxed(Role::Slider, "Position", 30.0, 200.0, 300.0, 4.0));
    let drawn = |elements: Vec<Element>| {
        Drawing::new(
            elements.clone(),
            &elements
                .iter()
                .map(|e| {
                    Some(if e.role == Role::Slider {
                        e.bounds
                    } else {
                        label(e)
                    })
                })
                .collect::<Vec<_>>(),
        )
    };
    assert_eq!(
        warnings(&drawn(board), &drawn(shot)),
        ["“Position” is 2 pt shorter in the shot"]
    );
}

#[test]
fn a_panel_whose_rim_one_side_draws_far_from_the_page_is_the_same_panel() {
    // Both sides draw a panel ΔE 5 from the page around a white label; the
    // shot also draws a white hairline rim, so its whole panel is far from
    // the page and the board's is not.
    let elements = vec![boxed(Role::Other, "alert", 50.0, 50.0, 200.0, 150.0)];
    let panel = at(50.0, 50.0, 200.0, 150.0);
    let contents = (at(90.0, 80.0, 120.0, 40.0), WHITE);
    let board = Drawing {
        elements: elements.clone(),
        picture: painted(420.0, 320.0, SCALE, &[(panel, FILL), contents]),
    };
    let rim = at(50.5, 50.5, 199.0, 149.0);
    let shot = Drawing {
        elements,
        picture: painted(
            420.0,
            320.0,
            SCALE,
            &[(panel, WHITE), (rim, FILL), contents],
        ),
    };
    assert_eq!(warnings(&board, &shot), Vec::<String>::new());
}

#[test]
fn rows_whose_boxes_moved_around_the_same_drawing_did_not_move() {
    // The board boxes each row by its content, the shot by the whole row, 6 pt
    // higher: every row draws where the board draws it.
    let rows = |y: f64, height: f64| -> Vec<Element> {
        ["One", "Two", "Three"]
            .iter()
            .enumerate()
            .map(|(i, words)| {
                boxed(
                    Role::Button,
                    words,
                    16.0,
                    y + 56.0 * i as f64,
                    370.0,
                    height,
                )
            })
            .collect()
    };
    let inks: Vec<Option<Bounds>> = (0..3)
        .map(|i| Some(at(20.0, 10.0 + 56.0 * f64::from(i), 200.0, 36.0)))
        .collect();
    let board = Drawing::new(rows(6.0, 44.0), &inks);
    let shot = Drawing::new(rows(0.0, 56.0), &inks);
    assert!(warnings(&board, &shot).is_empty());
}

#[test]
fn a_pair_that_draws_nothing_on_a_side_warns_of_no_place_or_size() {
    let mut board = buttons();
    board.push(boxed(Role::Image, "Cover", 200.0, 10.0, 40.0, 40.0));
    let mut shot = buttons();
    shot.push(boxed(Role::Image, "Cover", 200.0, 30.0, 80.0, 80.0));
    let mut inks: Vec<Option<Bounds>> = buttons().iter().map(|e| Some(label(e))).collect();
    let board_inks: Vec<Option<Bounds>> = inks
        .iter()
        .copied()
        .chain([Some(board[3].bounds)])
        .collect();
    inks.push(None);
    assert!(
        warnings(
            &Drawing::new(board, &board_inks),
            &Drawing::new(shot, &inks)
        )
        .is_empty()
    );
}

#[test]
fn a_spinner_s_drawing_says_nothing_of_where_it_or_what_holds_it_sits() {
    // One moment of the animation on each side: a full ring on the board, a
    // part of it in the shot, inside the Pause button that holds it.
    let mut elements = buttons();
    elements.push(boxed(Role::Button, "Pause", 200.0, 10.0, 44.0, 44.0));
    elements.push(boxed(Role::Progress, "Loading", 212.0, 22.0, 20.0, 20.0));
    let inks = |spinner: Bounds| -> Vec<Option<Bounds>> {
        buttons()
            .iter()
            .map(|e| Some(label(e)))
            .chain([None, Some(spinner)])
            .collect()
    };
    let board = Drawing::new(elements.clone(), &inks(at(213.0, 23.0, 18.0, 18.0)));
    let shot = Drawing::new(elements, &inks(at(213.0, 23.0, 9.0, 18.0)));
    assert!(warnings(&board, &shot).is_empty());
}

/// The warnings of two sides whose shot rounds each glyph advance to a whole
/// pixel, `slack` points of error for each glyph, each element drawing its box.
fn warnings_with_slack(board: Vec<Element>, shot: Vec<Element>, slack: f64) -> Vec<String> {
    warnings_on(
        Platform::Android,
        &Drawing::boxes(board),
        &Drawing::boxes(shot),
        slack,
        false,
    )
}

#[test]
fn a_text_width_within_the_rounding_of_its_glyph_advances_is_the_same_text() {
    // 22 glyphs, each advance off by up to a quarter point: a line drawn 4 pt
    // wider is the same line.
    let board = vec![
        boxed(
            Role::Text,
            "Your music, everywhere",
            20.0,
            10.0,
            160.0,
            20.0,
        ),
        boxed(Role::Button, "Save", 10.0, 200.0, 80.0, 40.0),
        boxed(Role::Button, "Cancel", 100.0, 200.0, 80.0, 40.0),
    ];
    let mut shot = board.clone();
    shot[0].bounds.width += 4.0;
    assert_eq!(
        warnings_with_slack(board.clone(), shot.clone(), 0.0).len(),
        1
    );
    assert!(warnings_with_slack(board, shot, 0.25).is_empty());
}

#[test]
fn a_text_after_others_on_its_line_may_sit_off_by_their_rounding_too() {
    // Three texts in a row: the third starts after the earlier ones, so it is
    // off by the sum of their glyph errors, 2.5 pt left, with 20 glyphs before
    // it and 12 of its own.
    let row = |x3: f64| {
        vec![
            boxed(Role::Text, "Harbor Records", 20.0, 10.0, 70.0, 16.0),
            boxed(Role::Text, "Pinned", 100.0, 10.0, 40.0, 16.0),
            boxed(Role::Text, "Catalog link", x3, 10.0, 60.0, 16.0),
        ]
    };
    assert_eq!(warnings_with_slack(row(150.0), row(147.5), 0.0).len(), 1);
    assert!(warnings_with_slack(row(150.0), row(147.5), 0.25).is_empty());
    // A text alone on its line has no glyphs before it: its own move one of
    // its edges, and a move of both is its own.
    let alone = vec![
        boxed(Role::Text, "Pinned", 150.0, 60.0, 40.0, 16.0),
        boxed(Role::Button, "Save", 10.0, 200.0, 80.0, 40.0),
        boxed(Role::Button, "Cancel", 100.0, 200.0, 80.0, 40.0),
    ];
    let mut moved = alone.clone();
    moved[0].bounds.x -= 2.5;
    assert_eq!(
        warnings_with_slack(alone.clone(), moved, 0.25),
        ["“Pinned” moved 2.5 pt left in the shot"]
    );
    // Its own glyphs may end it 2.5 pt short.
    let mut shorter = alone.clone();
    shorter[0].bounds.width -= 2.5;
    assert!(warnings_with_slack(alone, shorter, 0.25).is_empty());
}

#[test]
fn a_chip_after_others_on_its_line_may_sit_off_by_their_glyph_rounding() {
    // Chips a label sizes, in a row: the fourth ends 2.5 pt short and starts
    // 1.5 pt short, though no chip is more than a pixel off by itself.
    let row = |x: f64, width: f64| {
        vec![
            boxed(Role::Button, "MusicBrainz ↗", 0.0, 20.0, 84.0, 19.0),
            boxed(Role::Button, "Discogs ↗", 92.0, 20.0, 62.0, 19.0),
            boxed(Role::Button, "Bandcamp ↗", 162.0, 20.0, 75.0, 19.0),
            boxed(
                Role::Button,
                "Harbor Records catalog ↗",
                x,
                20.0,
                width,
                19.0,
            ),
        ]
    };
    assert_eq!(
        warnings_with_slack(row(246.5, 139.5), row(245.0, 138.5), 0.0).len(),
        1
    );
    assert!(warnings_with_slack(row(246.5, 139.5), row(245.0, 138.5), 0.25).is_empty());
}

fn note(width: f64, height: f64) -> Element {
    let mut e = boxed(
        Role::Text,
        "Shared so they can join.",
        20.0,
        10.0,
        width,
        height,
    );
    e.text = Some(TextStyle {
        size: Some(12.0),
        weight: Some(400),
        color: None,
    });
    e
}

#[test]
fn a_text_in_another_font_may_wrap_at_another_word() {
    // The board wraps the note on three lines, the shot on two, 70 pt of
    // width apart: the fonts set that apart, so no size is compared.
    let (board, shot) = (
        Drawing::boxes(vec![note(320.0, 46.0)]),
        Drawing::boxes(vec![note(250.0, 30.0)]),
    );
    assert!(warnings_on(Platform::Ios, &board, &shot, 0.5, true).is_empty());
    // The same sizes in the same font are a difference.
    assert!(!warnings(&board, &shot).is_empty());
}

#[test]
fn a_single_line_text_keeps_its_height_in_another_font() {
    let (board, shot) = (
        Drawing::boxes(vec![note(120.0, 15.0)]),
        Drawing::boxes(vec![note(120.0, 18.0)]),
    );
    assert_eq!(
        warnings_on(Platform::Ios, &board, &shot, 0.5, true).len(),
        1
    );
}

/// Two symbols in text lines as a board boxes them (the line's height), each
/// drawing a glyph in its box's trailing bottom corner, and two buttons that
/// fix the frame.
fn symbols() -> Vec<Element> {
    vec![
        boxed(Role::Image, "Identified", 100.0, 50.0, 13.0, 16.0),
        boxed(Role::Image, "Queued", 200.0, 50.0, 12.0, 16.0),
        boxed(Role::Button, "One", 10.0, 10.0, 100.0, 30.0),
        boxed(Role::Button, "Two", 10.0, 90.0, 100.0, 30.0),
    ]
}

/// The glyph a symbol of `symbols` draws, and the box the Mac gives it.
fn glyph(symbol: &Element) -> Bounds {
    let b = symbol.bounds;
    at(b.x + b.width - 10.0, b.y + b.height - 10.0, 10.0, 10.0)
}

fn symbols_drawn(elements: Vec<Element>, glyphs: [Bounds; 2]) -> Drawing {
    let inks: Vec<Option<Bounds>> = glyphs
        .iter()
        .map(|g| Some(*g))
        .chain(elements[2..].iter().map(|e| Some(label(e))))
        .collect();
    Drawing::new(elements, &inks)
}

#[test]
fn a_symbol_the_shot_boxes_by_its_glyph_matches_where_the_glyph_draws() {
    let board = symbols();
    let glyphs = [glyph(&board[0]), glyph(&board[1])];
    let mut shot = board.clone();
    shot[0].bounds = glyphs[0];
    shot[1].bounds = glyphs[1];
    assert!(warnings(&symbols_drawn(board, glyphs), &symbols_drawn(shot, glyphs)).is_empty());
}

#[test]
fn a_symbol_drawn_lower_moved() {
    let board = symbols();
    let glyphs = [glyph(&board[0]), glyph(&board[1])];
    let lower = [at(glyphs[0].x, glyphs[0].y + 8.0, 10.0, 10.0), glyphs[1]];
    let mut shot = board.clone();
    shot[0].bounds = lower[0];
    shot[1].bounds = lower[1];
    assert_eq!(
        warnings(&symbols_drawn(board, glyphs), &symbols_drawn(shot, lower)),
        ["“Identified” moved 8 pt down in the shot"]
    );
}

#[test]
fn a_folded_run_is_measured_in_the_union_of_its_boxes() {
    let board = vec![
        boxed(Role::Text, "Title", 10.0, 10.0, 60.0, 14.0),
        boxed(Role::Text, "Artist", 10.0, 26.0, 40.0, 14.0),
    ];
    let inks = [
        Some(at(10.0, 12.0, 58.0, 10.0)),
        Some(at(10.0, 28.0, 38.0, 10.0)),
    ];
    let shot = vec![boxed(Role::Text, "Title Artist", 10.0, 10.0, 60.0, 30.0)];
    let one_ink = [Some(at(10.0, 12.0, 58.0, 26.0))];
    let board = Drawing::new(board, &inks);
    assert!(warnings(&board, &Drawing::new(shot.clone(), &one_ink)).is_empty());
    // A shot text drawn taller than the run still warns.
    let taller = [Some(at(10.0, 12.0, 58.0, 36.0))];
    let tall = vec![boxed(Role::Text, "Title Artist", 10.0, 10.0, 60.0, 50.0)];
    assert_eq!(warnings(&board, &Drawing::new(tall, &taller)).len(), 1);
}

#[test]
fn a_text_box_of_another_width_around_the_same_text_says_nothing() {
    // A line of text the board shrink-wraps and the shot lays out at its full
    // width, centred in both: the box's left edge moves 6.3 pt and the text
    // draws where it did.
    let board = vec![boxed(Role::Text, "Scan", 46.3, 205.0, 318.3, 30.0)];
    let shot = vec![boxed(Role::Text, "Scan", 40.0, 204.9, 331.0, 30.1)];
    let inks = [Some(at(180.0, 210.0, 50.0, 20.0))];
    assert!(warnings(&Drawing::new(board, &inks), &Drawing::new(shot, &inks)).is_empty());
}

fn styled(size: Option<f64>, weight: Option<u32>) -> Element {
    let mut e = boxed(Role::Text, "Word", 0.0, 0.0, 10.0, 10.0);
    e.text = Some(TextStyle {
        size,
        weight,
        color: None,
    });
    e
}

fn font_warnings(board: &[Element], shot: &[Element]) -> Vec<String> {
    platform_font_warnings(Platform::Android, board, shot)
}

fn platform_font_warnings(platform: Platform, board: &[Element], shot: &[Element]) -> Vec<String> {
    let pairs = compare(platform, board, shot, Slots::NONE, false).pairs;
    fonts(platform, board, shot, &pairs)
        .iter()
        .map(Warning::sentence)
        .collect()
}

#[test]
fn font_size_warns_past_half_a_point_and_weight_on_any_difference() {
    let board = [styled(Some(13.0), Some(400))];
    assert!(font_warnings(&board, &[styled(Some(13.5), Some(400))]).is_empty());
    assert_eq!(
        font_warnings(&board, &[styled(Some(13.6), Some(600))]),
        [
            "“Word” is set at 13.6 pt in the shot and 13 pt on the board",
            "“Word” is set at weight 600 in the shot and 400 on the board"
        ]
    );
}

#[test]
fn a_font_part_only_one_side_gives_is_not_compared() {
    let board = [styled(Some(13.0), None)];
    assert!(font_warnings(&board, &[styled(None, Some(700))]).is_empty());
}

#[test]
fn a_mac_text_whose_shot_gives_no_font_says_its_font_was_not_compared() {
    // mac.welcome.reset.unfinished-failed: the board sets the title at 22 pt,
    // weight 700, and the shot's element gives no style.
    let board = [styled(Some(22.0), Some(700))];
    let mut unstyled = styled(None, None);
    unstyled.text = None;
    assert_eq!(
        platform_font_warnings(Platform::Mac, &board, &[unstyled.clone()]),
        ["The checker could not read the font of the text “Word” in the shot"]
    );
    assert_eq!(
        platform_font_warnings(Platform::Mac, &board, &[styled(Some(22.0), None)]),
        ["The checker could not read the font of the text “Word” in the shot"]
    );
    assert!(
        platform_font_warnings(Platform::Mac, &board, &[styled(Some(22.0), Some(700))]).is_empty()
    );
    // iOS shots give no text's font.
    assert!(platform_font_warnings(Platform::Ios, &board, &[unstyled]).is_empty());
}

/// A field and its placeholder text, as android.component.library-header
/// .searching and android.component.search-bar.empty draw them.
fn search_field() -> Vec<Element> {
    let words = "Search albums, tracks, composers, and works";
    vec![
        boxed(Role::Field, words, 60.0, 8.0, 344.0, 56.0),
        boxed(Role::Text, words, 76.0, 26.7, 312.0, 18.8),
    ]
}

/// The placeholder's glyphs, 12 pt high from x 78.
fn placeholder_ink() -> Vec<(Bounds, [u8; 3])> {
    vec![(at(78.0, 30.0, 300.0, 12.0), PLACEHOLDER)]
}

#[test]
fn a_caret_the_shot_alone_draws_resizes_neither_the_field_nor_its_placeholder() {
    // android.component.library-header.searching and
    // android.component.search-bar.empty: the shot draws a pink caret 24 pt
    // tall at x 76, before the placeholder, and the board draws none.
    let board = Drawing {
        elements: search_field(),
        picture: painted(420.0, 320.0, SCALE, &placeholder_ink()),
    };
    let mut shapes = placeholder_ink();
    shapes.push((at(76.0, 24.0, 2.0, 24.0), PINK));
    let shot = Drawing {
        elements: search_field(),
        picture: painted(420.0, 320.0, SCALE, &shapes),
    };
    assert_eq!(
        warnings_on(Platform::Android, &board, &shot, 0.0, false),
        Vec::<String>::new()
    );
}

#[test]
fn a_caret_the_board_alone_draws_resizes_no_field() {
    // ios.component.s3-key-fields.id-focused: the board's ink is y 34.7 to
    // 56.7, its 22 pt caret, whose pink runs from y 35 to 56.3, and the
    // shot's y 40.3 to 52.3, the value alone.
    let value = || vec![(at(195.0, 40.3, 157.0, 12.0), WHITE)];
    let field =
        |y: f64, height: f64| vec![boxed(Role::Field, "Access key ID", 194.0, y, 176.0, height)];
    let mut shapes = value();
    shapes.push((at(356.0, 35.0, 2.0, 21.3), PINK));
    let board = Drawing {
        elements: field(34.5, 23.0),
        picture: painted(420.0, 320.0, SCALE, &shapes),
    };
    let shot = Drawing {
        elements: field(35.0, 22.0),
        picture: painted(420.0, 320.0, SCALE, &value()),
    };
    assert_eq!(
        warnings_on(Platform::Ios, &board, &shot, 0.0, false),
        Vec::<String>::new()
    );
}

use super::*;
use crate::compare::caret::tests::{PINK, PLACEHOLDER};
use crate::compare::ink::tests::{FILL, WHITE, at, painted};
use crate::compare::normalize::tests::element;
use crate::compare::regions::{Measured, regions};
use crate::compare::{Mask, Slots, compare};
use crate::shots::Picture;
use drawing::element_list::{Cover, TextStyle};
use drawing::names::Platform;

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
            animated: &[],
            pictures: &[],
            slots: &[],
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
    drawn_places(
        platform,
        &board.side(),
        &shot.side(),
        &[],
        &pairs,
        slack,
        wraps,
    )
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

/// ios.settings.playback.receiver-menu: the box of "Details…" spans the
/// menu's glass, whose outermost pixel column blends in the glyph of the page
/// text the menu covers, taller in the shot than on the board.
#[test]
fn a_material_s_rim_takes_no_part_in_where_an_element_inside_draws() {
    let board = labelled(buttons());
    let one = buttons()[0].bounds;
    let rim = at(one.x, one.y + 14.0, 1.0 / SCALE, 12.0);
    let mut inks: Vec<Option<Bounds>> = buttons().iter().map(|e| Some(label(e))).collect();
    inks.push(Some(rim));
    let shot = Drawing::new(buttons(), &inks);
    let pairs = compare(
        Platform::Ios,
        &board.elements,
        &shot.elements,
        Slots::NONE,
        false,
    )
    .pairs;
    let sentences = |materials: &[Bounds]| -> Vec<String> {
        drawn_places(
            Platform::Ios,
            &board.side(),
            &shot.side(),
            materials,
            &pairs,
            0.0,
            false,
        )
        .1
        .iter()
        .map(Warning::sentence)
        .collect()
    };
    assert!(!sentences(&[]).is_empty());
    assert!(sentences(&[one]).is_empty());
}

/// gpui.playback.cast-picker.owner-deciding: the row's spinner is half a point
/// lower in the shot, and the board alone says where a spinner is.
#[test]
fn a_spinner_the_app_draws_half_a_point_off_makes_no_row_wider() {
    let row = || boxed(Role::Button, "Kitchen", 10.0, 10.0, 252.0, 50.0);
    let words = at(46.0, 20.0, 100.0, 28.0);
    let spinner = |y| at(234.0, y, 16.0, 16.0);
    let drawn = |y| Drawing::new(vec![row()], &[Some(words), Some(spinner(y))]);
    let (board, shot, far) = (drawn(27.0), drawn(27.5), drawn(30.0));
    let found = |animated: &[Bounds], shot: &Drawing| -> Vec<String> {
        let board = Side {
            animated,
            ..board.side()
        };
        let pairs = compare(
            Platform::Gpui,
            board.elements,
            &shot.elements,
            Slots::NONE,
            false,
        )
        .pairs;
        let shot = shot.side();
        let (_, warnings) = drawn_places(Platform::Gpui, &board, &shot, &[], &pairs, 0.0, false);
        warnings.iter().map(Warning::sentence).collect()
    };
    let marked = [spinner(27.0)];
    assert!(found(&marked, &shot).is_empty());
    assert_eq!(
        found(&marked, &far),
        ["“Kitchen” is 104 pt wider in the shot"]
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
fn text_on_a_shaded_background_keeps_its_width() {
    let words = "The link goes to https://junovale.example/";
    let first_line = at(22.0, 22.0, 100.0, 10.0);
    let second_line = at(22.0, 38.0, 75.0, 10.0);
    let board = Drawing {
        elements: vec![sized_text(words, (21.0, 21.0, 102.0, 30.0), 13.0)],
        picture: painted(
            220.0,
            70.0,
            SCALE,
            &[
                (at(0.0, 0.0, 140.0, 70.0), [72, 74, 74]),
                (at(140.0, 0.0, 80.0, 70.0), [54, 48, 62]),
                (first_line, WHITE),
                (second_line, WHITE),
            ],
        ),
    };
    let shot = |width| Drawing {
        elements: vec![sized_text(words, (20.0, 20.0, 180.0, 32.0), 13.0)],
        picture: painted(
            220.0,
            70.0,
            SCALE,
            &[(at(22.0, 22.0, width, 10.0), WHITE), (second_line, WHITE)],
        ),
    };
    let (moves, warnings) = places_on(Platform::Mac, &board, &shot(100.0), 0.0, false);
    assert_eq!(moves.len(), 1);
    assert_eq!(moves[0].shift, (0.0, 0.0));
    assert_eq!(
        warnings.iter().map(Warning::sentence).collect::<Vec<_>>(),
        Vec::<String>::new()
    );
    assert_eq!(
        warnings_on(Platform::Mac, &board, &shot(92.0), 0.0, false),
        [format!("“{words}” is 8 pt narrower in the shot")]
    );
}

fn text_over_shading(bottom_green: u8, inset: f64) -> Drawing {
    let mut shapes = vec![(at(0.0, 0.0, 228.0, 44.0), [57, 55, 57])];
    let top = [60, 86, 70];
    let bottom = [62, bottom_green, 73];
    for row in 0..70 {
        let fraction = f64::from(row) / 69.0;
        let colour = std::array::from_fn(|channel| {
            let start = f64::from(top[channel]);
            let end = f64::from(bottom[channel]);
            (start + (end - start) * fraction).round() as u8
        });
        shapes.push((at(100.0, 4.5 + f64::from(row) / SCALE, 0.5, 0.5), colour));
    }
    let height = 34.0 - 2.0 * inset;
    shapes.extend([
        (at(10.0, 5.0 + inset, 85.0, height), WHITE),
        (at(105.0, 5.0 + inset, 100.0, height), WHITE),
    ]);
    Drawing {
        elements: vec![sized_text("Shaded text", (5.0, 5.0, 218.0, 34.0), 24.0)],
        picture: painted(228.0, 44.0, SCALE, &shapes),
    }
}

#[test]
fn text_height_stays_equal_across_the_foreground_cutoff() {
    // The board's samples differ by ΔE 9.84 and the shot's by ΔE 10.72.
    let board = text_over_shading(74, 5.0);
    let shot = text_over_shading(73, 5.0);
    let (moves, warnings) = places_on(Platform::Mac, &board, &shot, 0.0, false);
    assert_eq!(
        warnings.iter().map(Warning::sentence).collect::<Vec<_>>(),
        Vec::<String>::new()
    );
    assert_eq!(moves.len(), 1);
    assert_eq!(moves[0].shift, (0.0, 0.0));
}

#[test]
fn taller_glyphs_over_shading_warn() {
    let board = text_over_shading(74, 5.0);
    let shot = text_over_shading(73, 2.0);
    assert_eq!(
        warnings_on(Platform::Mac, &board, &shot, 0.0, false),
        ["“Shaded text” is 6 pt taller in the shot"]
    );
}

#[test]
fn a_ring_above_an_album_title_does_not_resize_it() {
    let title = |width, rim: Option<Bounds>| {
        let mut shapes = vec![(at(5.0, 8.0, 95.0, 10.5), WHITE)];
        shapes.extend(rim.map(|rim| (rim, [238, 152, 193])));
        Drawing {
            elements: vec![sized_text("Low Tide Hours", (4.0, 5.0, width, 16.0), 13.0)],
            picture: painted(244.0, 26.0, SCALE, &shapes),
        }
    };
    let board = title(96.0, None);
    let shot = title(237.0, Some(at(106.0, 4.5, 128.0, 0.5)));
    let (moves, warnings) = places_on(Platform::Mac, &board, &shot, 0.0, false);
    assert_eq!(moves[0].shift, (0.0, 0.0));
    assert!(warnings.is_empty(), "{warnings:?}");
}

#[test]
fn a_picker_border_below_release_metadata_does_not_resize_it() {
    let metadata = |y, border_y| Drawing {
        elements: vec![sized_text(
            "FLAC · 44.1 kHz · 16-bit · Stereo",
            (4.0, y, 174.5, 14.0),
            11.5,
        )],
        picture: painted(
            184.0,
            24.0,
            SCALE,
            &[
                (at(0.0, 0.0, 184.0, 24.0), [24, 24, 36]),
                (at(5.0, 6.0, 173.0, 9.0), [106, 106, 122]),
                (at(26.0, border_y, 156.0, 1.0), [73, 73, 85]),
            ],
        ),
    };
    let board = metadata(3.75, 18.0);
    let shot = metadata(4.0, 19.0);
    let (moves, warnings) = places_on(Platform::Mac, &board, &shot, 0.0, false);
    assert_eq!(moves[0].shift, (0.0, 0.0));
    assert!(warnings.is_empty(), "{warnings:?}");
}

fn alert_over_text(
    words: &str,
    (first, last): (f64, f64),
    (second_y, bottom): (f64, f64),
    glow: [u8; 3],
    behind: Option<&str>,
) -> Drawing {
    let face = [49, 49, 52];
    let mut shapes = vec![(at(0.0, 0.0, 224.0, bottom + 5.0), face)];
    for row in 0..(2.0 * bottom - 6.0) as u32 {
        let y = 3.5 + f64::from(row) / SCALE;
        let fraction = (y - 3.5) / (bottom - 3.5);
        let shade = std::array::from_fn(|channel| {
            let start = f64::from(glow[channel]);
            (start + (f64::from(face[channel]) - start) * fraction).round() as u8
        });
        shapes.push((at(first + 6.0, y, 20.0, 0.5), shade));
    }
    shapes.extend([
        (at(6.0, 8.0, first, 10.0), WHITE),
        (at(6.0, second_y, last, 10.0), WHITE),
    ]);
    let mut dialog = boxed(Role::Other, "alert", 2.0, 1.0, 220.0, bottom + 3.0);
    dialog.native = if behind.is_some() {
        "AXSheet"
    } else {
        "alertdialog"
    }
    .to_string();
    let mut elements = Vec::new();
    elements.extend(
        behind.map(|label| boxed(Role::Text, label, first + 6.0, bottom - 4.0, 20.0, 14.0)),
    );
    let mut message = sized_text(words, (4.0, 4.0, 218.0, bottom - 4.0), 13.0);
    message.parent = Some(elements.len());
    elements.extend([dialog, message]);
    Drawing {
        elements,
        picture: painted(224.0, bottom + 5.0, SCALE, &shapes),
    }
}

#[test]
fn an_error_alert_keeps_its_break_over_text_from_the_library() {
    let words = "Could not reach the cloud. dns error: failed to lookup address";
    let board = alert_over_text(words, (159.0, 207.0), (40.0, 54.0), [91, 86, 80], None);
    let shot = alert_over_text(
        words,
        (159.0, 207.0),
        (40.0, 54.0),
        [88, 82, 78],
        Some("Ines Varga Trio"),
    );
    let warnings = warnings_on(Platform::Mac, &board, &shot, 0.0, false);
    assert!(warnings.is_empty(), "{warnings:?}");
}

#[test]
fn an_own_titles_error_alert_keeps_its_break_over_text_from_the_library() {
    let words = "Could not reach the cloud. dns error: failed to lookup address";
    let board = alert_over_text(words, (159.0, 207.0), (40.0, 54.0), [92, 86, 81], None);
    let shot = alert_over_text(
        words,
        (159.0, 207.0),
        (40.0, 54.0),
        [86, 81, 76],
        Some("Ines Varga Trio"),
    );
    let warnings = warnings_on(Platform::Mac, &board, &shot, 0.0, false);
    assert!(warnings.is_empty(), "{warnings:?}");
}

#[test]
fn a_pairing_alert_keeps_its_width_and_break_over_text_from_the_library() {
    let words = "The AirPlay speaker no longer accepts this device.";
    let board = alert_over_text(words, (180.5, 119.5), (24.0, 38.0), [91, 86, 80], None);
    let shot = alert_over_text(
        words,
        (180.0, 119.5),
        (24.0, 38.0),
        [88, 82, 78],
        Some("Glass Harbor"),
    );
    let warnings = warnings_on(Platform::Mac, &board, &shot, 0.0, false);
    assert!(warnings.is_empty(), "{warnings:?}");
}

#[test]
fn neighbouring_glyphs_in_the_sample_rows_leave_text_geometry_unchanged() {
    let drawing = |y, height, above, below| Drawing {
        elements: vec![
            boxed(Role::Text, "Above", 25.0, 16.0, 15.0, 4.0),
            sized_text("Two lines", (20.0, y, 80.0, height), 10.0),
            boxed(Role::Text, "Below", 25.0, 50.0, 15.0, 4.0),
        ],
        picture: painted(
            110.0,
            60.0,
            SCALE,
            &[
                (at(28.0, above, 8.0, 2.0), WHITE),
                (at(40.0, 25.0, 20.0, 5.0), WHITE),
                (at(40.0, 40.0, 15.0, 5.0), WHITE),
                (at(28.0, below, 8.0, 2.0), WHITE),
            ],
        ),
    };
    let board = drawing(24.0, 22.0, 18.0, 50.0);
    let shot = drawing(20.0, 30.0, 17.5, 50.5);
    let (moves, warnings) = places_on(Platform::Mac, &board, &shot, 0.0, false);
    let text = moves.iter().find(|m| m.shot_index == 1).unwrap();
    assert_eq!(text.shift, (0.0, 0.0));
    assert_eq!(
        warnings.iter().map(Warning::sentence).collect::<Vec<_>>(),
        Vec::<String>::new()
    );
}

/// Three radios that touch, the middle one filled with a capsule: the capsule
/// starts and ends half a point apart on the two sides, inside the measured
/// areas of the radios beside it.
#[test]
fn a_neighbouring_radio_s_fill_is_no_part_of_a_radio_s_drawing() {
    let drawing = |boxes: [(f64, f64); 3]| {
        let elements: Vec<Element> = ["Off", "Only me", "Everyone"]
            .into_iter()
            .zip(boxes)
            .map(|(words, (x, width))| boxed(Role::Radio, words, x, 3.0, width, 24.0))
            .collect();
        let capsule = elements[1].bounds;
        Drawing {
            elements,
            picture: painted(
                220.0,
                30.0,
                SCALE,
                &[
                    (capsule, [160, 160, 170]),
                    (at(16.0, 9.0, 22.0, 12.0), WHITE),
                    (at(66.0, 9.0, 48.0, 12.0), WHITE),
                    (at(147.0, 9.0, 52.0, 12.0), WHITE),
                ],
            ),
        }
    };
    let board = drawing([(3.0, 47.5), (50.5, 79.0), (129.5, 86.0)]);
    let shot = drawing([(3.0, 48.0), (51.0, 79.0), (130.0, 86.0)]);
    let warnings = warnings_on(Platform::Gpui, &board, &shot, 0.0, false);
    assert!(warnings.is_empty(), "{warnings:?}");
}

/// A switch whose knob, a child of it, draws past the switch's box: the
/// switch's drawing grows with the knob's.
#[test]
fn a_child_drawn_past_a_control_s_box_is_part_of_the_control_s_drawing() {
    let drawing = |width, knob_end: f64| {
        let mut knob = boxed(Role::Image, "Knob", 80.0, 15.0, knob_end - 80.0, 20.0);
        knob.parent = Some(0);
        let ink = knob.bounds;
        Drawing::new(
            vec![boxed(Role::Toggle, "Sync", 10.0, 10.0, width, 30.0), knob],
            &[None, Some(ink)],
        )
    };
    let board = drawing(110.0, 110.0);
    let shot = drawing(100.0, 120.0);
    let warnings = warnings_on(Platform::Gpui, &board, &shot, 0.0, false);
    assert!(
        warnings.contains(&"“Sync” is 10 pt wider in the shot".to_owned()),
        "{warnings:?}"
    );
}

/// A knob that draws past its switch, the knob's parent: the parent's box
/// hides none of what the knob draws.
#[test]
fn a_parent_s_box_hides_nothing_of_a_child_s_drawing() {
    let drawing = |x: f64| {
        let mut knob = boxed(Role::Image, "Knob", x, 15.0, 110.0 - x, 20.0);
        knob.parent = Some(0);
        Drawing::new(
            vec![boxed(Role::Toggle, "Sync", 10.0, 10.0, 90.0, 30.0), knob],
            &[None, Some(at(80.0, 15.0, 30.0, 20.0))],
        )
    };
    let warnings = warnings_on(Platform::Gpui, &drawing(90.0), &drawing(80.0), 0.0, false);
    assert!(warnings.is_empty(), "{warnings:?}");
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

#[test]
fn a_label_no_element_draws_gives_no_glyph_slack() {
    // A seek bar: the time, a slider an accessibility reader calls
    // "Position", and the duration. The slider draws no glyphs, so its own
    // width and the place of the duration after it keep the tolerance alone.
    let row = |slider_width: f64, end_x: f64| {
        vec![
            boxed(Role::Text, "1:42", 0.0, 4.0, 21.0, 12.5),
            boxed(Role::Slider, "Position", 29.0, 4.0, slider_width, 12.5),
            boxed(Role::Text, "5:03", end_x, 4.0, 21.0, 12.5),
        ]
    };
    assert_eq!(
        warnings_with_slack(row(353.0, 390.0), row(355.5, 390.0), 0.25),
        ["“Position” is 2.5 pt wider in the shot"]
    );
    assert_eq!(
        warnings_with_slack(row(353.0, 390.0), row(353.0, 393.5), 0.25),
        ["“5:03” moved 3.5 pt right in the shot"]
    );
    // The time before the duration still gives it its 4 glyphs' slack, 1 pt
    // past the tolerance.
    assert!(warnings_with_slack(row(353.0, 390.0), row(353.0, 392.0), 0.25).is_empty());
}

#[test]
fn a_title_that_breaks_its_lines_at_other_words_warns_of_its_breaks() {
    // "Check that your other / device shows this code" on the board, "Check
    // that your other device shows / this code" in the shot, centred in one
    // 368 pt box.
    let title = || {
        let mut e = boxed(
            Role::Text,
            "Check that your other device shows this code",
            161.0,
            234.0,
            368.0,
            52.0,
        );
        e.text = Some(TextStyle {
            size: Some(22.0),
            weight: Some(700),
            color: None,
            family: None,
        });
        e
    };
    let drawn = |lines: [(f64, f64); 2], right_shade| Drawing {
        elements: vec![title()],
        picture: painted(
            600.0,
            320.0,
            SCALE,
            &[
                (at(0.0, 0.0, 600.0, 320.0), [72, 74, 74]),
                (at(490.0, 0.0, 110.0, 320.0), right_shade),
                (at(lines[0].0, 238.0, lines[0].1 - lines[0].0, 16.0), WHITE),
                (at(lines[1].0, 264.0, lines[1].1 - lines[1].0, 16.0), WHITE),
            ],
        ),
    };
    let board = drawn([(234.5, 456.5), (227.0, 463.5)], [54, 48, 62]);
    let shot = drawn([(168.0, 522.5), (299.0, 390.0)], [72, 74, 74]);
    assert!(warnings(&board, &shot).contains(
        &"“Check that your other device shows this code” breaks its lines at other words in the shot: they are 222 and 237 pt wide on the board and 355 and 91 pt in the shot"
            .to_string()
    ));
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
        family: None,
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
        family: None,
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

/// android.component.restore-code.shown: the board sets the code in Menlo,
/// the shot in Android's monospaced face.
#[test]
fn a_text_in_a_family_of_another_design_warns() {
    let code = |family: &str| {
        let mut e = note(320.0, 30.0);
        e.text = Some(TextStyle {
            size: Some(12.0),
            weight: Some(400),
            color: None,
            family: Some(family.to_string()),
        });
        vec![e]
    };
    assert_eq!(
        font_warnings(&code("Menlo"), &code("monospace")),
        ["“Shared so they can join.” is set in monospace in the shot and Menlo on the board"]
    );
    assert!(font_warnings(&code("Droid Sans Mono"), &code("monospace")).is_empty());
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

#[test]
fn a_mac_text_whose_shot_gives_no_family_says_its_font_was_not_compared() {
    let family = |family: Option<&str>| {
        let mut e = styled(Some(13.0), Some(400));
        if let Some(style) = e.text.as_mut() {
            style.family = family.map(str::to_string);
        }
        e
    };
    let board = [family(Some("SF Pro"))];
    assert_eq!(
        platform_font_warnings(Platform::Mac, &board, &[family(None)]),
        ["The checker could not read the font of the text “Word” in the shot"]
    );
    assert!(
        platform_font_warnings(Platform::Mac, &board, &[family(Some(".AppleSystemUIFont"))])
            .is_empty()
    );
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

/// One side of a pair whose element <first> draws its glyphs at <ink>, in a
/// frame <width> by <height>, with <after> listed after it.
fn drawn_with(
    first: Element,
    ink: Bounds,
    after: Vec<Element>,
    (width, height): (f64, f64),
) -> Drawing {
    let mut elements = vec![first];
    elements.extend(after);
    Drawing {
        elements,
        picture: painted(width, height, SCALE, &[(ink, WHITE)]),
    }
}

/// <element> with the board reader's <cover>.
fn with_cover(mut element: Element, cover: Cover) -> Element {
    element.cover = cover;
    element
}

#[test]
fn a_text_under_a_sheet_on_the_board_warns_of_no_size() {
    // android.playlists.add-to-playlist: "Second Floor" (56, 592.5,
    // 94.3 x 19) is a track row under the add-to-playlist sheet, whose
    // "New playlist…" row the shot draws 36 pt wider in its box.
    let frame = (412.0, 916.0);
    let text = || boxed(Role::Text, "Second Floor", 56.0, 592.5, 130.3, 19.0);
    let shot = drawn_with(text(), at(56.0, 595.0, 130.3, 14.0), vec![], frame);
    let board = |cover| {
        drawn_with(
            with_cover(text(), cover),
            at(56.0, 595.0, 94.3, 14.0),
            vec![],
            frame,
        )
    };
    assert_eq!(
        warnings(&board(Cover::Clear), &shot),
        ["“Second Floor” is 36 pt wider in the shot"]
    );
    assert!(warnings(&board(Cover::Covered), &shot).is_empty());
}

#[test]
fn a_tile_under_a_snackbar_the_board_lists_after_it_warns_of_no_size() {
    // android.playback.cast-pin.refused-snackbar: the album tile (12, 560,
    // 188 x 234) draws the same on both sides, and the snackbar over its
    // bottom sits lower in the shot, which reads as a tile 3.5 pt taller.
    let frame = (412.0, 916.0);
    let tile = || {
        boxed(
            Role::Button,
            "Long Weekend The Cold Assassins",
            12.0,
            560.0,
            188.0,
            234.0,
        )
    };
    let snackbar = boxed(Role::Other, "Kitchen refuses", 16.0, 776.0, 380.0, 48.0);
    let board = |after| drawn_with(tile(), at(12.0, 560.0, 188.0, 230.5), after, frame);
    let shot = drawn_with(tile(), at(12.0, 560.0, 188.0, 234.0), vec![], frame);
    assert_eq!(
        warnings(&board(vec![]), &shot),
        ["“Long Weekend The Cold Assassins” is 3.5 pt taller in the shot"]
    );
    assert!(warnings(&board(vec![snackbar]), &shot).is_empty());
}

/// A text of `words` that reads `wider` points wider in a shot whose box is
/// `shot_width` points wide, under the lightbox's dimming on the board.
fn assert_dimmed_text_warns_of_no_size(
    words: &str,
    board_box: Bounds,
    shot_width: f64,
    wider: f64,
) {
    let frame = (1000.0, 700.0);
    let (x, y) = (board_box.x, board_box.y);
    let text = |width| boxed(Role::Text, words, x, y, width, 14.0);
    let glyphs = |width| at(x, y + 1.5, width, 11.0);
    let shot = drawn_with(
        text(shot_width),
        glyphs(board_box.width + wider),
        vec![],
        frame,
    );
    let board = |cover| {
        drawn_with(
            with_cover(text(board_box.width), cover),
            glyphs(board_box.width),
            vec![],
            frame,
        )
    };
    assert_eq!(
        warnings_on(Platform::Mac, &board(Cover::Clear), &shot, 0.0, false),
        [format!("“{words}” is {wider} pt wider in the shot")]
    );
    assert!(warnings_on(Platform::Mac, &board(Cover::Covered), &shot, 0.0, false).is_empty());
}

// mac.album.lightbox.no-stored-list: "1959" lies under the lightbox's dimming
// and reads 4.5 pt wider in the shot, whose box is 196 pt wide.
#[test]
fn a_year_under_the_lightbox_dimming_warns_of_no_size() {
    assert_dimmed_text_warns_of_no_size("1959", at(502.0, 449.75, 27.2, 14.0), 196.0, 4.5);
}

// mac.album.credits: "The Cold Assassins" reads 3.5 pt wider under it.
#[test]
fn a_credit_under_the_lightbox_dimming_warns_of_no_size() {
    let board = at(262.0, 433.75, 106.1, 14.0);
    assert_dimmed_text_warns_of_no_size("The Cold Assassins", board, 109.6, 3.5);
}

#[test]
fn a_covered_text_that_moved_keeps_its_place_for_the_region_grid() {
    let frame = (412.0, 916.0);
    let text = |y| boxed(Role::Text, "Second Floor", 56.0, y, 130.0, 19.0);
    let ink = |y| at(56.0, y + 2.0, 94.0, 14.0);
    let board = drawn_with(
        with_cover(text(100.0), Cover::Covered),
        ink(100.0),
        vec![],
        frame,
    );
    let shot = drawn_with(text(140.0), ink(140.0), vec![], frame);
    let (moves, found) = places_on(Platform::Android, &board, &shot, 0.0, false);
    assert!(found.is_empty());
    let placed: Vec<_> = moves.iter().map(|m| (m.by, m.shift)).collect();
    assert_eq!(placed, [((0.0, 40.0), (0.0, 40.0))]);
}

/// gpui.album.edit.drop-tracks, 48 by 48 pt from (336, 400): the remove button
/// under the dialog's scrim is 0.586 pt farther right in the app, and each
/// renderer rounds the icon to its own pixel, a point apart.
#[test]
fn an_icon_under_a_scrim_that_the_app_draws_within_the_tolerance_is_no_region() {
    let drawn = |x, cover, png: &[u8]| Drawing {
        elements: vec![with_cover(
            boxed(Role::Button, "Remove", x, 17.0, 20.0, 20.0),
            cover,
        )],
        picture: Picture::decode(png).unwrap(),
    };
    let board = drawn(
        14.414,
        Cover::Covered,
        include_bytes!("../../tests/fixtures/icon-under-a-scrim-board.png"),
    );
    let shot = drawn(
        15.0,
        Cover::Clear,
        include_bytes!("../../tests/fixtures/icon-under-a-scrim-shot.png"),
    );
    let (moves, found) = places_on(Platform::Gpui, &board, &shot, 0.0, false);
    assert!(found.is_empty());
    let found = |moves: &[Move]| {
        let (board, shot) = (board.side(), shot.side());
        let placement = Measured::of(&board, moves);
        let mask = Mask::default();
        regions(&board, &shot, &[vec![], vec![]], &placement, &mask).len()
    };
    assert_eq!((found(&[]), found(&moves)), (1, 0));
}

#[test]
fn a_covered_slider_that_grew_about_its_middle_has_no_move() {
    let frame = (412.0, 916.0);
    let slider = |y, height| boxed(Role::Slider, "Volume", 56.0, y, 96.0, height);
    let ink = at(56.0, 707.5, 96.0, 5.0);
    let board = drawn_with(
        with_cover(slider(707.5, 5.0), Cover::Covered),
        ink,
        vec![],
        frame,
    );
    let shot = drawn_with(slider(700.0, 20.0), ink, vec![], frame);
    let (moves, warnings) = places_on(Platform::Mac, &board, &shot, 0.0, false);
    assert!(warnings.is_empty());
    let placed: Vec<_> = moves.iter().map(|m| (m.by, m.shift)).collect();
    assert_eq!(placed, [((0.0, 0.0), (0.0, 0.0))]);
}

#[test]
fn a_text_under_pictures_the_shot_lists_after_it_warns_of_no_size() {
    // mac.library.person-pictures.added: the pictures cover the biography's
    // area (345, 366, 595.7 x 96), and the measure reads the pictures, which
    // differ: 15.5 pt shorter in the shot.
    let frame = (1000.0, 700.0);
    let biography = || {
        boxed(
            Role::Text,
            "Juno Vale is a singer and pianist",
            345.0,
            366.0,
            595.7,
            96.0,
        )
    };
    let pictures = boxed(Role::Image, "Pictures", 320.0, 288.0, 448.0, 240.0);
    let board = drawn_with(biography(), at(345.0, 366.0, 595.7, 96.0), vec![], frame);
    let shot = |after| drawn_with(biography(), at(345.0, 366.0, 595.7, 80.5), after, frame);
    let on_mac = |shot: &Drawing| warnings_on(Platform::Mac, &board, shot, 0.0, false);
    assert_eq!(
        on_mac(&shot(vec![])),
        ["“Juno Vale is a singer and pianist” is 15.5 pt shorter in the shot"]
    );
    assert!(on_mac(&shot(vec![pictures])).is_empty());
}

#[test]
fn a_text_the_board_clips_still_warns_of_its_move() {
    // A clipping ancestor or the frame cuts the box, and nothing draws over
    // it: the pixels in the box are the text's own.
    let frame = (420.0, 320.0);
    let text = |x| {
        with_cover(
            boxed(Role::Text, "Track 10", x, 100.0, 51.0, 16.0),
            Cover::Clipped,
        )
    };
    let board = drawn_with(text(300.0), at(300.0, 102.0, 51.0, 12.0), vec![], frame);
    let shot = drawn_with(text(250.0), at(250.0, 102.0, 51.0, 12.0), vec![], frame);
    assert_eq!(
        warnings(&board, &shot),
        ["“Track 10” moved 50 pt left in the shot"]
    );
}

#[test]
fn a_table_column_the_mac_tree_lists_after_its_rows_covers_no_cell() {
    // mac.playback.queue: the shot lists the queue table's AXColumn (780, 208,
    // 420 x 461) after its rows, and "Margins" in a row moved 14 pt down.
    let frame = (1200.0, 760.0);
    let text = |y| boxed(Role::Text, "Margins", 848.0, y, 49.5, 16.0);
    let mut column = boxed(Role::Other, "", 780.0, 208.0, 420.0, 461.0);
    column.native = "AXColumn".to_string();
    let board = drawn_with(text(249.0), at(848.0, 251.0, 49.5, 12.0), vec![], frame);
    let shot = drawn_with(
        text(263.0),
        at(848.0, 265.0, 49.5, 12.0),
        vec![column],
        frame,
    );
    assert_eq!(
        warnings_on(Platform::Mac, &board, &shot, 0.0, false),
        ["“Margins” moved 14 pt down in the shot"]
    );
}

#[test]
fn an_element_of_unknown_role_that_names_nothing_covers_no_text() {
    // mac.component.sheet.nested: the shot lists the clear AppKit view that
    // fills the sheet's group (207, 49, 460 x 142) after the group's texts.
    let frame = (874.0, 240.0);
    let text = |x| boxed(Role::Text, "Content", x, 108.0, 48.5, 16.0);
    let mut fill = element(Role::Other, None, None);
    fill.native = "AXUnknown".to_string();
    fill.bounds = at(207.0, 49.0, 460.0, 142.0);
    let board = drawn_with(text(236.0), at(236.0, 110.0, 48.5, 12.0), vec![], frame);
    let shot = drawn_with(text(250.0), at(250.0, 110.0, 48.5, 12.0), vec![fill], frame);
    assert_eq!(
        warnings_on(Platform::Mac, &board, &shot, 0.0, false),
        ["“Content” moved 14 pt right in the shot"]
    );
}

/// A text of <size> points with <words> at <bounds>.
fn sized_text(words: &str, (x, y, width, height): (f64, f64, f64, f64), size: f64) -> Element {
    let mut e = boxed(Role::Text, words, x, y, width, height);
    e.text = Some(TextStyle {
        size: Some(size),
        weight: None,
        color: None,
        family: None,
    });
    e
}

#[test]
fn a_text_the_boards_frame_cuts_moves_by_its_edge_that_shows() {
    // mac.component.release-details.a-link-under-the-pointer: the board's
    // frame (842 pt wide) cuts "Track 10" to "Tr": board ink x 828.5 to 842,
    // shot ink x 775 to 824.5, so the left edge moved 53.5 pt and the right
    // 17.5, and every text of the column moved 53.5 pt left and 36 pt up.
    let frame = (842.0, 816.0);
    let board = drawn_with(
        sized_text("Track 10", (828.0, 523.0, 51.0, 16.0), 13.0),
        at(828.5, 525.0, 13.5, 12.0),
        vec![],
        frame,
    );
    let shot = drawn_with(
        sized_text("Track 10", (774.5, 487.0, 51.5, 16.0), 13.0),
        at(775.0, 489.0, 49.5, 12.0),
        vec![],
        frame,
    );
    assert_eq!(
        warnings_on(Platform::Mac, &board, &shot, 0.0, false),
        ["“Track 10” moved 53.5 pt left and 36 pt up in the shot"]
    );
}

#[test]
fn a_section_the_boards_frame_cuts_moves_by_its_edge_that_shows() {
    // mac.component.release-details.resting: "Works", a section (364, 383,
    // 704 x 159) that runs past the 842 pt frame. Its ink's left edge moved
    // 53.5 pt, its right 17.5, its top and bottom 36 pt up.
    let frame = (842.0, 816.0);
    let section = |bounds: (f64, f64, f64, f64)| {
        boxed(Role::Other, "Works", bounds.0, bounds.1, bounds.2, bounds.3)
    };
    let board = drawn_with(
        section((364.0, 383.0, 704.0, 159.0)),
        at(370.0, 390.0, 400.0, 140.0),
        vec![],
        frame,
    );
    let shot = drawn_with(
        section((310.5, 347.0, 515.5, 156.0)),
        at(316.5, 354.0, 436.0, 140.0),
        vec![],
        frame,
    );
    assert_eq!(
        warnings_on(Platform::Mac, &board, &shot, 0.0, false),
        ["“Works” moved 53.5 pt left and 36 pt up in the shot"]
    );
}

#[test]
fn a_text_of_several_lines_that_breaks_elsewhere_moves_by_its_leading_edge() {
    // android.component.source-field.bio: the biography's ink starts at x 0
    // on the board and x 16 in the shot, which sets it at 14 pt against 13
    // and breaks its lines at other words, so its right edge moved 2 pt.
    let bio = "Juno Vale is a singer and pianist who writes slow, close songs for voice and piano.";
    let frame = (412.0, 54.0);
    let board = drawn_with(
        sized_text(bio, (0.0, 24.0, 357.2, 30.0), 13.0),
        at(0.0, 27.0, 355.0, 24.0),
        vec![],
        frame,
    );
    let shot = drawn_with(
        sized_text(bio, (16.0, 25.5, 380.0, 36.4), 14.0),
        at(16.0, 28.0, 341.0, 25.0),
        vec![],
        frame,
    );
    // Android rounds each glyph's advance to half a pixel: a quarter point
    // at scale 2.
    assert_eq!(
        warnings_on(Platform::Android, &board, &shot, 0.25, false),
        [format!("“{bio}” moved 16 pt right in the shot")]
    );
}

#[test]
fn a_text_of_several_lines_whose_edges_move_apart_is_resized_and_not_moved() {
    // A centred text that breaks its lines elsewhere: its edges move apart
    // about its middle.
    let words = "A centred text of two lines";
    let frame = (420.0, 320.0);
    let text = || sized_text(words, (50.0, 100.0, 300.0, 40.0), 13.0);
    let board = drawn_with(text(), at(80.0, 102.0, 240.0, 36.0), vec![], frame);
    let shot = drawn_with(text(), at(70.0, 102.0, 260.0, 36.0), vec![], frame);
    assert_eq!(
        warnings_on(Platform::Android, &board, &shot, 0.0, false),
        [format!("“{words}” is 20 pt wider in the shot")]
    );
}

/// mac.component.transfer-summary.default: the dot between "2 queued to
/// upload" and "4 stored" has matching boxes (9.98 pt and 10 pt), and the
/// area measured on each side is their union, which on the board reaches
/// the first pixels of "4 stored", whose board box starts 0.7 pt before the
/// shot's. The neighbour's glyph is no part of the dot's drawing.
#[test]
fn a_neighbour_s_glyph_inside_the_measured_area_is_no_part_of_the_drawing() {
    let texts = |dot: f64, dot_width: f64, next: f64| {
        vec![
            boxed(Role::Text, "·", dot, 16.75, dot_width, 14.0),
            boxed(Role::Text, "4 stored", next, 16.75, 45.6, 14.0),
        ]
    };
    let board = Drawing::new(
        texts(196.79, 9.98, 206.77),
        &[
            Some(at(201.0, 22.5, 1.5, 1.5)),
            Some(at(207.0, 19.0, 4.0, 8.5)),
        ],
    );
    let shot = Drawing::new(
        texts(197.5, 10.0, 207.5),
        &[
            Some(at(201.5, 22.5, 2.0, 1.5)),
            Some(at(208.0, 19.0, 4.0, 8.5)),
        ],
    );
    assert_eq!(warnings(&board, &shot), Vec::<String>::new());
}

/// mac.settings.import.discogs-info: the link "get your free API key"
/// lies in the box of its sentence, and its last glyph draws past the
/// link's board box. The sentence around the link hides none of the
/// link's own drawing.
#[test]
fn the_sentence_around_a_link_hides_none_of_the_link_s_drawing() {
    let texts = |link: f64, link_width: f64, sentence_width: f64| {
        vec![
            boxed(
                Role::Text,
                "To connect, get your free API key.",
                198.0,
                246.0,
                sentence_width,
                16.0,
            ),
            boxed(
                Role::Link,
                "get your free API key",
                link,
                246.5,
                link_width,
                15.0,
            ),
        ]
    };
    let board = Drawing::new(
        texts(272.6, 125.1, 203.5),
        &[None, Some(at(273.0, 249.0, 127.5, 10.0))],
    );
    let shot = Drawing::new(
        texts(273.7, 126.9, 280.0),
        &[None, Some(at(273.5, 249.0, 127.5, 10.0))],
    );
    assert_eq!(warnings(&board, &shot), Vec::<String>::new());
}

/// One side with <elements> in a frame 402 pt wide and 600 pt high, which
/// draws <shapes>.
fn phone(elements: Vec<Element>, shapes: &[(Bounds, [u8; 3])]) -> Drawing {
    Drawing {
        elements,
        picture: painted(402.0, 600.0, SCALE, shapes),
    }
}

/// ios.component.lightbox.one-image: the image fills y 59 to 461 from edge
/// to edge, its bottom rows, from y 452, unlike the page, and "front.jpg"
/// under it has the box <text> and glyphs <glyphs> wide.
fn lightbox((x, y, width, height): (f64, f64, f64, f64), glyphs: f64) -> Drawing {
    let image = boxed(Role::Image, "Cover", 0.0, 59.0, 402.0, 402.0);
    let art = (at(0.0, 452.0, 402.0, 9.0), [180, 90, 60]);
    phone(
        vec![image, boxed(Role::Text, "front.jpg", x, y, width, height)],
        &[art, (at(201.0 - glyphs / 2.0, 467.0, glyphs, 9.0), WHITE)],
    )
}

#[test]
fn a_neighbour_s_strip_is_left_out_of_both_sides_of_a_text_under_an_image() {
    // The board boxes the text by its glyphs, the shot by the bar below the
    // image, which reaches 9 pt up into the image.
    let board = lightbox((176.8, 464.7, 48.3, 14.3), 47.5);
    let shot = lightbox((0.0, 452.0, 402.0, 68.0), 47.5);
    assert_eq!(
        warnings_on(Platform::Ios, &board, &shot, 0.0, false),
        Vec::<String>::new()
    );
}

#[test]
fn glyphs_that_grew_in_a_large_box_over_a_neighbour_still_warn() {
    let board = lightbox((176.8, 464.7, 48.3, 14.3), 47.5);
    let shot = lightbox((0.0, 452.0, 402.0, 68.0), 60.0);
    assert_eq!(
        warnings_on(Platform::Ios, &board, &shot, 0.0, false),
        ["“front.jpg” is 12.5 pt wider in the shot"]
    );
}

#[test]
fn a_neighbour_s_strip_is_left_out_of_both_sides_of_a_row_under_a_bar() {
    // ios.playlists.playlist.scrolled-no-picture: the shot's box of the first
    // track row reaches 6 pt up under the bar, whose Back button draws down
    // to y 90.
    let playlist = |y: f64, height: f64| {
        let elements = vec![
            boxed(Role::Button, "Back", 16.0, 50.0, 44.0, 44.0),
            boxed(Role::Text, "Road Trip", 150.0, 62.0, 100.0, 32.0),
            boxed(Role::Button, "Options", 342.0, 62.0, 44.0, 44.0),
            boxed(Role::Button, "Opening Track", 16.0, y, 370.0, height),
        ];
        phone(
            elements,
            &[
                (at(30.0, 74.0, 12.0, 16.0), WHITE),
                (at(170.0, 70.0, 60.0, 14.0), WHITE),
                (at(356.0, 76.0, 16.0, 8.0), WHITE),
                (at(20.0, 106.0, 200.0, 26.0), WHITE),
            ],
        )
    };
    let (board, shot) = (playlist(94.0, 44.0), playlist(88.0, 56.0));
    assert_eq!(
        warnings_on(Platform::Ios, &board, &shot, 0.0, false),
        Vec::<String>::new()
    );
}

#[test]
fn a_neighbour_s_strip_is_left_out_of_both_sides_of_a_message_over_a_tile() {
    // mac.playlists.delete: the box of the alert's message overlaps the box of
    // an album tile's button behind the alert, which draws nothing there. The
    // message draws to x 690 on both sides, past the board's box of it and
    // inside the shot's.
    let alert = |x: f64, y: f64, width: f64, height: f64| {
        drawn_with(
            boxed(Role::Button, "Road Trip", 542.0, 212.0, 216.0, 216.0),
            at(492.0, 393.0, 198.0, 30.0),
            vec![boxed(Role::Text, "Delete?", x, y, width, height)],
            (1000.0, 700.0),
        )
    };
    let board = alert(492.0, 389.0, 190.3, 48.0);
    let shot = alert(491.0, 388.0, 218.0, 50.0);
    assert_eq!(
        warnings_on(Platform::Mac, &board, &shot, 0.0, false),
        Vec::<String>::new()
    );
}

/// A text "Name" in a box <width> wide that draws 60 pt of glyphs, past a
/// 50 pt box, and <neighbour>, listed before it and drawing nothing of its
/// own.
fn beside_name(neighbour: Element, width: f64) -> Drawing {
    let mut name = boxed(Role::Text, "Name", 100.0, 100.0, width, 14.0);
    name.parent = neighbour.parent;
    Drawing::new(
        vec![neighbour, name],
        &[None, Some(at(100.0, 102.0, 60.0, 10.0))],
    )
}

#[test]
fn a_neighbour_whose_box_holds_the_element_on_one_side_hides_nothing_on_either() {
    // The group's box holds the board's 50 pt box of the text and not the
    // shot's 70 pt one.
    let group = || boxed(Role::Other, "Group", 90.0, 90.0, 75.0, 40.0);
    let (board, shot) = (beside_name(group(), 50.0), beside_name(group(), 70.0));
    assert_eq!(warnings(&board, &shot), Vec::<String>::new());
}

#[test]
fn an_element_inside_the_measured_one_on_one_side_hides_nothing_on_either() {
    // The board's list puts the badge inside the text, and the shot's list
    // puts it beside the text.
    let badge = boxed(Role::Image, "Badge", 150.0, 100.0, 10.0, 14.0);
    let mut board = beside_name(badge.clone(), 50.0);
    board.elements.swap(0, 1);
    board.elements[1].parent = Some(0);
    let mut shot = beside_name(badge, 70.0);
    shot.elements.swap(0, 1);
    assert_eq!(warnings(&board, &shot), Vec::<String>::new());
}

#[test]
fn a_menu_s_edge_beside_a_text_is_no_part_of_the_text_on_either_side() {
    // gpui.history.page.track-menu: the shot's box of the duration runs under
    // the open menu, and the board's hugs the digits beside it. The board's box
    // of the names under the menu runs on below the digits, and the shot's ends
    // under the menu. The fixtures are the board and the shot from (1000, 424),
    // 128 by 40 pt.
    let texts = |names_width, duration: Bounds| {
        let names = "The Cold Assassins, Paper Lanterns";
        vec![
            boxed(Role::Text, names, -92.0, 22.0, names_width, 14.0),
            Element {
                bounds: duration,
                ..element(Role::Text, Some("5:01"), None)
            },
        ]
    };
    let mut on_board = texts(195.984375, at(88.5390625, 13.0, 25.4609375, 14.0));
    on_board[0].cover = Cover::Covered;
    on_board.push(Element {
        native: "menu".to_string(),
        bounds: at(-80.0, -194.0, 167.296875, 226.0),
        ..element(Role::Other, None, None)
    });
    let board = Drawing {
        elements: on_board,
        picture: Picture::decode(include_bytes!(
            "../../tests/fixtures/text-beside-menu-board.png"
        ))
        .unwrap(),
    };
    let shot = Drawing {
        elements: texts(104.5, at(82.0, 13.0, 32.0, 14.0)),
        picture: Picture::decode(include_bytes!(
            "../../tests/fixtures/text-beside-menu-shot.png"
        ))
        .unwrap(),
    };
    assert_eq!(
        warnings_on(Platform::Gpui, &board, &shot, 0.0, false),
        Vec::<String>::new()
    );
}

/// gpui.library.person.scrolled: three rows of a list from <y> down, the first
/// one selected and filled with <fill>, each drawing a picture and a name on
/// the page.
fn list_rows(y: f64, fill: [u8; 3], name_width: f64) -> Drawing {
    let row =
        |label: &str, index: f64| boxed(Role::Button, label, 8.0, y + index * 60.0, 304.0, 60.0);
    let elements = vec![
        row("Juno Vale", 0.0),
        row("Mara Quill", 1.0),
        row("Northlight String Quartet", 2.0),
    ];
    let mut shapes = vec![
        (at(0.0, 0.0, 420.0, 320.0), [17, 17, 27]),
        (at(8.0, (y * SCALE).round() / SCALE, 304.0, 60.0), fill),
    ];
    for row in &elements {
        shapes.extend([
            (at(16.0, row.bounds.y + 8.0, 44.0, 44.0), WHITE),
            (at(72.0, row.bounds.y + 24.0, name_width, 12.0), WHITE),
        ]);
    }
    Drawing {
        elements,
        picture: painted(420.0, 320.0, SCALE, &shapes),
    }
}

#[test]
fn a_row_below_the_selected_one_is_measured_against_the_page_on_both_sides() {
    let board = list_rows(7.0234375, [48, 35, 50], 62.0);
    let shot = list_rows(6.5, [49, 36, 50], 62.0);
    assert_eq!(
        warnings_on(Platform::Gpui, &board, &shot, 0.0, false),
        Vec::<String>::new()
    );
}

#[test]
fn a_row_below_the_selected_one_that_draws_wider_warns() {
    let board = list_rows(7.0234375, [48, 35, 50], 62.0);
    let shot = list_rows(6.5, [49, 36, 50], 72.0);
    let found = warnings_on(Platform::Gpui, &board, &shot, 0.0, false);
    assert!(
        found.contains(&"“Mara Quill” is 10 pt wider in the shot".to_owned()),
        "{found:?}"
    );
}

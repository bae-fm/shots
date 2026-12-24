use super::*;
use crate::compare::ink::tests::painted;
use crate::compare::normalize::{entries, tests::element};
use crate::shots::Picture;
use drawing::element_list::{Cover, Element, TextStyle};

/// A text 200 by 20 pt at (10, 10) whose glyphs are a bar <ink> pt² in area,
/// in a 220 by 40 pt picture at 3 pixels a point.
fn drawn(ink: f64) -> Picture {
    painted(
        220.0,
        40.0,
        3.0,
        &[(
            Bounds {
                x: 20.0,
                y: 15.0,
                width: ink / 10.0,
                height: 10.0,
            },
            [240, 240, 240],
        )],
    )
}

fn text(weight: Option<u32>) -> Element {
    Element {
        bounds: Bounds {
            x: 10.0,
            y: 10.0,
            width: 200.0,
            height: 20.0,
        },
        text: weight.map(|weight| TextStyle {
            size: None,
            weight: Some(weight),
            color: None,
            family: None,
        }),
        ..element(Role::Text, Some("Could not reach the cloud."), None)
    }
}

fn found(board_ink: f64, shot_ink: f64, shot_weight: Option<u32>) -> Vec<String> {
    found_on(Platform::Ios, board_ink, shot_ink, shot_weight)
}

fn found_on(
    platform: Platform,
    board_ink: f64,
    shot_ink: f64,
    shot_weight: Option<u32>,
) -> Vec<String> {
    found_with_unshot(
        platform,
        (&drawn(board_ink), text(Some(600))),
        (&drawn(shot_ink), text(shot_weight), &[]),
    )
}

/// The ink-weight sentences of a board text and a shot text, each with the
/// picture that draws it.
fn found_in(board: (&Picture, Element), shot: (&Picture, Element)) -> Vec<String> {
    found_with_unshot(Platform::Ios, board, (shot.0, shot.1, &[]))
}

/// The ink-weight sentences as [`found_in`] gives them, where the shot's
/// picture draws the areas <unshot> that the board's does not.
fn found_with_unshot(
    platform: Platform,
    (board_picture, board_text): (&Picture, Element),
    (shot_picture, shot_text, unshot): (&Picture, Element, &[Bounds]),
) -> Vec<String> {
    let (board_list, shot_list) = ([board_text], [shot_text]);
    let pairs = [(
        entries(&board_list)[0].clone(),
        entries(&shot_list)[0].clone(),
    )];
    warnings(
        platform,
        &Side {
            elements: &board_list,
            picture: board_picture,
            scale: 3.0,
            unshot: &[],
            animated: &[],
            pictures: &[],
            slots: &[],
        },
        &Side {
            elements: &shot_list,
            picture: shot_picture,
            scale: 3.0,
            unshot,
            animated: &[],
            pictures: &[],
            slots: &[],
        },
        &pairs,
    )
    .iter()
    .map(Warning::sentence)
    .collect()
}

#[test]
fn a_semibold_board_text_the_shot_draws_regular_warns() {
    // "Synced" at 11 points, SF: semibold has 1.38 times the ink of regular.
    assert_eq!(
        found(1380.0, 1000.0, None),
        [
            "“Could not reach the cloud.” draws lighter in the shot than at weight 600 on the board: the board's glyphs carry 1.38 times its ink"
        ]
    );
}

#[test]
fn an_ios_text_at_the_board_s_weight_does_not_warn() {
    // "Restore on launch" at 0.967 and "Add library" at 1.016, the farthest
    // two readings of one weight.
    assert_eq!(found(967.0, 1000.0, None), Vec::<String>::new());
    assert_eq!(found(1016.0, 1000.0, None), Vec::<String>::new());
}

#[test]
fn an_ios_text_one_weight_lighter_than_the_board_warns() {
    // SF's bold has 1.13 times the ink of semibold.
    assert_eq!(found(1130.0, 1000.0, None).len(), 1);
}

#[test]
fn an_ios_text_one_weight_heavier_than_the_board_warns() {
    assert_eq!(
        found(885.0, 1000.0, None),
        [
            "“Could not reach the cloud.” draws heavier in the shot than at weight 600 on the board: the board's glyphs carry 0.88 times its ink"
        ]
    );
}

#[test]
fn an_android_text_at_the_board_s_weight_does_not_warn() {
    // The seek bar's clock, Roboto on both sides: "5:03" at 0.987 and "4:41"
    // at 1.009.
    assert_eq!(
        found_on(Platform::Android, 987.0, 1000.0, None),
        Vec::<String>::new()
    );
    assert_eq!(
        found_on(Platform::Android, 1009.0, 1000.0, None),
        Vec::<String>::new()
    );
}

#[test]
fn an_android_text_one_weight_heavier_than_the_board_warns() {
    // Roboto's glyphs of "5:03": regular has 0.80 times the area of medium,
    // and semibold 0.93 times the area of bold, its two closest weights.
    assert_eq!(
        found_on(Platform::Android, 800.0, 1000.0, None),
        [
            "“Could not reach the cloud.” draws heavier in the shot than at weight 600 on the board: the board's glyphs carry 0.80 times its ink"
        ]
    );
    assert_eq!(found_on(Platform::Android, 931.0, 1000.0, None).len(), 1);
}

#[test]
fn an_android_text_one_weight_lighter_than_the_board_warns() {
    assert_eq!(
        found_on(Platform::Android, 1000.0, 800.0, None),
        [
            "“Could not reach the cloud.” draws lighter in the shot than at weight 600 on the board: the board's glyphs carry 1.25 times its ink"
        ]
    );
    assert_eq!(found_on(Platform::Android, 1000.0, 931.0, None).len(), 1);
}

#[test]
fn a_shot_that_gives_a_weight_is_left_to_the_font_check() {
    assert_eq!(found(1047.0, 647.0, Some(400)), Vec::<String>::new());
}

#[test]
fn a_text_on_a_gradient_is_not_compared() {
    // ios.welcome.libraries: "Your music, everywhere" on a gradient, whose
    // levels the measure would count as ink.
    let mut shapes: Vec<(Bounds, [u8; 3])> = (0..20)
        .map(|step| {
            let level = 40 + 3 * step as u8;
            (
                Bounds {
                    x: 10.0 + 10.0 * f64::from(step),
                    y: 10.0,
                    width: 10.0,
                    height: 20.0,
                },
                [level, level, level + 8],
            )
        })
        .collect();
    shapes.push((
        Bounds {
            x: 20.0,
            y: 15.0,
            width: 64.7,
            height: 10.0,
        },
        [240, 240, 240],
    ));
    let gradient = painted(220.0, 40.0, 3.0, &shapes);
    assert!(found_in((&drawn(1047.0), text(Some(600))), (&gradient, text(None))).is_empty());
}

#[test]
fn a_text_the_picture_s_edge_cuts_is_not_compared() {
    // ios.component.edit-section.section: the shot's "Linked to" runs past
    // the picture's bottom edge.
    let mut cut = text(None);
    cut.bounds.y = 25.0;
    assert!(found_in((&drawn(1047.0), text(Some(600))), (&drawn(647.0), cut)).is_empty());
}

#[test]
fn a_text_whose_boxes_differ_in_size_is_not_compared() {
    // ios.album.rate: the shot's "Rate" box spans its row, 179 pt against
    // the board's 26.
    let mut wide = text(None);
    wide.bounds.width = 180.0;
    wide.bounds.x = 30.0;
    assert!(found_in((&drawn(1047.0), text(Some(600))), (&drawn(647.0), wide)).is_empty());
}

#[test]
fn a_text_something_draws_over_is_not_compared() {
    // A sheet over the board's text: its box shows the sheet's pixels.
    let covered = Element {
        cover: Cover::Covered,
        ..text(Some(600))
    };
    assert!(found_in((&drawn(1047.0), covered), (&drawn(647.0), text(None))).is_empty());
}

#[test]
fn an_area_the_board_does_not_draw_counts_as_no_ink() {
    // The shot draws a bar of 300 pt² inside the text's box where the board
    // draws nothing (a caret, a keyboard), which would make 1.01 read as 0.76.
    let bar = Bounds {
        x: 150.0,
        y: 12.0,
        width: 30.0,
        height: 10.0,
    };
    let shot = painted(
        220.0,
        40.0,
        3.0,
        &[
            (
                Bounds {
                    x: 20.0,
                    y: 15.0,
                    width: 91.4,
                    height: 10.0,
                },
                [240, 240, 240],
            ),
            (bar, [240, 240, 240]),
        ],
    );
    assert!(
        found_with_unshot(
            Platform::Ios,
            (&drawn(920.0), text(Some(600))),
            (&shot, text(None), &[bar])
        )
        .is_empty()
    );
}

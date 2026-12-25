use super::*;
use crate::compare::caret::tests::{PINK, field as caret_field};
use crate::compare::ink::tests::{FILL, at, painted};
use crate::compare::normalize::tests::element;
use crate::shots::Picture;
use drawing::element_list::{Element, Role};

fn regions(board: &Side, shot: &Side, placement: &Measured, mask: Option<&Mask>) -> Vec<Region> {
    use crate::compare::normalize::{entries_in, text_indices};
    let texts = [board, shot].map(|side| text_indices(&entries_in(side.elements, side.size())));
    super::regions(
        board,
        shot,
        &texts,
        placement,
        mask.unwrap_or(&Mask::default()),
    )
}

/// No element moved: every point compared in place.
static IN_PLACE: Measured = Measured {
    columns: 0,
    rows: 0,
    at: Vec::new(),
    shot: Vec::new(),
    groups: Vec::new(),
};

const GREY: [u8; 3] = [40, 40, 48];
const WHITE: [u8; 3] = [240, 240, 240];

/// A `width` by `height` pixel picture of grey with white squares at the
/// given pixel rectangles (x, y, size).
fn picture(width: u32, height: u32, squares: &[(u32, u32, u32)]) -> Picture {
    let mut pixels = Vec::new();
    for y in 0..height {
        for x in 0..width {
            let inside = squares
                .iter()
                .any(|(sx, sy, n)| x >= *sx && x < sx + n && y >= *sy && y < sy + n);
            let [r, g, b] = if inside { WHITE } else { GREY };
            pixels.extend([r, g, b, 255]);
        }
    }
    Picture {
        width,
        height,
        pixels,
    }
}

fn side<'a>(elements: &'a [Element], picture: &'a Picture, scale: f64) -> Side<'a> {
    Side {
        elements,
        picture,
        scale,
        unshot: &[],
        animated: &[],
        pictures: &[],
        slots: &[],
    }
}

/// Like `picture`, with the given grey in place of the usual one.
fn picture_on(grey: [u8; 3], width: u32, height: u32, squares: &[(u32, u32, u32)]) -> Picture {
    let mut picture = picture(width, height, squares);
    for pixel in picture.pixels.as_chunks_mut::<4>().0 {
        if pixel[..3] == GREY {
            pixel[..3].copy_from_slice(&grey);
        }
    }
    picture
}

/// A shade of the grey that differs from it by a few levels and draws a
/// colour difference past the tolerance.
const SLIGHTLY_OFF: [u8; 3] = [40, 40, 54];

#[test]
fn a_colour_off_by_a_few_levels_under_the_same_ink_marks_no_region() {
    let board = picture(64, 64, &[(20, 20, 8)]);
    let shot = picture_on(SLIGHTLY_OFF, 64, 64, &[(20, 20, 8)]);
    let colour = crate::compare::colour::rgb_delta(GREY, SLIGHTLY_OFF);
    assert!(colour > 3.0, "the test needs a difference past 3: {colour}");
    let found = regions(
        &side(&[], &board, 1.0),
        &side(&[], &shot, 1.0),
        &IN_PLACE,
        None,
    );
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn the_same_square_with_differently_antialiased_edges_marks_no_region() {
    let edge = |grey: u8| {
        let mut picture = picture(64, 64, &[(20, 20, 12)]);
        for y in 20..32_usize {
            for x in 20..32_usize {
                if x == 20 || x == 31 || y == 20 || y == 31 {
                    let at = (y * 64 + x) * 4;
                    picture.pixels[at..at + 3].fill(grey);
                }
            }
        }
        picture
    };
    let (board, shot) = (edge(80), edge(200));
    let found = regions(
        &side(&[], &board, 1.0),
        &side(&[], &shot, 1.0),
        &IN_PLACE,
        None,
    );
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn a_one_pixel_move_at_two_pixels_to_the_point_marks_no_region() {
    let board = picture(128, 128, &[(41, 40, 16)]);
    let shot = picture(128, 128, &[(42, 40, 16)]);
    let found = regions(
        &side(&[], &board, 2.0),
        &side(&[], &shot, 2.0),
        &IN_PLACE,
        None,
    );
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn a_move_of_one_point_marks_no_region() {
    // At 2 pixels to the point, two pixels are one point: two renderers draw
    // the same ink that far apart.
    let board = picture(128, 128, &[(41, 40, 16)]);
    let shot = picture(128, 128, &[(43, 40, 16)]);
    let found = regions(
        &side(&[], &board, 2.0),
        &side(&[], &shot, 2.0),
        &IN_PLACE,
        None,
    );
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn a_shape_drawn_a_point_larger_marks_no_region() {
    // A glyph or corner one renderer draws heavier or rounder: the shot's
    // square reaches two pixels, one point, past the board's on each side.
    let board = picture(128, 128, &[(42, 42, 12)]);
    let shot = picture(128, 128, &[(40, 40, 16)]);
    let found = regions(
        &side(&[], &board, 2.0),
        &side(&[], &shot, 2.0),
        &IN_PLACE,
        None,
    );
    assert!(found.is_empty(), "{found:?}");
}

/// The regions of a board with a square and a shot with the square moved
/// three pixels across, a point and a half at 2 pixels to the point, over the
/// background `grey`.
fn moved_past_one_point(grey: [u8; 3]) -> Vec<Region> {
    let board = picture(128, 128, &[(41, 40, 16)]);
    let shot = picture_on(grey, 128, 128, &[(44, 40, 16)]);
    regions(
        &side(&[], &board, 2.0),
        &side(&[], &shot, 2.0),
        &IN_PLACE,
        None,
    )
}

#[test]
fn a_move_past_one_point_marks_its_region() {
    let found = moved_past_one_point(GREY);
    assert_eq!(found.len(), 1, "{found:?}");
}

#[test]
fn a_move_past_one_point_over_a_background_a_few_levels_off_marks_its_region() {
    let found = moved_past_one_point(SLIGHTLY_OFF);
    assert_eq!(found.len(), 1, "{found:?}");
}

#[test]
fn another_word_in_the_same_box_marks_its_region() {
    // Strokes three pixels wide, as a 13 pt glyph's are at 2 pixels to the
    // point: the board's word has three, the shot's five, in the same box.
    let strokes = |at: &[u32]| {
        let mut picture = picture(128, 128, &[]);
        for &x in at {
            for y in 40..60_usize {
                for dx in 0..3 {
                    let i = (y * 128 + x as usize + dx) * 4;
                    picture.pixels[i..i + 3].copy_from_slice(&WHITE);
                }
            }
        }
        picture
    };
    let board = strokes(&[40, 52, 64]);
    let shot = strokes(&[40, 46, 52, 58, 64]);
    let found = regions(
        &side(&[], &board, 2.0),
        &side(&[], &shot, 2.0),
        &IN_PLACE,
        None,
    );
    assert_eq!(found.len(), 1, "{found:?}");
}

#[test]
fn the_same_shape_in_another_colour_marks_its_region() {
    let board = picture(128, 128, &[(40, 40, 16)]);
    let mut shot = picture(128, 128, &[(40, 40, 16)]);
    for pixel in shot.pixels.as_chunks_mut::<4>().0 {
        if pixel[..3] == WHITE {
            pixel[..3].copy_from_slice(&[240, 120, 120]);
        }
    }
    let found = regions(
        &side(&[], &board, 2.0),
        &side(&[], &shot, 2.0),
        &IN_PLACE,
        None,
    );
    assert_eq!(found.len(), 1, "{found:?}");
}

#[test]
fn equal_pictures_have_no_regions() {
    let p = picture(64, 64, &[(20, 20, 8)]);
    assert!(regions(&side(&[], &p, 1.0), &side(&[], &p, 1.0), &IN_PLACE, None).is_empty());
}

#[test]
fn a_changed_icon_marks_its_cell() {
    let board = picture(64, 64, &[(20, 20, 8)]);
    let shot = picture(64, 64, &[]);
    let found = regions(
        &side(&[], &board, 1.0),
        &side(&[], &shot, 1.0),
        &IN_PLACE,
        None,
    );
    assert_eq!(found.len(), 1);
    assert_eq!(
        found[0].bounds,
        Bounds {
            x: 16.0,
            y: 16.0,
            width: 16.0,
            height: 16.0
        }
    );
    assert!(found[0].delta > 3.0);
}

#[test]
fn neighbouring_cells_merge_into_one_rectangle() {
    let board = picture(64, 64, &[(10, 20, 10), (30, 20, 10)]);
    let shot = picture(64, 64, &[]);
    let found = regions(
        &side(&[], &board, 1.0),
        &side(&[], &shot, 1.0),
        &IN_PLACE,
        None,
    );
    assert_eq!(found.len(), 1);
    assert_eq!(
        found[0].bounds,
        Bounds {
            x: 0.0,
            y: 16.0,
            width: 48.0,
            height: 16.0
        }
    );
}

#[test]
fn cells_apart_are_separate_regions() {
    let board = picture(64, 64, &[(2, 2, 8), (50, 50, 8)]);
    let shot = picture(64, 64, &[]);
    let found = regions(
        &side(&[], &board, 1.0),
        &side(&[], &shot, 1.0),
        &IN_PLACE,
        None,
    );
    assert_eq!(found.len(), 2);
}

/// An element of `role` whose box is the square of `size` at (`at`, `at`).
fn boxed(role: Role, at: f64, size: f64) -> Element {
    let mut boxed = element(role, Some("Go"), None);
    boxed.bounds = Bounds {
        x: at,
        y: at,
        width: size,
        height: size,
    };
    boxed
}

/// The regions of a square that only the board draws, inside a control of
/// `role` that fills both pictures.
fn regions_inside(role: Role) -> Vec<Region> {
    let board = picture(64, 64, &[(20, 20, 8)]);
    let shot = picture(64, 64, &[]);
    let list = [boxed(role, 0.0, 64.0)];
    regions(
        &side(&list, &board, 1.0),
        &side(&list, &shot, 1.0),
        &IN_PLACE,
        None,
    )
}

#[test]
fn a_difference_inside_a_button_with_no_text_there_marks_its_region() {
    let found = regions_inside(Role::Button);
    assert_eq!(found.len(), 1, "{found:?}");
}

#[test]
fn a_difference_inside_a_field_with_no_text_there_marks_its_region() {
    let found = regions_inside(Role::Field);
    assert_eq!(found.len(), 1, "{found:?}");
}

#[test]
fn a_difference_inside_a_text_box_in_a_control_is_left_to_the_text_checks() {
    let board = picture(64, 64, &[(20, 20, 8), (50, 50, 8)]);
    let shot = picture(64, 64, &[]);
    let list = [
        boxed(Role::Button, 0.0, 64.0),
        boxed(Role::Text, 18.0, 12.0),
    ];
    let found = regions(
        &side(&list, &board, 1.0),
        &side(&list, &shot, 1.0),
        &IN_PLACE,
        None,
    );
    let [only] = found.as_slice() else {
        panic!("one region, away from the text: {found:?}");
    };
    assert_eq!((only.bounds.x, only.bounds.y), (48.0, 48.0));
}

#[test]
fn a_text_folded_into_a_named_control_is_compared() {
    let board = picture(64, 64, &[(20, 20, 8)]);
    let shot = picture(64, 64, &[]);
    let mut text = boxed(Role::Text, 18.0, 12.0);
    text.parent = Some(0);
    let list = [boxed(Role::Button, 0.0, 64.0), text];
    let found = regions(
        &side(&list, &board, 1.0),
        &side(&list, &shot, 1.0),
        &IN_PLACE,
        None,
    );
    assert_eq!(found.len(), 1, "{found:?}");
}

#[test]
fn an_image_element_is_compared() {
    let board = picture(64, 64, &[(20, 20, 8)]);
    let shot = picture(64, 64, &[]);
    let mut image = element(Role::Image, Some("Cover"), None);
    image.bounds = Bounds {
        x: 10.0,
        y: 10.0,
        width: 40.0,
        height: 40.0,
    };
    let list = [image];
    let found = regions(
        &side(&list, &board, 1.0),
        &side(&list, &shot, 1.0),
        &IN_PLACE,
        None,
    );
    assert_eq!(found.len(), 1);
}

/// The placement of a board whose element at <at> the shot draws moved by
/// <by>, past the tolerance, and of no other element.
fn one_moved(board: &Side, at: Bounds, by: (f64, f64)) -> Measured {
    measured(board, at, by, by)
}

/// The placement of a board whose element at <at> the shot draws <shift>
/// away, a move whose warning gives <by>, and of no other element.
fn measured(board: &Side, at: Bounds, by: (f64, f64), shift: (f64, f64)) -> Measured {
    let shot = Bounds {
        x: at.x + shift.0,
        y: at.y + shift.1,
        ..at
    };
    Measured::of(
        board,
        &[Move {
            board: at,
            shot,
            shot_index: 0,
            by,
            shift: Some(shift),
        }],
    )
}

const SQUARE_AT_16: Bounds = Bounds {
    x: 16.0,
    y: 16.0,
    width: 16.0,
    height: 16.0,
};

#[test]
fn a_moved_element_is_compared_where_the_shot_draws_it_and_pictures_by_their_scale() {
    // The board's square at (20, 20) pt; the shot draws its element 4 pt
    // right and 4 pt down at two pixels to the point.
    let board = picture(64, 64, &[(20, 20, 8)]);
    let shot = picture(128, 128, &[(48, 48, 16)]);
    let board = side(&[], &board, 1.0);
    let placement = one_moved(&board, SQUARE_AT_16, (4.0, 4.0));
    let found = regions(&board, &side(&[], &shot, 2.0), &placement, None);
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn what_stayed_beside_a_moved_element_is_compared_where_it_is() {
    // The element's square moves 4 pt right and down, and the square at
    // (44, 44) pt, of no element, stays.
    let board = picture(64, 64, &[(20, 20, 8), (44, 44, 8)]);
    let shot = picture(64, 64, &[(24, 24, 8), (44, 44, 8)]);
    let board = side(&[], &board, 1.0);
    let placement = one_moved(&board, SQUARE_AT_16, (4.0, 4.0));
    let found = regions(&board, &side(&[], &shot, 1.0), &placement, None);
    assert!(found.is_empty(), "{found:?}");
    // In place, the moved square differs.
    let found = regions(&board, &side(&[], &shot, 1.0), &IN_PLACE, None);
    assert_eq!(found.len(), 1, "{found:?}");
}

#[test]
fn content_of_no_element_that_moved_with_a_group_is_a_region_with_its_move() {
    // The element's square and a square no element names beside it both move
    // 4 pt right and down; a third square, also of no element, turns grey.
    let board = picture(64, 64, &[(20, 20, 8), (44, 20, 8), (20, 48, 8)]);
    let shot = picture(64, 64, &[(24, 24, 8), (48, 24, 8)]);
    let board = side(&[], &board, 1.0);
    let placement = one_moved(&board, SQUARE_AT_16, (4.0, 4.0));
    let found = regions(&board, &side(&[], &shot, 1.0), &placement, None);
    let moves: Vec<_> = found
        .iter()
        .map(|r| (r.bounds.x, r.bounds.y, r.moved))
        .collect();
    assert_eq!(
        moves,
        [(32.0, 16.0, Some((4.0, 4.0))), (16.0, 48.0, None)],
        "{found:?}"
    );
}

#[test]
fn content_that_moved_with_a_group_within_the_tolerance_is_no_region() {
    // Every square moves 1 pt right, the element's and one no element names.
    let board = picture(64, 64, &[(20, 20, 8), (44, 20, 8)]);
    let shot = picture(64, 64, &[(21, 20, 8), (45, 20, 8)]);
    let board = side(&[], &board, 1.0);
    let placement = measured(&board, SQUARE_AT_16, (0.0, 0.0), (1.0, 0.0));
    let found = regions(&board, &side(&[], &shot, 1.0), &placement, None);
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn a_region_of_a_moved_element_is_marked_where_the_shot_draws_it() {
    // The element moves 4 pt right and down and its square turns grey.
    let board = picture(64, 64, &[(20, 20, 8)]);
    let shot = picture(64, 64, &[]);
    let board = side(&[], &board, 1.0);
    let placement = one_moved(&board, SQUARE_AT_16, (4.0, 4.0));
    let found = regions(&board, &side(&[], &shot, 1.0), &placement, None);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].bounds, SQUARE_AT_16);
    assert_eq!(
        found[0].shot,
        Bounds {
            x: 20.0,
            y: 20.0,
            ..SQUARE_AT_16
        }
    );
}

#[test]
fn an_area_the_board_marks_as_not_in_the_shot_is_left_out() {
    let board = picture(64, 64, &[(20, 40, 8)]);
    let shot = picture(64, 64, &[]);
    let area = [Bounds {
        x: 0.0,
        y: 32.0,
        width: 64.0,
        height: 32.0,
    }];
    let mut with = side(&[], &board, 1.0);
    with.unshot = &area;
    assert!(regions(&with, &side(&[], &shot, 1.0), &IN_PLACE, None).is_empty());
    assert_eq!(
        regions(
            &side(&[], &board, 1.0),
            &side(&[], &shot, 1.0),
            &IN_PLACE,
            None
        )
        .len(),
        1
    );
}

#[test]
fn a_marked_spinner_leaves_the_rest_of_its_cell_visible() {
    let spinner = at(18.0, 18.0, 8.0, 8.0);
    let board = picture(64, 64, &[(18, 18, 8)]);
    let different_spinner = picture(64, 64, &[]);
    let different_icon = picture(64, 64, &[(24, 24, 8)]);
    let board = Side {
        animated: &[spinner],
        ..side(&[], &board, 1.0)
    };
    let compare = |shot| regions(&board, &side(&[], shot, 1.0), &IN_PLACE, None);
    assert!(compare(&different_spinner).is_empty());
    assert_eq!(compare(&different_icon).len(), 1);
}

/// One picture with alternating dark and light columns in its interior.
fn artwork(dark: u8, light: u8, edge: u8) -> Picture {
    let mut picture = picture(64, 64, &[]);
    for y in 15..49 {
        for x in 15..49 {
            let value = if x == 15 || y == 15 || x == 48 || y == 48 {
                edge
            } else if x % 2 == 0 {
                dark
            } else {
                light
            };
            let start = (y * 64 + x) * 4;
            picture.pixels[start..start + 3].fill(value);
        }
    }
    picture
}

#[test]
fn a_marked_picture_accepts_smoothing_and_reports_a_replacement_and_edge_change() {
    let board_picture = artwork(0, 200, 100);
    let smoothed = artwork(50, 150, 100);
    let different = artwork(200, 240, 100);
    let cropped = artwork(50, 150, 230);
    let plain = side(&[], &board_picture, 1.0);
    assert!(!regions(&plain, &side(&[], &smoothed, 1.0), &IN_PLACE, None).is_empty());
    let board = Side {
        pictures: &[at(15.0, 15.0, 34.0, 34.0)],
        ..plain
    };
    let compare = |shot| regions(&board, &side(&[], shot, 1.0), &IN_PLACE, None);
    assert!(compare(&smoothed).is_empty());
    assert_eq!(compare(&different).len(), 1);
    assert!(!compare(&cropped).is_empty());
}

/// The board and the shot of mac.component.library-row.on-a-page-work, from the
/// window's corner to 48 by 60 pt: a cover that Chrome and the app scaled with
/// different filters.
fn scaled_cover() -> [Picture; 2] {
    [
        include_bytes!("../../tests/fixtures/scaled-cover-board.png").as_slice(),
        include_bytes!("../../tests/fixtures/scaled-cover-shot.png").as_slice(),
    ]
    .map(|png| Picture::decode(png).unwrap())
}

/// The box of the cover that `scaled_cover` draws.
const COVER: Bounds = Bounds {
    x: 0.0,
    y: 8.0,
    width: 44.0,
    height: 44.0,
};

/// The regions of a shot <shot> of the board's cover, marked as a picture.
fn cover_regions(shot: &Picture) -> Vec<Region> {
    let [board_picture, _] = scaled_cover();
    let board = Side {
        pictures: &[COVER],
        ..side(&[], &board_picture, 2.0)
    };
    regions(&board, &side(&[], shot, 2.0), &IN_PLACE, None)
}

/// <picture>, two pixels to the point, with its cover drawn in <to>, each
/// pixel there the cover's nearest, and the page's colour around it.
fn cover_drawn_in(picture: &Picture, to: Bounds) -> Picture {
    let pixel = |x: f64, y: f64| {
        let at = ((y * 2.0) as usize * picture.width as usize + (x * 2.0) as usize) * 4;
        <[u8; 4]>::try_from(&picture.pixels[at..at + 4]).unwrap()
    };
    let page = pixel(0.0, 0.0);
    let pixels = (0..picture.height)
        .flat_map(|row| (0..picture.width).map(move |column| (column, row)))
        .flat_map(|(column, row)| {
            let (x, y) = (
                (f64::from(column) + 0.5) / 2.0,
                (f64::from(row) + 0.5) / 2.0,
            );
            if to.contains(x, y) {
                pixel(
                    COVER.x + (x - to.x) * COVER.width / to.width,
                    COVER.y + (y - to.y) * COVER.height / to.height,
                )
            } else {
                page
            }
        })
        .collect();
    Picture {
        width: picture.width,
        height: picture.height,
        pixels,
    }
}

#[test]
fn a_marked_picture_scaled_with_another_filter_marks_no_region_at_its_edge() {
    let [_, shot] = scaled_cover();
    let found = cover_regions(&shot);
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn a_marked_picture_two_points_to_the_right_marks_its_region() {
    let [_, shot] = scaled_cover();
    let moved = cover_drawn_in(&shot, COVER.moved((2.0, 0.0)));
    assert!(!cover_regions(&moved).is_empty());
}

#[test]
fn a_marked_picture_two_points_smaller_marks_its_region() {
    let [_, shot] = scaled_cover();
    let smaller = Bounds {
        width: COVER.width - 2.0,
        height: COVER.height - 2.0,
        ..COVER
    };
    assert!(!cover_regions(&cover_drawn_in(&shot, smaller)).is_empty());
}

#[test]
fn a_line_that_the_shot_alone_draws_along_a_marked_picture_s_edge_marks_its_region() {
    let [_, mut shot] = scaled_cover();
    let columns = shot.width as usize;
    // The cover's right point.
    for row in 20..100 {
        for column in 86..88 {
            let at = (row * columns + column) * 4;
            shot.pixels[at..at + 3].copy_from_slice(&[230, 80, 80]);
        }
    }
    assert!(!cover_regions(&shot).is_empty());
}

#[test]
fn a_faint_line_one_pixel_high_along_a_marked_picture_s_edge_marks_its_region() {
    let cover = at(8.0, 8.0, 80.0, 40.0);
    let dark = [25, 21, 48];
    let plain = painted(96.0, 64.0, 2.0, &[(cover, dark)]);
    // The colours of gpui.album.lightbox, whose shot drew the pixels of another
    // picture along the cover's bottom.
    let line = (at(8.0, 47.5, 80.0, 0.5), [79, 71, 86]);
    let lined = painted(96.0, 64.0, 2.0, &[(cover, dark), line]);
    let board = Side {
        pictures: &[cover],
        ..side(&[], &plain, 2.0)
    };
    assert!(!regions(&board, &side(&[], &lined, 2.0), &IN_PLACE, None).is_empty());
}

#[test]
fn a_marked_picture_that_starts_between_two_points_marks_no_region_at_its_edge() {
    // The box of ios.component.lightbox.spread-shown's picture starts at half a
    // point, which the board and the shot round to different pixels.
    let light = [140, 140, 143];
    let board_picture = painted(
        96.0,
        64.0,
        3.0,
        &[(at(0.0, 16.0 - 1.0 / 3.0, 96.0, 32.0), light)],
    );
    let shot = painted(
        96.0,
        64.0,
        3.0,
        &[(at(0.0, 16.0 - 2.0 / 3.0, 96.0, 32.0), light)],
    );
    let board = Side {
        pictures: &[at(0.0, 15.5, 96.0, 32.0)],
        ..side(&[], &board_picture, 3.0)
    };
    let found = regions(&board, &side(&[], &shot, 3.0), &IN_PLACE, None);
    assert!(found.is_empty(), "{found:?}");
}

/// Whether a shot of <now> differs in <cells> from a board of <board> where a
/// base shot of <base> did not, all of them 32 pt square at two pixels to the
/// point, each given as its white squares, with the scroll views
/// <scroll_views>.
fn new_since_in(
    scroll_views: &[ScrollView],
    cells: &[(usize, usize)],
    board: &[(u32, u32, u32)],
    base: &[(u32, u32, u32)],
    now: &[(u32, u32, u32)],
) -> bool {
    let [board, base, now] = [board, base, now].map(|squares| picture(64, 64, squares));
    differs_since(scroll_views, cells, [&board, &base, &now])
}

/// Whether the shot <now> differs from the board in the cells where the shot
/// <base> did not, each picture at 2 pixels to the point.
fn differs_since(
    scroll_views: &[ScrollView],
    cells: &[(usize, usize)],
    [board, base, now]: [&Picture; 3],
) -> bool {
    let (board, base, now) = (
        side(&[], board, 2.0),
        side(&[], base, 2.0),
        side(&[], now, 2.0),
    );
    let mask = Mask::default();
    let placed = |shot| Placed::new(shot, Placement::Measured(&IN_PLACE), &mask);
    differs_more(
        &board,
        &placed(&now),
        &placed(&base),
        scroll_views,
        &[],
        cells,
    )
}

/// The cells of a 32 pt square picture.
const ALL_CELLS: [(usize, usize); 4] = [(0, 0), (1, 0), (0, 1), (1, 1)];

/// `new_since_in` over the whole picture, with no scroll view.
fn new_since(board: &[(u32, u32, u32)], base: &[(u32, u32, u32)], now: &[(u32, u32, u32)]) -> bool {
    new_since_in(&[], &ALL_CELLS, board, base, now)
}

#[test]
fn content_that_the_base_drew_two_and_a_half_points_away_is_not_new() {
    // Up and to the left of the base's place, which the board lacks.
    assert!(!new_since(&[], &[(20, 30, 12)], &[(20, 25, 12)]));
    assert!(!new_since(&[], &[(25, 20, 12)], &[(20, 20, 12)]));
}

#[test]
fn content_that_changed_is_new_though_it_also_moved() {
    assert!(new_since(&[], &[(20, 30, 12)], &[(20, 25, 16)]));
}

#[test]
fn content_that_moved_off_the_place_where_it_matched_the_board_is_new() {
    assert!(new_since(&[(20, 30, 12)], &[(20, 30, 12)], &[(20, 25, 12)]));
}

#[test]
fn content_farther_away_than_a_few_points_is_new() {
    assert!(new_since(&[], &[(20, 44, 12)], &[(20, 20, 12)]));
}

#[test]
fn a_difference_beside_pixels_that_stayed_does_not_excuse_a_move_off_the_board() {
    // Below the cells the board draws a square that neither shot has. The
    // pixels above it stayed, so it says nothing of the square that moved off
    // its place.
    let below = (16, 32, 32);
    assert!(new_since_in(
        &[],
        &[(0, 0), (1, 0)],
        &[(4, 15, 8), below],
        &[(4, 15, 8)],
        &[(4, 10, 8)],
    ));
}

#[test]
fn content_past_the_end_of_the_base_s_picture_is_new() {
    // The base's picture is shorter, and the shot draws a square below it.
    let board = picture(64, 64, &[]);
    let base = picture(64, 40, &[(20, 20, 12)]);
    let now = picture(64, 64, &[(20, 15, 12), (20, 50, 12)]);
    let (board, base, now) = (
        side(&[], &board, 2.0),
        side(&[], &base, 2.0),
        side(&[], &now, 2.0),
    );
    let mask = Mask::default();
    let placed = |shot| Placed::new(shot, Placement::Measured(&IN_PLACE), &mask);
    assert!(differs_more(
        &board,
        &placed(&now),
        &placed(&base),
        &[],
        &[],
        &[(0, 0), (1, 0), (0, 1), (1, 1)],
    ));
}

/// A scroll view box 32 pt wide from the top down to <height>.
const fn down_to(height: f64) -> Bounds {
    Bounds {
        x: 0.0,
        y: 0.0,
        width: 32.0,
        height,
    }
}

/// A scroll view that shows its content down to row 40, 20 pt, in both shots.
const CLIPPED_AT_20: [ScrollView; 1] = [ScrollView {
    now: down_to(20.0),
    base: down_to(20.0),
}];

/// Content that moved 2.5 pt up in that scroll view: the base shows one square
/// of it, and the shot shows it higher with the top of the next one, which was
/// past the edge.
const BEFORE_THE_MOVE: [(u32, u32, u32); 1] = [(20, 24, 6)];
const AFTER_THE_MOVE: [(u32, u32, u32); 2] = [(20, 19, 6), (36, 37, 3)];

#[test]
fn rows_a_move_brings_into_view_at_a_scroll_view_s_edge_are_not_new() {
    assert!(!new_since_in(
        &CLIPPED_AT_20,
        &ALL_CELLS,
        &[],
        &BEFORE_THE_MOVE,
        &AFTER_THE_MOVE,
    ));
    // With no scroll view there, nothing says the base could not draw them.
    assert!(new_since(&[], &BEFORE_THE_MOVE, &AFTER_THE_MOVE));
}

#[test]
fn content_added_inside_a_scroll_view_is_new_though_the_rest_moved() {
    let mut added = AFTER_THE_MOVE.to_vec();
    added.push((50, 8, 6));
    assert!(new_since_in(
        &CLIPPED_AT_20,
        &ALL_CELLS,
        &[],
        &BEFORE_THE_MOVE,
        &added,
    ));
}

#[test]
fn content_added_at_a_scroll_view_s_edge_is_new_when_nothing_moved() {
    assert!(new_since_in(
        &CLIPPED_AT_20,
        &ALL_CELLS,
        &[],
        &BEFORE_THE_MOVE,
        &[(20, 24, 6), (36, 37, 3)],
    ));
}

#[test]
fn rows_the_base_s_scroll_view_reached_are_compared_with_what_it_drew_there() {
    // The base's scroll view went on to row 64, and drew nothing where the
    // shot's content comes from.
    let scroll_views = scroll_views(&[down_to(20.0)], &[down_to(32.0)]);
    assert!(new_since_in(
        &scroll_views,
        &ALL_CELLS,
        &[],
        &BEFORE_THE_MOVE,
        &AFTER_THE_MOVE,
    ));
}

#[test]
fn a_scroll_view_pairs_with_the_base_s_that_shares_the_most_of_its_box() {
    let beside = Bounds {
        x: 40.0,
        ..down_to(20.0)
    };
    let found = scroll_views(&[down_to(20.0)], &[beside, down_to(8.0), down_to(18.0)]);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].base, down_to(18.0));
    // One the base lacks has none.
    assert!(scroll_views(&[down_to(20.0)], &[beside]).is_empty());
}

#[test]
fn a_difference_where_the_base_s_shot_was_the_system_s_material_is_not_new() {
    // The base's material covered the top 20 pt of the window, where its
    // picture is not compared, so what the shot shows there is seen for the
    // first time, though the base lines up with the board 12 pt lower.
    let new_below = |now: &[(u32, u32, u32)]| {
        let [board, base, now] = [&[][..], &[], now].map(|squares| picture(64, 64, squares));
        let (board, base, now) = (
            side(&[], &board, 2.0),
            side(&[], &base, 2.0),
            side(&[], &now, 2.0),
        );
        let whole = Bounds {
            x: 0.0,
            y: 0.0,
            width: 32.0,
            height: 32.0,
        };
        let lower = one_moved(&board, whole, (0.0, 12.0));
        let mask = Mask::default();
        let placed = |shot, placement| Placed::new(shot, Placement::Measured(placement), &mask);
        differs_more(
            &board,
            &placed(&now, &IN_PLACE),
            &placed(&base, &lower),
            &[],
            &[down_to(20.0)],
            &ALL_CELLS,
        )
    };
    assert!(!new_below(&[(20, 20, 8)]));
    assert!(new_below(&[(20, 50, 8)]));
}

/// The regions of a board and a shot `width` by `height` points at `scale`
/// pixels to the point, each with the field <field> and the shapes of its
/// picture, where the side named <caret_side> also draws <caret> in pink.
fn caret_regions(
    (width, height, scale): (f64, f64, f64),
    field: Bounds,
    shapes: &[(Bounds, [u8; 3])],
    caret: Bounds,
    caret_side: PictureSide,
) -> Vec<Region> {
    let elements = [caret_field(field)];
    let mut with_caret = shapes.to_vec();
    with_caret.push((caret, PINK));
    let (plain, drawn) = (
        painted(width, height, scale, shapes),
        painted(width, height, scale, &with_caret),
    );
    let (board, shot) = match caret_side {
        PictureSide::Board => (&drawn, &plain),
        PictureSide::Shot => (&plain, &drawn),
    };
    regions(
        &side(&elements, board, scale),
        &side(&elements, shot, scale),
        &IN_PLACE,
        None,
    )
}

/// A focused outlined field as Android draws it: a pink outline 2 pt wide on
/// a dark fill.
fn outlined(field: Bounds) -> Vec<(Bounds, [u8; 3])> {
    vec![
        (field, PINK),
        (
            at(
                field.x + 2.0,
                field.y + 2.0,
                field.width - 4.0,
                field.height - 4.0,
            ),
            [17, 17, 27],
        ),
    ]
}

#[test]
fn a_caret_the_shot_alone_draws_before_a_value_marks_no_region() {
    // android.component.screen.keyboard: the shot's caret before "Home", in
    // the cells of 32 × 32 at (32, 96).
    let field = at(16.0, 88.0, 380.0, 56.0);
    let mut shapes = outlined(field);
    shapes.push((at(35.0, 110.0, 30.0, 12.0), WHITE));
    let found = caret_regions(
        (412.0, 160.0, 2.0),
        field,
        &shapes,
        at(32.0, 104.0, 2.0, 24.0),
        PictureSide::Shot,
    );
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn a_caret_the_shot_alone_draws_in_an_empty_field_marks_no_region() {
    // android.settings.your-name.blank: the shot's caret in the empty name
    // field, in the cells of 16 × 32 at (80, 288).
    let field = at(74.0, 281.0, 264.0, 56.0);
    let found = caret_regions(
        (412.0, 360.0, 2.0),
        field,
        &outlined(field),
        at(90.0, 297.0, 2.0, 24.0),
        PictureSide::Shot,
    );
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn a_caret_the_board_alone_draws_after_a_value_marks_no_region() {
    // ios.component.text-field.focused: the board's pink caret after "Home",
    // in the cells of 48 × 16 at (16, 16).
    let found = caret_regions(
        (402.0, 48.0, 3.0),
        at(16.0, 10.5, 370.0, 23.0),
        &[(at(26.0, 16.0, 34.0, 12.0), WHITE)],
        at(62.3, 11.0, 2.0, 21.3),
        PictureSide::Board,
    );
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn a_caret_the_board_alone_draws_in_an_empty_field_marks_no_region() {
    // ios.component.s3-key-fields.empty: the board's caret in the empty
    // field, in the cells of 16 × 32 at (192, 32).
    let found = caret_regions(
        (402.0, 134.0, 3.0),
        at(194.0, 34.5, 176.0, 23.0),
        &[],
        at(195.0, 35.0, 2.0, 21.3),
        PictureSide::Board,
    );
    assert!(found.is_empty(), "{found:?}");
}

/// A spinner with its arc at (<arc_x>, <arc_y>) in its 16 pt box at (280,
/// 24), and a chevron at (<chevron_x>, 20), on a 412 by 56 pt picture: the
/// library header of case `android.component.library-header.moving`.
fn header(arc_x: f64, arc_y: f64, chevron_x: f64) -> Picture {
    let at = |x, y, width, height| Bounds {
        x,
        y,
        width,
        height,
    };
    painted(
        412.0,
        56.0,
        2.0,
        &[
            (at(arc_x, arc_y, 6.0, 6.0), WHITE),
            (at(chevron_x, 20.0, 4.0, 8.0), WHITE),
        ],
    )
}

fn spinner(value: Option<&str>) -> Element {
    Element {
        value: value.map(str::to_string),
        bounds: Bounds {
            x: 280.0,
            y: 24.0,
            width: 16.0,
            height: 16.0,
        },
        ..element(Role::Progress, Some("Loading"), None)
    }
}

#[test]
fn a_spinner_caught_at_another_point_of_its_turn_marks_no_region() {
    // The arc is at the lower right on the board and the upper left in the
    // shot; the chevron is drawn 2 pt right and still differs.
    let (board, shot) = (header(289.0, 33.0, 130.0), header(281.0, 25.0, 132.0));
    let elements = [spinner(None)];
    let found = regions(
        &side(&elements, &board, 2.0),
        &side(&elements, &shot, 2.0),
        &IN_PLACE,
        None,
    );
    let at: Vec<(f64, f64)> = found.iter().map(|r| (r.bounds.x, r.bounds.y)).collect();
    assert_eq!(at, [(128.0, 16.0)], "{found:?}");
}

#[test]
fn a_progress_bar_with_a_value_is_compared_as_a_picture() {
    let (board, shot) = (header(289.0, 33.0, 130.0), header(281.0, 25.0, 130.0));
    let elements = [spinner(Some("40%"))];
    let found = regions(
        &side(&elements, &board, 2.0),
        &side(&elements, &shot, 2.0),
        &IN_PLACE,
        None,
    );
    assert!(
        found
            .iter()
            .any(|r| r.bounds.x >= 272.0 && r.bounds.x < 304.0),
        "{found:?}"
    );
}

/// A 64 by 64 pt picture of the grey with a divider 1 pt thick across it at
/// y 42, drawn in <divider>.
fn divided(divider: [u8; 3]) -> Picture {
    painted(
        64.0,
        64.0,
        2.0,
        &[(
            Bounds {
                x: 0.0,
                y: 42.0,
                width: 64.0,
                height: 1.0,
            },
            divider,
        )],
    )
}

#[test]
fn a_divider_in_another_colour_marks_a_region_along_it() {
    // mac.component.find-online.nothing-found-an-answer: #30303B on the
    // board, #6A6A7A in the shot, ΔE 20.1, a cell mean of 1.26.
    let (board, shot) = (divided([0x30, 0x30, 0x3B]), divided([0x6A, 0x6A, 0x7A]));
    let found = regions(
        &side(&[], &board, 2.0),
        &side(&[], &shot, 2.0),
        &IN_PLACE,
        None,
    );
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].bounds.y, 32.0, "{found:?}");
    assert_eq!(found[0].bounds.width, 64.0, "{found:?}");
}

#[test]
fn a_divider_the_shot_does_not_draw_marks_a_region() {
    let board = divided([0x6A, 0x6A, 0x7A]);
    let shot = painted(64.0, 64.0, 2.0, &[]);
    let found = regions(
        &side(&[], &board, 2.0),
        &side(&[], &shot, 2.0),
        &IN_PLACE,
        None,
    );
    assert_eq!(found.len(), 1, "{found:?}");
}

#[test]
fn rows_that_differ_as_much_as_the_rows_around_them_mark_no_region() {
    // A picture two renderers scale: every other row of points differs by
    // ΔE 5 and the rest not at all, so each such row passes the tolerance and
    // stands out from the cell's other points by half of that.
    let stripes: Vec<(Bounds, [u8; 3])> = (0..32)
        .map(|row| {
            (
                Bounds {
                    x: 0.0,
                    y: f64::from(row) * 2.0,
                    width: 64.0,
                    height: 1.0,
                },
                FILL,
            )
        })
        .collect();
    let (board, shot) = (
        painted(64.0, 64.0, 2.0, &[]),
        painted(64.0, 64.0, 2.0, &stripes),
    );
    let found = regions(
        &side(&[], &board, 2.0),
        &side(&[], &shot, 2.0),
        &IN_PLACE,
        None,
    );
    assert!(found.is_empty(), "{found:?}");
}

/// A 64 by 64 pt picture with a divider 1 pt thick across it at <y>.
fn divider_at(y: f64) -> Picture {
    painted(
        64.0,
        64.0,
        2.0,
        &[(
            Bounds {
                x: 0.0,
                y,
                width: 64.0,
                height: 1.0,
            },
            [0x6A, 0x6A, 0x7A],
        )],
    )
}

/// The regions of a board that draws a divider at y 42 and a shot that
/// draws it at <y>.
fn divider_regions(y: f64) -> Vec<Region> {
    regions(
        &side(&[], &divider_at(42.0), 2.0),
        &side(&[], &divider_at(y), 2.0),
        &IN_PLACE,
        None,
    )
}

#[test]
fn a_divider_drawn_one_pixel_lower_marks_no_region() {
    let found = divider_regions(42.5);
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn a_divider_drawn_one_point_lower_marks_no_region() {
    // mac.settings.add-device.ended: the sheet's bottom edge 1 pt higher,
    // within the drawn-edge tolerance that the element checks allow.
    let found = divider_regions(43.0);
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn a_divider_drawn_three_points_lower_marks_a_region() {
    let found = divider_regions(45.0);
    assert!(!found.is_empty(), "{found:?}");
}

/// A panel's background and a hairline on it, 23 levels apart: ΔE 7.4, and a
/// mean of 1.4 levels over a cell that a line 1 pt thick crosses.
const PANEL: [u8; 3] = [0x22, 0x22, 0x30];
const HAIRLINE: [u8; 3] = [0x39, 0x39, 0x45];

/// A 64 by 64 pt picture of the panel with a hairline 1 pt thick across it at
/// each y of <lines>.
fn hairlines(lines: &[f64]) -> Picture {
    let mut shapes = vec![(at(0.0, 0.0, 64.0, 64.0), PANEL)];
    shapes.extend(lines.iter().map(|&y| (at(0.0, y, 64.0, 1.0), HAIRLINE)));
    painted(64.0, 64.0, 2.0, &shapes)
}

/// The regions of a board that draws hairlines at <board> and a shot that
/// draws them at <shot>.
fn hairline_regions(board: &[f64], shot: &[f64]) -> Vec<Region> {
    regions(
        &side(&[], &hairlines(board), 2.0),
        &side(&[], &hairlines(shot), 2.0),
        &IN_PLACE,
        None,
    )
}

#[test]
fn a_divider_of_low_contrast_the_shot_does_not_draw_marks_a_region() {
    let found = hairline_regions(&[42.0], &[]);
    assert_eq!(found.len(), 1, "{found:?}");
}

#[test]
fn a_divider_of_low_contrast_the_board_does_not_draw_marks_a_region() {
    let found = hairline_regions(&[], &[42.0]);
    assert_eq!(found.len(), 1, "{found:?}");
}

/// Whether the shot <now>'s hairlines differ from the board's in the row of
/// cells that they cross where the base's did not.
fn new_hairline(board: &[f64], base: &[f64], now: &[f64]) -> bool {
    let [board, base, now] = [board, base, now].map(hairlines);
    let cells = [(0, 2), (1, 2), (2, 2), (3, 2)];
    differs_since(&[], &cells, [&board, &base, &now])
}

#[test]
fn a_divider_of_low_contrast_that_the_branch_removes_is_new() {
    assert!(new_hairline(&[42.0], &[42.0], &[]));
}

#[test]
fn a_divider_of_low_contrast_that_the_branch_adds_is_new() {
    assert!(new_hairline(&[], &[], &[42.0]));
}

#[test]
fn a_divider_of_low_contrast_that_both_shots_draw_is_not_new() {
    assert!(!new_hairline(&[], &[42.0], &[42.0]));
}

#[test]
fn a_divider_of_low_contrast_that_moved_three_points_is_not_new() {
    assert!(!new_hairline(&[], &[42.0], &[45.0]));
}

/// A 32 by 32 pt picture of the panel with a white square at y <square> and
/// each of <lines> as a hairline 1 pt thick.
fn scrolled(square: f64, lines: &[f64]) -> Picture {
    let mut shapes = vec![
        (at(0.0, 0.0, 32.0, 32.0), PANEL),
        (at(10.0, square, 3.0, 3.0), WHITE),
    ];
    shapes.extend(lines.iter().map(|&y| (at(0.0, y, 32.0, 1.0), HAIRLINE)));
    painted(32.0, 32.0, 2.0, &shapes)
}

#[test]
fn a_divider_of_low_contrast_that_a_scroll_brings_into_view_is_not_new() {
    // The square moved 2.5 pt up in the scroll view, and the hairline came
    // from below its edge at y 20.
    let board = painted(32.0, 32.0, 2.0, &[(at(0.0, 0.0, 32.0, 32.0), PANEL)]);
    let (base, now) = (scrolled(12.0, &[]), scrolled(9.5, &[18.0]));
    assert!(!differs_since(
        &CLIPPED_AT_20,
        &ALL_CELLS,
        [&board, &base, &now]
    ));
}

#[test]
fn a_divider_of_low_contrast_added_at_a_scroll_view_s_edge_is_new_when_nothing_moved() {
    let (board, base, now) = (
        scrolled(12.0, &[]),
        scrolled(12.0, &[]),
        scrolled(12.0, &[18.0]),
    );
    assert!(differs_since(
        &CLIPPED_AT_20,
        &ALL_CELLS,
        [&board, &base, &now]
    ));
}

#[test]
fn a_divider_beside_a_slot_marks_a_region() {
    // gpui.component.import-window: the list's stand-in ends at x 420 with a
    // dashed border, and the board alone draws the divider past it.
    const DASH: [u8; 3] = [0x49, 0x49, 0x55];
    let picture = |divider: bool| {
        let mut shapes = vec![(at(0.0, 0.0, 448.0, 48.0), PANEL)];
        shapes.extend((0..6).map(|dash| (at(419.0, f64::from(dash) * 8.0, 1.0, 4.0), DASH)));
        if divider {
            shapes.push((at(420.0, 0.0, 1.0, 48.0), HAIRLINE));
        }
        painted(448.0, 48.0, 2.0, &shapes)
    };
    let slots = [at(0.0, 0.0, 420.0, 48.0)];
    let pictures = [picture(true), picture(false)];
    let [board, shot] = pictures.each_ref().map(|picture| Side {
        slots: &slots,
        ..side(&[], picture, 2.0)
    });
    let found = regions(&board, &shot, &IN_PLACE, None);
    assert_eq!(found.len(), 1, "{found:?}");
}

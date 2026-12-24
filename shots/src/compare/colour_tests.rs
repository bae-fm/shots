use super::*;
use drawing::element_list::Cover;
use drawing::names::Platform;

fn close(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() < 0.001,
        "{actual} is not {expected}"
    );
}

fn palette(picture: &Picture, scale: f64, bounds: Bounds, ink: bool) -> Option<Palette> {
    super::palette(|x, y| pixel(picture, x, y), scale, bounds, ink, None)
}

/// The colour warnings of the pairs, none of them on glass.
fn pairs(
    platform: Platform,
    board: &Side,
    shot: &Side,
    pairs: &[(Entry, Entry)],
    moves: &[Move],
) -> Vec<Warning> {
    super::pairs(platform, board, shot, pairs, moves, &[])
}

#[test]
fn srgb_converts_to_lab() {
    let white = Lab::of([255, 255, 255]);
    close(white.l, 100.0);
    assert!(white.a.abs() < 0.01 && white.b.abs() < 0.01);
    close(Lab::of([0, 0, 0]).l, 0.0);
    let red = Lab::of([255, 0, 0]);
    assert!((red.l - 53.24).abs() < 0.01, "{red:?}");
    assert!((red.a - 80.09).abs() < 0.02, "{red:?}");
    assert!((red.b - 67.20).abs() < 0.02, "{red:?}");
}

#[test]
fn ciede2000_matches_the_published_pairs() {
    // Sharma, Wu and Dalal, "The CIEDE2000 color-difference formula", pairs 1, 2, 3, 7, 17.
    let pairs = [
        ((50.0, 2.6772, -79.7751), (50.0, 0.0, -82.7485), 2.0425),
        ((50.0, 3.1571, -77.2803), (50.0, 0.0, -82.7485), 2.8615),
        ((50.0, 2.8361, -74.0200), (50.0, 0.0, -82.7485), 3.4412),
        ((50.0, -1.3802, -84.2814), (50.0, 0.0, -82.7485), 1.0000),
        (
            (60.2574, -34.0099, 36.2677),
            (60.4626, -34.1751, 39.4387),
            1.2644,
        ),
    ];
    for ((l1, a1, b1), (l2, a2, b2), expected) in pairs {
        let got = delta_e(
            Lab {
                l: l1,
                a: a1,
                b: b1,
            },
            Lab {
                l: l2,
                a: a2,
                b: b2,
            },
        );
        assert!((got - expected).abs() < 0.0001, "{got} is not {expected}");
    }
}

#[test]
fn equal_colours_do_not_differ() {
    close(rgb_delta([12, 34, 56], [12, 34, 56]), 0.0);
}

fn picture(width: u32, height: u32, fill: impl Fn(u32, u32) -> Rgb) -> Picture {
    let mut pixels = Vec::new();
    for y in 0..height {
        for x in 0..width {
            let [r, g, b] = fill(x, y);
            pixels.extend([r, g, b, 255]);
        }
    }
    Picture {
        width,
        height,
        pixels,
    }
}

/// The glyph columns of an 8 x 8 text box: columns 1 to 3 of <ink> on
/// <background>. A text's box holds its glyphs between their side bearings,
/// so no glyph fills the box's edge column.
fn glyphs(ink: Rgb, background: Rgb) -> Picture {
    picture(8, 8, move |x, _| {
        if GLYPH_COLUMNS.contains(&x) {
            ink
        } else {
            background
        }
    })
}

/// The columns of an 8 x 8 text box that its glyphs draw in.
const GLYPH_COLUMNS: std::ops::RangeInclusive<u32> = 1..=3;

#[test]
fn the_background_is_the_most_common_colour_and_the_foreground_the_most_frequent_far_from_it() {
    let dark = [20, 20, 30];
    let white = [250, 250, 250];
    let near = [22, 20, 30];
    // 100 px box: 70 dark, 6 near-dark, 14 white, 10 grey-ish scattered.
    let picture = picture(10, 10, |x, y| match (y, x) {
        (0..=6, _) => dark,
        (7, 0..=5) => near,
        (7, _) => white,
        (8, 0..=5) => white,
        (8, _) => white,
        _ => [(x * 20) as u8 + 60, 120, 120],
    });
    let bounds = Bounds {
        x: 0.0,
        y: 0.0,
        width: 10.0,
        height: 10.0,
    };
    let palette = palette(&picture, 1.0, bounds, false).unwrap();
    assert_eq!(palette.background, dark);
    assert_eq!(palette.mode().map(|(colour, _)| colour), Some(white));
}

#[test]
fn a_background_of_many_near_shades_beats_a_text_of_one_fill() {
    let text = [168, 168, 179];
    // 10 x 10 box: the text's one fill covers 30 px. The background is a glow of
    // 70 px in 70 near shades, none of which covers more than 1 px.
    let picture = picture(10, 10, |x, y| {
        if y < 3 {
            text
        } else {
            [
                20 + (x % 3) as u8,
                19 + (y % 3) as u8,
                30 + ((x + y) % 7) as u8,
            ]
        }
    });
    let bounds = Bounds {
        x: 0.0,
        y: 0.0,
        width: 10.0,
        height: 10.0,
    };
    let palette = palette(&picture, 1.0, bounds, false).unwrap();
    assert!(
        rgb_delta(palette.background, [21, 20, 33]) < 6.0,
        "{:?}",
        palette.background
    );
    assert_eq!(palette.glyph_colour(), Some(text));
}

#[test]
fn a_glyph_on_a_blur_is_the_colour_the_border_lacks() {
    // mac.errors.alert: “Error” on an alert's material, which blurs dark
    // shades from #3A4050 to #686056 behind it. The darkest shade has more
    // pixels than the glyphs' #E3E5E3.
    let glyph = [227, 229, 227];
    let picture = picture(36, 12, |x, y| match x {
        14..22 if (4..8).contains(&y) => glyph,
        0..12 => [104, 96, 86],
        12..24 => [80, 80, 76],
        _ => [58, 64, 80],
    });
    let bounds = Bounds {
        x: 0.0,
        y: 0.0,
        width: 36.0,
        height: 12.0,
    };
    let palette = palette(&picture, 1.0, bounds, true).unwrap();
    assert!(matches!(palette.backdrop, Backdrop::Varied(_)));
    assert_eq!(palette.glyph_colour(), Some(glyph));
}

#[test]
fn a_glyph_that_fills_most_of_a_tight_box_on_a_blur_is_read_as_the_glyph() {
    // mac.activity.panel.problem-open's board: the box fits the text, so its
    // most frequent colour is the glyphs' #DFDFE0, over a blur whose shades
    // fill the border, which one glyph pixel touches.
    let glyph = [223, 223, 224];
    let picture = picture(24, 12, |x, y| {
        if ((2..10).contains(&y) && (1..23).contains(&x) && x % 3 != 0) || (x, y) == (7, 0) {
            return glyph;
        }
        match x {
            0..6 => [62, 61, 60],
            6..12 => [102, 97, 89],
            12..18 => [72, 81, 74],
            _ => [50, 59, 66],
        }
    });
    let bounds = Bounds {
        x: 0.0,
        y: 0.0,
        width: 24.0,
        height: 12.0,
    };
    let palette = palette(&picture, 1.0, bounds, true).unwrap();
    assert_eq!(palette.background, glyph);
    assert!(matches!(palette.backdrop, Backdrop::Varied(_)));
    assert_eq!(palette.glyph_colour(), Some(glyph));
}

#[test]
fn a_box_of_one_colour_has_no_foreground() {
    let picture = picture(4, 4, |_, _| [9, 9, 9]);
    let bounds = Bounds {
        x: 0.0,
        y: 0.0,
        width: 4.0,
        height: 4.0,
    };
    let palette = palette(&picture, 1.0, bounds, false).unwrap();
    assert_eq!(palette.background, [9, 9, 9]);
    assert_eq!(palette.glyph_colour(), None);
}

#[test]
fn a_box_is_read_in_pixels_at_the_scale() {
    // The left half of a 8x4 picture is red; the box is points at scale 2.
    let picture = picture(8, 4, |x, _| if x < 4 { [255, 0, 0] } else { [0, 0, 255] });
    let bounds = Bounds {
        x: 0.0,
        y: 0.0,
        width: 2.0,
        height: 2.0,
    };
    assert_eq!(
        palette(&picture, 2.0, bounds, false).unwrap().background,
        [255, 0, 0]
    );
}

#[test]
fn hex_formats_colours() {
    assert_eq!(hex([10, 20, 30]), "#0A141E");
}

fn side<'a>(elements: &'a [drawing::element_list::Element], picture: &'a Picture) -> Side<'a> {
    Side {
        elements,
        picture,
        scale: 1.0,
        unshot: &[],
        animated: &[],
        pictures: &[],
        slots: &[],
    }
}

fn labelled(role: Role, words: &str, colour: Option<&str>) -> drawing::element_list::Element {
    let mut e = crate::compare::normalize::tests::element(role, Some(words), None);
    e.bounds = Bounds {
        x: 0.0,
        y: 0.0,
        width: 8.0,
        height: 8.0,
    };
    e.text = colour.map(|c| drawing::element_list::TextStyle {
        size: None,
        weight: None,
        color: Some(c.to_string()),
        family: None,
    });
    e
}

fn warn(role: Role, board: &Picture, shot: &Picture) -> Vec<String> {
    let (b, s) = (
        [labelled(role, "Word", None)],
        [labelled(role, "Word", None)],
    );
    let found = crate::compare::compare(
        Platform::Android,
        &b,
        &s,
        crate::compare::Slots::NONE,
        false,
    );
    pairs(
        Platform::Mac,
        &side(&b, board),
        &side(&s, shot),
        &found.pairs,
        &[],
    )
    .iter()
    .map(Warning::sentence)
    .collect()
}

#[test]
fn a_buttons_foreground_excludes_the_boards_unshot_area() {
    let buttons = [labelled(Role::Button, "Album", None)];
    let board_picture = picture(8, 8, |_, _| [160, 160, 160]);
    let shot_picture = picture(
        8,
        8,
        |_, y| {
            if y < 6 { [160, 160, 160] } else { [32, 32, 32] }
        },
    );
    let unshot = [Bounds {
        x: 0.0,
        y: 6.0,
        width: 8.0,
        height: 2.0,
    }];
    let board = Side {
        unshot: &unshot,
        ..side(&buttons, &board_picture)
    };
    let shot = side(&buttons, &shot_picture);
    let found = crate::compare::compare(
        Platform::Ios,
        &buttons,
        &buttons,
        crate::compare::Slots::NONE,
        false,
    );
    assert_eq!(found.pairs.len(), 1);
    let warnings = pairs(Platform::Ios, &board, &shot, &found.pairs, &[]);
    assert!(warnings.is_empty(), "{warnings:?}");
}

#[test]
fn a_background_past_three_warns_and_one_within_it_does_not() {
    let base = picture(8, 8, |_, _| [40, 40, 48]);
    let near = picture(8, 8, |_, _| [41, 40, 48]);
    let far = picture(8, 8, |_, _| [60, 40, 48]);
    assert!(warn(Role::Text, &base, &near).is_empty());
    let found = warn(Role::Text, &base, &far);
    assert_eq!(found.len(), 1);
    assert!(
        found[0].starts_with(
            "The background of the text “Word” is #282830 on the board and #3C2830 in the shot"
        ),
        "{found:?}"
    );
}

#[test]
fn a_glyph_that_covers_most_of_a_tight_box_is_drawn_on_the_same_background_as_in_a_loose_one() {
    let (glyph, surface) = ([238, 152, 193], [34, 34, 48]);
    // A diamond glyph of the given reach around the middle of an 8 x 8 box.
    let draw = |reach: f64| {
        picture(8, 8, move |x, y| {
            let (dx, dy) = ((f64::from(x) - 3.5).abs(), (f64::from(y) - 3.5).abs());
            if dx + dy <= reach { glyph } else { surface }
        })
    };
    // The board's box is loose: the surface is most of it. The shot's box
    // fits the glyph: the glyph is most of it (40 of 64 pixels).
    for role in [Role::Button, Role::Image] {
        let found = warn(role, &draw(2.0), &draw(4.5));
        assert!(found.is_empty(), "{role:?}: {found:?}");
    }
}

#[test]
fn a_foreground_is_compared_where_both_pictures_have_one() {
    let draw = |ink: Rgb| glyphs(ink, [40, 40, 48]);
    let found = warn(Role::Button, &draw([240, 240, 240]), &draw([200, 240, 240]));
    assert_eq!(found.len(), 2, "{found:?}");
    assert_eq!(
        found[0],
        "The foreground of the button “Word” has #F0F0F0 on the board and no colour near it in the shot"
    );
    assert_eq!(
        found[1],
        "The foreground of the button “Word” has #C8F0F0 in the shot and no colour near it on the board"
    );
    let flat = picture(8, 8, |_, _| [40, 40, 48]);
    assert_eq!(
        warn(Role::Button, &draw([240, 240, 240]), &flat),
        [
            "The foreground of the button “Word” has #F0F0F0 on the board and no colour near it in the shot"
        ]
    );
    assert!(warn(Role::Button, &flat, &flat).is_empty());
}

const SURFACE: Rgb = [40, 40, 48];

/// An 8 x 8 picture of a button on its surface, which leaves the outer ring of
/// pixels bare: a label of one colour in the first `label_columns` columns
/// inside the ring and an edge of another in the last two.
fn button(label: Rgb, label_columns: u32, edge: Rgb) -> Picture {
    picture(8, 8, move |x, y| match x {
        _ if y == 0 || y == 7 => SURFACE,
        1..=6 if x <= label_columns => label,
        5..=6 => edge,
        _ => SURFACE,
    })
}

#[test]
fn an_element_that_draws_the_same_two_colours_with_another_one_most_common_does_not_warn() {
    let (label, edge) = ([240, 240, 242], [168, 168, 179]);
    // The label and the edge cover the same area on the board, and the edge
    // covers more than the label in the shot.
    let board = button(label, 2, edge);
    let shot = picture(8, 8, |x, y| match (x, y) {
        (1, 1..=6) | (2, 1) => label,
        (3..=5, 1..=6) => edge,
        _ => SURFACE,
    });
    assert!(warn(Role::Button, &board, &shot).is_empty());
    assert!(warn(Role::Toggle, &board, &shot).is_empty());
}

#[test]
fn a_label_drawn_in_the_wrong_colour_warns_on_each_side() {
    let edge = [168, 168, 179];
    let board = button([240, 240, 242], 2, edge);
    let shot = button([238, 152, 193], 2, edge);
    assert_eq!(
        warn(Role::Button, &board, &shot),
        [
            "The foreground of the button “Word” has #F0F0F2 on the board and no colour near it in the shot",
            "The foreground of the button “Word” has #EE98C1 in the shot and no colour near it on the board",
        ]
    );
}

#[test]
fn a_part_matches_the_same_colour_on_the_other_side_at_any_share() {
    let (label, edge) = ([240, 240, 242], [168, 168, 179]);
    // The edge is a part on the board (12 of 64 pixels) and covers 1 of 64
    // pixels in the shot, which is under the share of a part.
    let board = button(label, 2, edge);
    let shot = picture(8, 8, |x, y| match (x, y) {
        (1..=2, 1..=6) => label,
        (6, 1) => edge,
        _ => SURFACE,
    });
    assert!(warn(Role::Button, &board, &shot).is_empty());
}

#[test]
fn a_colour_that_covers_too_little_of_the_box_to_be_a_drawn_part_is_ignored() {
    let label = [240, 240, 242];
    let board = glyphs(label, [40, 40, 48]);
    // One antialiasing pixel of another colour: 1 of 64.
    let shot = picture(8, 8, |x, y| match (x, y) {
        (1, 1) => [238, 152, 193],
        (0..=2, _) => label,
        _ => [40, 40, 48],
    });
    assert!(warn(Role::Button, &board, &shot).is_empty());
    assert!(warn(Role::Button, &shot, &board).is_empty());
}

#[test]
fn different_glyph_colours_warn() {
    let draw = |ink: Rgb| glyphs(ink, [40, 40, 48]);
    let found = warn(Role::Text, &draw([255, 255, 255]), &draw([224, 224, 224]));
    assert_eq!(found.len(), 1);
    assert!(
        found[0].starts_with("The colour of the text “Word” is #FFFFFF on the board and #E0E0E0")
    );
}

#[test]
fn rendered_glyphs_of_the_same_colour_do_not_warn() {
    // The board and Mac shot of “Enter a name.”, cropped to the text bounds.
    // The Mac's accessibility style gives a lighter colour than the glyphs.
    let board =
        Picture::decode(include_bytes!("../../tests/fixtures/error-text-board.png")).unwrap();
    let shot = Picture::decode(include_bytes!("../../tests/fixtures/error-text-shot.png")).unwrap();
    let drawn = |picture: &Picture, colour| {
        let mut element = labelled(Role::Text, "Enter a name.", Some(colour));
        element.bounds.width = f64::from(picture.width);
        element.bounds.height = f64::from(picture.height);
        [element]
    };
    let b = drawn(&board, "#F26877FF");
    let s = drawn(&shot, "#F7808AFF");
    let found = crate::compare::compare(
        Platform::Android,
        &b,
        &s,
        crate::compare::Slots::NONE,
        false,
    );
    let warnings = pairs(
        Platform::Mac,
        &side(&b, &board),
        &side(&s, &shot),
        &found.pairs,
        &[],
    );
    assert!(warnings.is_empty(), "{warnings:?}");
}

#[test]
fn glyphs_keep_their_colour_when_edge_pixels_outnumber_stem_pixels() {
    for (background, ink, edge) in [
        ([40, 40, 48], [240, 240, 240], [140, 140, 144]),
        ([240, 240, 240], [20, 20, 28], [130, 130, 134]),
    ] {
        let draw = |edge| {
            picture(8, 8, |x, _| match x {
                1 | 3 => edge,
                2 => ink,
                _ => background,
            })
        };
        let board = draw(ink);
        let shot = draw(edge);
        let warnings = warn(Role::Text, &board, &shot);
        assert!(warnings.is_empty(), "{warnings:?}");
    }
}

#[test]
fn text_ignores_a_border_line_that_crosses_its_box() {
    let background = [40, 40, 48];
    let ink = [236, 236, 238];
    let border = [74, 74, 85];
    let board = picture(8, 8, |x, y| if x == 1 && y > 0 { ink } else { background });
    // The shot's box also holds the row of a border above the text, a line
    // with more pixels than any one colour of the glyphs, which a corner of
    // the menu leaves short of the box's whole width.
    let shot = picture(8, 8, |x, y| match (x, y) {
        (0..=5, 0) => border,
        (_, 0) => [24, 24, 35],
        (1, 1..=4) => ink,
        _ => background,
    });
    let warnings = warn(Role::Text, &board, &shot);
    assert!(warnings.is_empty(), "{warnings:?}");
}

/// A box moved by the shift between the pictures, or cut by a clip, can end
/// on a stem, which fills most of its edge column but not the rows of the
/// line above and below the glyphs: its colour is still the text's.
#[test]
fn a_stem_on_the_box_s_edge_keeps_its_colour() {
    let draw = |ink: Rgb| {
        picture(8, 8, move |x, y| match (x, y) {
            (0..=2, 1..=6) => ink,
            _ => [40, 40, 48],
        })
    };
    let found = warn(Role::Text, &draw([255, 255, 255]), &draw([224, 224, 224]));
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].starts_with("The colour of the text “Word” is #FFFFFF on the board and #E0E0E0"),
        "{found:?}"
    );
}

/// mac.component.table.selected: the label "Uploading" spans the storage
/// chip's filled part and its unfilled part, which reaches the box's right
/// edge. The unfilled part lies a ΔE of 10 from the fill, just inside it on
/// the board and just past it in the shot, where it has more pixels than the
/// glyphs.
#[test]
fn text_ignores_a_second_surface_that_fills_a_side_of_its_box() {
    let glyph = [242, 242, 244];
    let chip = |fill: Rgb, unfilled: Rgb| {
        picture(8, 8, move |x, y| match (x, y) {
            (1..=2, 2..=5) => glyph,
            (0..=4, _) => fill,
            _ => unfilled,
        })
    };
    let board = chip([133, 93, 119], [97, 73, 94]);
    let shot = chip([133, 94, 120], [96, 73, 95]);
    let warnings = warn(Role::Text, &board, &shot);
    assert!(warnings.is_empty(), "{warnings:?}");
}

#[test]
fn text_ignores_a_contrasting_control_inside_its_bounds() {
    let ink = [155, 155, 162];
    let background = [34, 34, 48];
    let board = picture(8, 8, |x, _| match x {
        1..=3 => ink,
        4 => [238, 152, 193],
        _ => background,
    });
    let shot = glyphs(ink, background);
    let warnings = warn(Role::Text, &board, &shot);
    assert!(warnings.is_empty(), "{warnings:?}");
}

#[test]
fn text_warns_when_only_one_picture_has_measurable_glyph_colour() {
    let background = [40, 40, 48];
    let visible = glyphs([240, 240, 240], background);
    let flat = picture(8, 8, |_, _| background);
    assert_eq!(
        warn(Role::Text, &visible, &flat),
        ["The checker found no measurable glyph colour for the text “Word” in the shot."]
    );
    assert_eq!(
        warn(Role::Text, &flat, &visible),
        ["The checker found no measurable glyph colour for the text “Word” on the board."]
    );
    assert!(warn(Role::Text, &flat, &flat).is_empty());
}

/// A picture of an 8 x 8 element box that a covering element hides: the
/// pictures differ, as they do when the covering view draws different pixels.
fn warn_with_cover(
    cover: impl Fn(&mut Vec<drawing::element_list::Element>),
    board: &Picture,
    shot: &Picture,
) -> Vec<String> {
    let mut b = vec![labelled(Role::Text, "Word", None)];
    let s = [labelled(Role::Text, "Word", None)];
    cover(&mut b);
    let found = crate::compare::compare(
        Platform::Android,
        &b,
        &s,
        crate::compare::Slots::NONE,
        false,
    );
    pairs(
        Platform::Mac,
        &side(&b, board),
        &side(&s, shot),
        &found.pairs,
        &[],
    )
    .iter()
    .map(Warning::sentence)
    .collect()
}

fn sheet(parent: Option<usize>, bounds: Bounds) -> drawing::element_list::Element {
    let mut sheet = crate::compare::normalize::tests::element(Role::Other, None, parent);
    sheet.bounds = bounds;
    sheet
}

#[test]
fn an_element_that_a_later_element_covers_is_compared_for_no_colour() {
    let draw = |ink: Rgb| glyphs(ink, [40, 40, 48]);
    let (board, shot) = (draw([255, 255, 255]), draw([224, 224, 224]));
    let covering = Bounds {
        x: -2.0,
        y: -2.0,
        width: 20.0,
        height: 20.0,
    };
    // A sheet drawn after the text, beyond its box, hides it.
    assert!(warn_with_cover(|list| list.push(sheet(None, covering)), &board, &shot).is_empty());
    // The same box listed before the text hides nothing: no Mac list holds an
    // element before the page it covers.
    assert_eq!(
        warn_with_cover(|list| list.insert(0, sheet(None, covering)), &board, &shot).len(),
        1
    );
    // A box that holds the text, as its parent, hides nothing.
    let mut text = labelled(Role::Text, "Word", None);
    text.parent = Some(0);
    let held = vec![sheet(None, covering), text];
    let found = crate::compare::compare(
        Platform::Android,
        &held,
        &held,
        crate::compare::Slots::NONE,
        false,
    );
    assert_eq!(
        pairs(
            Platform::Mac,
            &side(&held, &board),
            &side(&held, &shot),
            &found.pairs,
            &[]
        )
        .len(),
        1
    );
}

#[test]
fn a_later_element_that_covers_part_of_the_box_hides_its_colours() {
    let draw = |ink: Rgb| glyphs(ink, [40, 40, 48]);
    let (board, shot) = (draw([255, 255, 255]), draw([224, 224, 224]));
    let over = |x: f64| Bounds {
        x,
        y: 0.0,
        width: 8.0,
        height: 8.0,
    };
    // The box's right half is a sheet's, and the glyph is cut: its colour
    // says nothing of the element.
    assert!(warn_with_cover(|list| list.push(sheet(None, over(4.0))), &board, &shot).is_empty());
    // Another box that overlaps by no more than the edge tolerance hides
    // nothing.
    assert_eq!(
        warn_with_cover(|list| list.push(sheet(None, over(6.0))), &board, &shot).len(),
        1
    );
    assert_eq!(
        warn_with_cover(|list| list.push(sheet(None, over(8.0))), &board, &shot).len(),
        1
    );
}

/// An 8 x 8 box of text on `background`: every pixel of the first three
/// columns draws `ink` at a coverage that falls from `peak` by 0.04 for each
/// step along the box, so no coverage fills more than a few pixels, as a thin
/// glyph does.
fn thin_glyphs(background: Rgb, ink: Rgb, peak: f64) -> Picture {
    picture(8, 8, move |x, y| {
        if !GLYPH_COLUMNS.contains(&x) {
            return background;
        }
        let coverage = peak - 0.04 * f64::from(y + 2 * (x - 1));
        std::array::from_fn(|c| {
            let (back, front) = (f64::from(background[c]), f64::from(ink[c]));
            (back + coverage * (front - back)).round() as u8
        })
    })
}

#[test]
fn a_glyph_that_never_reaches_full_coverage_reads_as_the_colour_it_is_a_part_of() {
    let background = [17, 17, 27];
    let ink = [106, 106, 122];
    let full = glyphs(ink, background);
    // The shot's glyphs peak at 0.85 of the drawn colour, on another
    // background of the same dark.
    let thin = thin_glyphs([15, 15, 24], ink, 0.85);
    assert_eq!(warn(Role::Text, &full, &thin), Vec::<String>::new());
    // The board can be the thin side.
    assert!(warn(Role::Text, &thin, &full).is_empty());
}

#[test]
fn a_glyph_that_never_reaches_full_coverage_still_warns_when_too_dim_or_off_hue() {
    let background = [17, 17, 27];
    let full = |ink: Rgb| glyphs(ink, background);
    // A peak of 0.6 is another colour, not a thin render of this one.
    let dim = thin_glyphs(background, [106, 106, 122], 0.6);
    assert_eq!(warn(Role::Text, &full([106, 106, 122]), &dim).len(), 1);
    // A thin render of another hue is not this colour either.
    let other = thin_glyphs(background, [122, 106, 106], 0.85);
    assert_eq!(warn(Role::Text, &full([106, 106, 122]), &other).len(), 1);
}

#[test]
fn a_dimmer_glyph_that_fills_its_strokes_still_warns() {
    // The glyphs cover whole columns in both pictures: 0.87 of the board's
    // colour is the colour drawn, not a partial coverage.
    let background = [46, 46, 57];
    let draw = |ink: Rgb| glyphs(ink, background);
    assert_eq!(
        warn(Role::Text, &draw([187, 187, 192]), &draw([168, 168, 179])).len(),
        1
    );
}

/// An Android window: a tree of its own whose root's native role says so.
fn window(native: &str, bounds: Bounds) -> drawing::element_list::Element {
    let mut window = sheet(None, bounds);
    window.native = native.to_string();
    window
}

/// How many colour warnings the `list` of <platform> gives, as the board's
/// and the shot's list, when the pictures differ only in the glyph colour.
fn warnings_in(platform: Platform, list: Vec<drawing::element_list::Element>) -> usize {
    let draw = |ink: Rgb| glyphs(ink, [40, 40, 48]);
    let (board, shot) = (draw([255, 255, 255]), draw([224, 224, 224]));
    let found = crate::compare::compare(
        Platform::Android,
        &list,
        &list,
        crate::compare::Slots::NONE,
        false,
    );
    pairs(
        platform,
        &side(&list, &board),
        &side(&list, &shot),
        &found.pairs,
        &[],
    )
    .len()
}

const OVER: Bounds = Bounds {
    x: -2.0,
    y: -2.0,
    width: 20.0,
    height: 20.0,
};

/// A page root that holds the text, and the text, which sits inside OVER.
fn page_with_text() -> Vec<drawing::element_list::Element> {
    let page = Bounds {
        x: -50.0,
        y: -50.0,
        width: 200.0,
        height: 200.0,
    };
    let mut text = labelled(Role::Text, "Word", None);
    text.parent = Some(0);
    vec![sheet(None, page), text]
}

#[test]
fn an_android_window_listed_before_the_page_hides_the_page_s_text_colours() {
    // The reader lists an Android menu or dialog before the page it opens
    // over, though it draws it on top: the window's pixels are in the text's
    // box.
    for native in ["menu", "dialog"] {
        let mut list = page_with_text();
        list.insert(0, window(native, OVER));
        list[2].parent = Some(1);
        assert_eq!(warnings_in(Platform::Android, list.clone()), 0);
        // A Mac lists nothing before its page.
        assert_eq!(warnings_in(Platform::Mac, list), 1);
    }
    // A window beside the text hides nothing, and neither does a tree that is
    // no window.
    let mut beside = page_with_text();
    beside.insert(0, window("menu", Bounds { x: 20.0, ..OVER }));
    beside[2].parent = Some(1);
    assert_eq!(warnings_in(Platform::Android, beside), 1);
    let mut plain = page_with_text();
    plain.insert(0, sheet(None, OVER));
    plain[2].parent = Some(1);
    assert_eq!(warnings_in(Platform::Android, plain), 1);
}

#[test]
fn an_android_window_is_covered_by_a_later_window_and_by_neither_an_earlier_one_nor_the_page() {
    // An outer window, a window inside it, then the page: the inner window
    // lies over the outer one, and the page under both.
    let mut text = labelled(Role::Text, "Word", None);
    text.parent = Some(0);
    let outer_text = vec![
        window("dialog", OVER),
        text.clone(),
        window("menu", OVER),
        sheet(None, OVER),
    ];
    assert_eq!(warnings_in(Platform::Android, outer_text), 0);
    text.parent = Some(1);
    let inner_text = vec![
        window("dialog", OVER),
        window("menu", OVER),
        text,
        sheet(None, OVER),
    ];
    assert_eq!(warnings_in(Platform::Android, inner_text), 1);
}

#[test]
fn an_android_shot_s_own_list_never_covers_a_text() {
    // The harness writes no window role, so a page element listed after a
    // window's text in the shot says nothing of what lies over what.
    let draw = |ink: Rgb| glyphs(ink, [40, 40, 48]);
    let (board, shot) = (draw([255, 255, 255]), draw([224, 224, 224]));
    let beside = Bounds { x: 30.0, ..OVER };
    let board_list = vec![labelled(Role::Text, "Word", None), sheet(None, beside)];
    let shot_list = vec![labelled(Role::Text, "Word", None), sheet(None, OVER)];
    let found = crate::compare::compare(
        Platform::Android,
        &board_list,
        &shot_list,
        crate::compare::Slots::NONE,
        false,
    );
    let warned = |platform| {
        pairs(
            platform,
            &side(&board_list, &board),
            &side(&shot_list, &shot),
            &found.pairs,
            &[],
        )
        .len()
    };
    assert_eq!(warned(Platform::Android), 1);
    assert_eq!(warned(Platform::Mac), 0);
}

#[test]
fn a_board_element_the_reader_marked_covered_or_untested_has_no_colour_findings() {
    // The reader records a text a scrim covers or a sheet clips, which no
    // element list shows on a Mac, where the modal has no element.
    let draw = |ink: Rgb| glyphs(ink, [40, 40, 48]);
    let (board, shot) = (draw([255, 255, 255]), draw([224, 224, 224]));
    let on = |cover: Cover| {
        let mut b = [labelled(Role::Text, "Word", None)];
        b[0].cover = cover;
        let s = [labelled(Role::Text, "Word", None)];
        let found = crate::compare::compare(
            Platform::Android,
            &b,
            &s,
            crate::compare::Slots::NONE,
            false,
        );
        pairs(
            Platform::Mac,
            &side(&b, &board),
            &side(&s, &shot),
            &found.pairs,
            &[],
        )
        .len()
    };
    assert_eq!(on(Cover::Clear), 1);
    assert_eq!(on(Cover::Covered), 0);
    assert_eq!(on(Cover::Untested), 0);
    assert_eq!(on(Cover::Clipped), 0);
}

/// A picture <width> by <height> points at scale 1, black, with each of
/// <fills> painted over it in turn, and each of <glyphs> drawn as vertical
/// strokes, one point wide every third point, as a text's letters are.
fn drawn(width: u32, height: u32, fills: &[(Bounds, Rgb)], glyphs: &[(Bounds, Rgb)]) -> Picture {
    let inside = |b: &Bounds, x: u32, y: u32| {
        let (x, y) = (f64::from(x) + 0.5, f64::from(y) + 0.5);
        x >= b.x && x < b.x + b.width && y >= b.y && y < b.y + b.height
    };
    picture(width, height, |x, y| {
        let glyph = glyphs
            .iter()
            .find(|(b, _)| x % 3 == 0 && inside(b, x, y))
            .map(|(_, c)| *c);
        let fill = fills
            .iter()
            .rev()
            .find(|(b, _)| inside(b, x, y))
            .map(|(_, c)| *c);
        glyph.or(fill).unwrap_or([0, 0, 0])
    })
}

fn boxed(
    role: Role,
    words: &str,
    (x, y, width, height): (f64, f64, f64, f64),
) -> drawing::element_list::Element {
    let mut e = labelled(role, words, None);
    e.bounds = Bounds {
        x,
        y,
        width,
        height,
    };
    e
}

/// The colour warnings of <platform>'s pair of lists, with no measured move.
fn colour_warnings(
    platform: Platform,
    (b, board): (&[drawing::element_list::Element], &Picture),
    (s, shot): (&[drawing::element_list::Element], &Picture),
) -> Vec<String> {
    let found = crate::compare::compare(platform, b, s, crate::compare::Slots::NONE, false);
    pairs(platform, &side(b, board), &side(s, shot), &found.pairs, &[])
        .iter()
        .map(Warning::sentence)
        .collect()
}

const CAPTION: Rgb = [0x1B, 0x16, 0x33];
const GLYPH_WHITE: Rgb = [0xFF, 0xFF, 0xFF];

#[test]
fn a_text_whose_shot_box_is_the_whole_caption_strip_reads_its_colour_where_its_glyphs_are() {
    // ios.component.lightbox.one-image: "front.jpg" is (176.8, 464.7,
    // 48.3 x 14.3) on the board and the whole caption strip (0, 452,
    // 402 x 68) in the shot. Both draw the name white on black, beside the
    // strip's purple.
    let strip = Bounds {
        x: 0.0,
        y: 482.0,
        width: 402.0,
        height: 38.0,
    };
    let name = Bounds {
        x: 178.0,
        y: 467.0,
        width: 45.0,
        height: 10.0,
    };
    let pictured = drawn(402, 520, &[(strip, CAPTION)], &[(name, GLYPH_WHITE)]);
    let board = [boxed(Role::Text, "front.jpg", (176.8, 464.7, 48.3, 14.3))];
    let shot = [boxed(Role::Text, "front.jpg", (0.0, 452.0, 402.0, 68.0))];
    assert_eq!(
        colour_warnings(Platform::Ios, (&board, &pictured), (&shot, &pictured)),
        Vec::<String>::new()
    );
}

#[test]
fn a_badge_whose_shot_box_is_the_whole_avatar_reads_its_colour_in_the_badge() {
    // ios.library.person-edit: "Main" is the badge (36, 206.3, 25.1 x 12.3)
    // on the board and the whole avatar (21, 160, 70 x 70) in the shot. The
    // badge draws the same dark letters on pink on both sides, and the shot
    // draws it 2 pt right and 1 pt down, as the measured move says.
    let pink: Rgb = [0xEE, 0x98, 0xC1];
    let letters: Rgb = [0x40, 0x18, 0x3D];
    let avatar = Bounds {
        x: 21.0,
        y: 160.0,
        width: 70.0,
        height: 70.0,
    };
    let badge = |dx: f64, dy: f64| {
        let fills = [
            (avatar, [0x55, 0x55, 0x60]),
            (
                Bounds {
                    x: 36.0 + dx,
                    y: 206.3 + dy,
                    width: 25.1,
                    height: 12.3,
                },
                pink,
            ),
        ];
        let glyphs = [(
            Bounds {
                x: 39.0 + dx,
                y: 208.5 + dy,
                width: 19.0,
                height: 8.0,
            },
            letters,
        )];
        drawn(402, 300, &fills, &glyphs)
    };
    let board = [boxed(Role::Text, "Main", (36.0, 206.3, 25.1, 12.3))];
    let shot = [boxed(Role::Text, "Main", (21.0, 160.0, 70.0, 70.0))];
    let (board_picture, shot_picture) = (badge(0.0, 0.0), badge(2.0, 1.0));
    let found = crate::compare::compare(
        Platform::Ios,
        &board,
        &shot,
        crate::compare::Slots::NONE,
        false,
    );
    let moved = crate::compare::geometry::Move {
        board: board[0].bounds,
        shot: shot[0].bounds,
        shot_index: 0,
        by: (0.0, 0.0),
        shift: Some((2.0, 1.0)),
    };
    assert!(
        pairs(
            Platform::Ios,
            &side(&board, &board_picture),
            &side(&shot, &shot_picture),
            &found.pairs,
            &[moved],
        )
        .is_empty()
    );
}

#[test]
fn a_run_of_texts_in_two_colours_the_shot_reads_as_one_reads_each_text_apart() {
    // ios.component.usage-key.library: the board's grey "Library" (12, 0.7,
    // 39.5 x 14.3) and white "2.4 GB" (55.5, 0.7, 38.9 x 14.3) are the shot's
    // one "Library, 2.4 GB" (0, 0.8, 94.6 x 14.3), in the same colours. The
    // shot's font sets "2.4 GB" narrower, so white is the most of the board's
    // glyphs and grey the most of the shot's.
    let grey: Rgb = [0xA8, 0xA8, 0xB3];
    let white: Rgb = [0xF2, 0xF2, 0xF4];
    let glyph = |x: f64, width: f64, colour: Rgb| {
        (
            Bounds {
                x,
                y: 3.0,
                width,
                height: 10.0,
            },
            colour,
        )
    };
    let board_picture = drawn(
        95,
        16,
        &[],
        &[glyph(13.0, 30.0, grey), glyph(57.0, 36.0, white)],
    );
    let shot_picture = drawn(
        95,
        16,
        &[],
        &[glyph(13.0, 30.0, grey), glyph(57.0, 24.0, white)],
    );
    let board = [
        boxed(Role::Text, "Library", (12.0, 0.7, 39.5, 14.3)),
        boxed(Role::Text, "2.4 GB", (55.5, 0.7, 38.9, 14.3)),
    ];
    let shot = [boxed(Role::Text, "Library, 2.4 GB", (0.0, 0.8, 94.6, 14.3))];
    assert_eq!(
        colour_warnings(
            Platform::Ios,
            (&board, &board_picture),
            (&shot, &shot_picture)
        ),
        Vec::<String>::new()
    );
}

#[test]
fn a_text_whose_glyphs_differ_in_colour_in_boxes_of_one_size_still_warns() {
    // ios.welcome.opening.damaged: "The library did not open" draws #F2F2F4
    // on the board and grey in the shot.
    let text = Bounds {
        x: 22.0,
        y: 12.0,
        width: 150.0,
        height: 10.0,
    };
    let list = [boxed(
        Role::Text,
        "The library did not open",
        (20.0, 10.0, 155.0, 14.0),
    )];
    assert_eq!(
        colour_warnings(
            Platform::Ios,
            (&list, &drawn(200, 40, &[], &[(text, [0xF2, 0xF2, 0xF4])])),
            (&list, &drawn(200, 40, &[], &[(text, [0xA8, 0xA8, 0xB3])])),
        ),
        [
            "The colour of the text “The library did not open” is #F2F2F4 on the board and #A8A8B3 in the shot"
        ]
    );
}

use super::*;
use crate::compare::normalize::tests::element;

pub(crate) const GREY: [u8; 3] = [40, 40, 48];
pub(crate) const WHITE: [u8; 3] = [240, 240, 240];
/// A fill ΔE 5 from [`GREY`]: past the colour tolerance and short of the
/// foreground threshold.
pub(crate) const FILL: [u8; 3] = [56, 56, 64];

/// A picture `width` by `height` points at `scale` pixels to the point,
/// grey, with each of `shapes` filled in its colour, later shapes over
/// earlier ones. A pixel takes a shape's colour when its middle lies in it.
pub(crate) fn painted(
    width: f64,
    height: f64,
    scale: f64,
    shapes: &[(Bounds, [u8; 3])],
) -> Picture {
    let (columns, rows) = ((width * scale) as u32, (height * scale) as u32);
    let mut pixels = Vec::with_capacity((columns * rows * 4) as usize);
    for y in 0..rows {
        for x in 0..columns {
            let (px, py) = ((f64::from(x) + 0.5) / scale, (f64::from(y) + 0.5) / scale);
            let colour = shapes
                .iter()
                .rev()
                .find(|(at, _)| {
                    px >= at.x && px < at.x + at.width && py >= at.y && py < at.y + at.height
                })
                .map_or(GREY, |(_, colour)| *colour);
            pixels.extend([colour[0], colour[1], colour[2], 255]);
        }
    }
    Picture {
        width: columns,
        height: rows,
        pixels,
    }
}

pub(crate) fn at(x: f64, y: f64, width: f64, height: f64) -> Bounds {
    Bounds {
        x,
        y,
        width,
        height,
    }
}

/// The entry of the text at index <index>, with <folded> folded into it.
fn text_entry(index: usize, folded: &[usize]) -> Entry {
    Entry {
        index,
        folded: folded.to_vec(),
        kind: Role::Text,
        words: String::new(),
        value: String::new(),
        enabled: None,
        selected: false,
        focused: None,
        selection: None,
    }
}

fn side<'a>(elements: &'a [Element], picture: &'a Picture, unshot: &'a [Bounds]) -> Side<'a> {
    Side {
        elements,
        picture,
        scale: 2.0,
        unshot,
        animated: &[],
        pictures: &[],
    }
}

fn ink_of(picture: &Picture, area: Bounds, hidden: &[Bounds]) -> Result<Option<Ink>, Unmeasured> {
    Inked::new(&side(&[], picture, &[]), hidden).ink(area, Background::Ring)
}

/// The ink of a drawing with no faint part: its core is its whole.
fn solid(at: Bounds) -> Ink {
    Ink {
        core: at,
        whole: at,
    }
}

#[test]
fn the_ink_is_the_bounds_of_what_differs_from_the_background_around_the_area() {
    let picture = painted(100.0, 60.0, 2.0, &[(at(20.5, 10.0, 12.0, 8.5), WHITE)]);
    assert_eq!(
        ink_of(&picture, at(10.0, 5.0, 60.0, 30.0), &[]),
        Ok(Some(solid(at(20.5, 10.0, 12.0, 8.5))))
    );
}

#[test]
fn a_drawing_that_fills_most_of_its_area_is_the_ink_and_not_its_background() {
    // A track 4 pt thick in a box 6 pt high: the colour around the box is the
    // background, though the track fills most of the box.
    let picture = painted(100.0, 60.0, 2.0, &[(at(10.0, 20.0, 80.0, 4.0), WHITE)]);
    assert_eq!(
        ink_of(&picture, at(10.0, 19.0, 80.0, 6.0), &[]),
        Ok(Some(solid(at(10.0, 20.0, 80.0, 4.0))))
    );
}

#[test]
fn a_shape_on_a_fill_counts_against_the_fill_around_it() {
    // A white label on a dark card, the area inside the card.
    let card = [52, 52, 120];
    let picture = painted(
        100.0,
        60.0,
        2.0,
        &[
            (at(0.0, 0.0, 100.0, 60.0), card),
            (at(30.0, 20.0, 20.0, 10.0), WHITE),
        ],
    );
    assert_eq!(
        ink_of(&picture, at(20.0, 15.0, 40.0, 20.0), &[]),
        Ok(Some(solid(at(30.0, 20.0, 20.0, 10.0))))
    );
}

#[test]
fn an_area_at_the_picture_s_edge_takes_its_background_from_inside_there() {
    let picture = painted(100.0, 60.0, 2.0, &[(at(4.0, 4.0, 10.0, 10.0), WHITE)]);
    assert_eq!(
        ink_of(&picture, at(0.0, 0.0, 30.0, 30.0), &[]),
        Ok(Some(solid(at(4.0, 4.0, 10.0, 10.0))))
    );
}

#[test]
fn an_area_that_draws_nothing_has_no_ink() {
    let picture = painted(100.0, 60.0, 2.0, &[(at(60.0, 4.0, 10.0, 10.0), WHITE)]);
    assert_eq!(ink_of(&picture, at(0.0, 0.0, 30.0, 30.0), &[]), Ok(None));
}

#[test]
fn an_area_outside_the_picture_is_not_measured() {
    let picture = painted(100.0, 60.0, 2.0, &[(at(10.0, 10.0, 10.0, 10.0), WHITE)]);
    assert_eq!(
        ink_of(&picture, at(0.0, 70.0, 30.0, 20.0), &[]),
        Err(Unmeasured::NoPixels)
    );
}

#[test]
fn an_area_whose_surroundings_are_hidden_is_not_measured() {
    // Four hidden bands cover every pixel around the area and none inside it.
    let picture = painted(100.0, 60.0, 2.0, &[(at(10.0, 10.0, 10.0, 10.0), WHITE)]);
    let ring = [
        at(0.0, 0.0, 100.0, 10.0),
        at(0.0, 20.0, 100.0, 40.0),
        at(0.0, 0.0, 10.0, 60.0),
        at(20.0, 0.0, 80.0, 60.0),
    ];
    assert_eq!(
        ink_of(&picture, at(10.0, 10.0, 10.0, 10.0), &ring),
        Err(Unmeasured::BackgroundHidden)
    );
}

#[test]
fn an_area_whose_pixels_are_hidden_is_not_measured() {
    let picture = painted(100.0, 60.0, 2.0, &[(at(10.0, 10.0, 10.0, 10.0), WHITE)]);
    assert_eq!(
        ink_of(
            &picture,
            at(5.0, 5.0, 20.0, 20.0),
            &[at(5.0, 5.0, 20.0, 20.0)]
        ),
        Err(Unmeasured::AreaHidden)
    );
}

#[test]
fn a_hidden_area_is_left_out_of_the_ink_and_the_background() {
    let picture = painted(
        100.0,
        60.0,
        2.0,
        &[
            (at(10.0, 10.0, 10.0, 10.0), WHITE),
            (at(40.0, 10.0, 10.0, 10.0), WHITE),
        ],
    );
    assert_eq!(
        ink_of(
            &picture,
            at(5.0, 5.0, 50.0, 20.0),
            &[at(35.0, 5.0, 20.0, 20.0)]
        ),
        Ok(Some(solid(at(10.0, 10.0, 10.0, 10.0))))
    );
}

#[test]
fn text_columns_with_a_hidden_sample_use_the_ring_colour() {
    let area = at(5.0, 5.0, 90.0, 20.0);
    let picture = painted(
        100.0,
        30.0,
        2.0,
        &[
            (at(0.0, 0.0, 70.0, 30.0), [72, 74, 74]),
            (at(70.0, 0.0, 30.0, 30.0), [54, 48, 62]),
            (at(20.0, 10.0, 10.0, 10.0), WHITE),
        ],
    );
    let mut text = element(Role::Text, Some("Label"), None);
    text.bounds = area;
    let elements = [text];
    let side = side(&elements, &picture, &[]);
    let inked = Inked::new(&side, &[at(75.0, 4.5, 5.0, 0.5)]);
    assert_eq!(
        inked.ink(
            area,
            Background::for_role(&text_entry(0, &[]), Platform::Mac)
        ),
        Ok(Some(solid(at(20.0, 5.0, 60.0, 20.0))))
    );
}

#[test]
fn an_android_dialog_samples_its_surface_over_page_text() {
    use crate::compare::normalize::entries;
    use crate::render::read::{Name, Origin, Raw, build};
    use crate::shots::Cover;

    let node = |id: &str, role: &str, words: &str, bounds, children: Vec<String>| Raw {
        id: id.into(),
        chrome_role: role.into(),
        name: Some(Name {
            text: words.into(),
            origin: Origin::Given,
        }),
        children,
        geometry: Some(
            serde_json::from_value(serde_json::json!({
                "bounds": bounds,
                "node": if role == "dialog" { "element" } else { "text" },
                "current": false,
                "secret": false,
                "in_selected": false,
                "cover": Cover::Clear,
            }))
            .unwrap(),
        ),
        ..Raw::default()
    };
    let area = at(5.0, 5.0, 20.0, 10.0);
    let raw = [
        Raw {
            id: "page".into(),
            chrome_role: "RootWebArea".into(),
            children: vec!["under".into(), "dialog".into()],
            ..Raw::default()
        },
        node(
            "under",
            "StaticText",
            "Page text",
            at(19.0, 3.0, 4.0, 3.0),
            vec![],
        ),
        node(
            "dialog",
            "dialog",
            "Alert",
            at(1.0, 1.0, 28.0, 18.0),
            vec!["message".into()],
        ),
        node("message", "StaticText", "Dialog text", area, vec![]),
    ];
    let elements = build(&raw, Platform::Android).unwrap();
    let entries = entries(&elements);
    let entry = entries.iter().find(|e| e.words == "Dialog text").unwrap();
    let glyph = at(9.0, 8.0, 6.0, 4.0);
    let picture = painted(
        30.0,
        20.0,
        2.0,
        &[(at(19.0, 1.0, 4.0, 18.0), [90, 90, 90]), (glyph, WHITE)],
    );
    assert_eq!(
        Inked::new(&side(&elements, &picture, &[]), &[])
            .ink(area, Background::for_role(entry, Platform::Android)),
        Ok(Some(solid(glyph)))
    );
}

#[test]
fn the_measured_text_box_does_not_hide_its_own_column_samples() {
    // The box starts at 24.3 pt: the area rounds to start at row 49, and the
    // box, rounded outward, also covers row 48, which is the row above the
    // area. The area is taller than the box, as when the other side's box is.
    let glyph = at(3.0, 24.5, 2.0, 0.5);
    let picture = painted(
        10.0,
        40.0,
        2.0,
        &[
            (at(0.0, 0.0, 10.0, 24.5), [64, 64, 64]),
            (at(0.0, 24.5, 10.0, 0.5), [72, 72, 72]),
            (at(0.0, 25.0, 10.0, 0.5), [80, 80, 80]),
            (at(0.0, 25.5, 10.0, 14.5), [88, 88, 88]),
            (glyph, WHITE),
        ],
    );
    let mut text = element(Role::Text, Some("Label"), None);
    text.bounds = at(0.0, 24.3, 10.0, 1.0);
    let elements = [text.clone()];
    let side = side(&elements, &picture, &[]);
    let inked = Inked::new(&side, &[]);
    assert_eq!(
        inked.ink(
            // The area the other side's taller box grows this one to.
            at(0.0, 24.3, 10.0, 1.4),
            Background::for_role(&text_entry(0, &[]), Platform::Mac)
        ),
        Ok(Some(solid(glyph)))
    );
}

/// A picture and the glyph it draws for the fractional-box tests: the area
/// that starts at 24.3 pt has the shaded row 48 above it.
fn shaded_rows() -> (Picture, Bounds) {
    let glyph = at(3.0, 24.5, 2.0, 0.5);
    let picture = painted(
        10.0,
        40.0,
        2.0,
        &[
            (at(0.0, 0.0, 10.0, 24.5), [64, 64, 64]),
            (at(0.0, 24.5, 10.0, 0.5), [72, 72, 72]),
            (at(0.0, 25.0, 10.0, 0.5), [80, 80, 80]),
            (at(0.0, 25.5, 10.0, 14.5), [88, 88, 88]),
            (glyph, WHITE),
        ],
    );
    (picture, glyph)
}

#[test]
fn the_texts_folded_into_the_measured_text_do_not_hide_its_column_samples() {
    let (picture, glyph) = shaded_rows();
    let mut first = element(Role::Text, Some("One"), None);
    first.bounds = at(0.0, 24.3, 10.0, 0.4);
    let mut last = element(Role::Text, Some("Two"), None);
    last.bounds = at(0.0, 24.3, 10.0, 1.0);
    let elements = [first, last];
    let side = side(&elements, &picture, &[]);
    let inked = Inked::new(&side, &[]);
    assert_eq!(
        inked.ink(
            at(0.0, 24.3, 10.0, 1.4),
            Background::for_role(&text_entry(0, &[1]), Platform::Mac)
        ),
        Ok(Some(solid(glyph)))
    );
}

#[test]
fn the_inner_half_of_a_selectable_text_does_not_hide_its_column_samples() {
    let (picture, glyph) = shaded_rows();
    let mut outer = element(Role::Text, Some("Label"), None);
    outer.bounds = at(0.0, 24.3, 10.0, 1.0);
    let mut inner = outer.clone();
    inner.parent = Some(0);
    let elements = [outer, inner];
    let side = side(&elements, &picture, &[]);
    let inked = Inked::new(&side, &[]);
    assert_eq!(
        inked.ink(
            at(0.0, 24.3, 10.0, 1.4),
            Background::for_role(&text_entry(0, &[]), Platform::Mac)
        ),
        Ok(Some(solid(glyph)))
    );
}

#[test]
fn text_ink_leaves_out_the_shade_between_two_samples() {
    let area = at(0.0, 1.0, 10.0, 0.5);
    let glyph = at(3.0, 1.0, 2.0, 0.5);
    let picture = painted(
        10.0,
        3.0,
        2.0,
        &[
            (at(0.0, 0.5, 10.0, 0.5), [64, 64, 64]),
            (at(0.0, 1.0, 10.0, 0.5), [76, 76, 76]),
            (at(0.0, 1.5, 10.0, 0.5), [88, 88, 88]),
            (glyph, WHITE),
        ],
    );
    let mut text = element(Role::Text, Some("Label"), None);
    text.bounds = area;
    let elements = [text];
    let side = side(&elements, &picture, &[]);
    let inked = Inked::new(&side, &[]);
    assert_eq!(
        inked.ink(
            area,
            Background::for_role(&text_entry(0, &[]), Platform::Mac)
        ),
        Ok(Some(solid(glyph)))
    );
}

#[test]
fn a_hidden_area_hides_each_pixel_it_covers_part_of() {
    // The hidden area ends a fifth of a pixel into the column at 49.5 pt,
    // where the other side's drawing at the area's edge lands.
    let picture = painted(
        100.0,
        60.0,
        2.0,
        &[
            (at(10.0, 10.0, 10.0, 10.0), WHITE),
            (at(49.5, 10.0, 0.5, 10.0), WHITE),
        ],
    );
    assert_eq!(
        ink_of(
            &picture,
            at(5.0, 5.0, 50.0, 20.0),
            &[at(35.0, 5.0, 14.6, 20.0)]
        ),
        Ok(Some(solid(at(10.0, 10.0, 10.0, 10.0))))
    );
}

#[test]
fn a_side_hides_what_the_other_does_not_draw_and_its_spinners() {
    let mut spinner = element(Role::Progress, Some("Loading"), None);
    spinner.bounds = at(40.0, 10.0, 10.0, 10.0);
    let mut bar = spinner.clone();
    bar.value = Some("40%".to_string());
    bar.bounds = at(0.0, 40.0, 100.0, 4.0);
    let elements = [spinner, bar];
    let picture = painted(100.0, 60.0, 2.0, &[]);
    let keyboard = [at(0.0, 50.0, 100.0, 10.0)];
    let hidden: Vec<Bounds> = hidden(&side(&elements, &picture, &keyboard)).collect();
    assert_eq!(
        hidden,
        [at(0.0, 50.0, 100.0, 10.0), at(40.0, 10.0, 10.0, 10.0)]
    );
}

#[test]
fn a_faint_fill_is_the_whole_of_the_ink_and_what_is_far_its_core() {
    // A white label on a panel filled ΔE 5 from the page.
    let picture = painted(
        100.0,
        60.0,
        2.0,
        &[
            (at(10.0, 10.0, 60.0, 30.0), FILL),
            (at(20.0, 20.0, 30.0, 10.0), WHITE),
        ],
    );
    assert_eq!(
        ink_of(&picture, at(5.0, 5.0, 70.0, 40.0), &[]),
        Ok(Some(Ink {
            core: at(20.0, 20.0, 30.0, 10.0),
            whole: at(10.0, 10.0, 60.0, 30.0),
        }))
    );
}

#[test]
fn an_area_with_nothing_far_from_the_background_draws_nothing() {
    let picture = painted(100.0, 60.0, 2.0, &[(at(10.0, 10.0, 60.0, 30.0), FILL)]);
    assert_eq!(ink_of(&picture, at(5.0, 5.0, 70.0, 40.0), &[]), Ok(None));
}

#[test]
fn a_colour_the_checker_reads_as_the_background_is_no_ink() {
    // A white label on a panel ΔE 0.6 from the page.
    let picture = painted(
        100.0,
        60.0,
        2.0,
        &[
            (at(10.0, 10.0, 60.0, 30.0), [42, 42, 50]),
            (at(20.0, 20.0, 30.0, 10.0), WHITE),
        ],
    );
    assert_eq!(
        ink_of(&picture, at(5.0, 5.0, 70.0, 40.0), &[]),
        Ok(Some(solid(at(20.0, 20.0, 30.0, 10.0))))
    );
}

#[test]
fn an_edge_whose_cores_differ_and_wholes_agree_is_read_at_the_wholes() {
    // A panel whose fill is faint on the board, where only its label is far,
    // and whose rim is far in the shot: one panel.
    let board = Ink {
        core: at(20.0, 20.0, 30.0, 10.0),
        whole: at(10.0, 10.0, 60.0, 30.0),
    };
    let shot = solid(at(10.0, 10.0, 60.0, 30.0));
    assert_eq!(
        edges(&board, &shot),
        (at(10.0, 10.0, 60.0, 30.0), at(10.0, 10.0, 60.0, 30.0))
    );
    // A shading whose last rows are far in the shot and faint on the board.
    let board = Ink {
        core: at(10.0, 10.0, 60.0, 20.0),
        whole: at(10.0, 8.0, 60.0, 28.0),
    };
    let shot = Ink {
        core: at(10.0, 10.0, 60.0, 23.5),
        whole: at(10.0, 8.0, 60.0, 28.0),
    };
    assert_eq!(
        edges(&board, &shot),
        (at(10.0, 10.0, 60.0, 26.0), at(10.0, 10.0, 60.0, 26.0))
    );
}

#[test]
fn a_fill_that_moved_as_a_whole_is_read_at_the_wholes() {
    // A capsule whose fill is far on the board and faint in the shot, where
    // only its label is far, drawn 1.75 pt further left in the shot: each
    // edge of the wholes lies past the tolerance, and the capsule keeps its
    // size.
    let board = solid(at(195.5, 174.0, 75.0, 34.0));
    let shot = Ink {
        core: at(211.0, 185.25, 41.25, 15.25),
        whole: at(193.75, 174.0, 75.0, 34.0),
    };
    assert_eq!(edges(&board, &shot), (board.whole, shot.whole));
}

#[test]
fn a_fill_that_moved_with_its_label_moved() {
    // A segment's label and its faint fill, both drawn 7.5 pt higher in the
    // shot: the fill around the label takes none of the move back.
    let board = Ink {
        core: at(20.0, 20.0, 30.0, 10.0),
        whole: at(10.0, 12.0, 50.0, 24.0),
    };
    let shot = Ink {
        core: at(20.0, 12.5, 30.0, 10.0),
        whole: at(10.0, 4.5, 50.0, 24.0),
    };
    assert_eq!(edges(&board, &shot), (board.core, shot.core));
}

#[test]
fn cores_within_the_tolerance_keep_their_own_edges() {
    // A track whose played part ends 1.5 pt later in the shot, and whose
    // faint unplayed part ends at the same place on both sides: the track
    // moved 1.5 pt, which the faint part does not take back.
    let board = Ink {
        core: at(41.0, 10.0, 198.0, 4.0),
        whole: at(41.0, 10.0, 330.0, 4.0),
    };
    let shot = Ink {
        core: at(42.5, 10.0, 198.0, 4.0),
        whole: at(42.5, 10.0, 329.0, 4.0),
    };
    assert_eq!(edges(&board, &shot), (board.core, shot.core));
}

#[test]
fn wholes_that_differ_take_nothing_back_from_the_cores() {
    // A row whose label moved 8 pt down, where the shot's area also takes in
    // a faint fill above the row: the wholes' tops differ by 5.5 pt, which is
    // no reading of one edge.
    let board = solid(at(16.0, 130.0, 58.5, 20.0));
    let shot = Ink {
        core: at(16.0, 138.0, 58.5, 20.0),
        whole: at(16.0, 124.5, 364.5, 33.5),
    };
    assert_eq!(edges(&board, &shot), (board.core, shot.core));
}

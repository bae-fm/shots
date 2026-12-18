use super::*;
use crate::compare::normalize::tests::element;

pub(crate) const GREY: [u8; 3] = [40, 40, 48];
pub(crate) const WHITE: [u8; 3] = [240, 240, 240];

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

fn side<'a>(elements: &'a [Element], picture: &'a Picture, unshot: &'a [Bounds]) -> Side<'a> {
    Side {
        elements,
        picture,
        scale: 2.0,
        unshot,
    }
}

fn ink_of(
    picture: &Picture,
    area: Bounds,
    hidden: &[Bounds],
) -> Result<Option<Bounds>, Unmeasured> {
    Inked::new(&side(&[], picture, &[]), hidden).ink(area)
}

#[test]
fn the_ink_is_the_bounds_of_what_differs_from_the_background_around_the_area() {
    let picture = painted(100.0, 60.0, 2.0, &[(at(20.5, 10.0, 12.0, 8.5), WHITE)]);
    assert_eq!(
        ink_of(&picture, at(10.0, 5.0, 60.0, 30.0), &[]),
        Ok(Some(at(20.5, 10.0, 12.0, 8.5)))
    );
}

#[test]
fn a_drawing_that_fills_most_of_its_area_is_the_ink_and_not_its_background() {
    // A track 4 pt thick in a box 6 pt high: the colour around the box is the
    // background, though the track fills most of the box.
    let picture = painted(100.0, 60.0, 2.0, &[(at(10.0, 20.0, 80.0, 4.0), WHITE)]);
    assert_eq!(
        ink_of(&picture, at(10.0, 19.0, 80.0, 6.0), &[]),
        Ok(Some(at(10.0, 20.0, 80.0, 4.0)))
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
        Ok(Some(at(30.0, 20.0, 20.0, 10.0)))
    );
}

#[test]
fn an_area_at_the_picture_s_edge_takes_its_background_from_inside_there() {
    let picture = painted(100.0, 60.0, 2.0, &[(at(4.0, 4.0, 10.0, 10.0), WHITE)]);
    assert_eq!(
        ink_of(&picture, at(0.0, 0.0, 30.0, 30.0), &[]),
        Ok(Some(at(4.0, 4.0, 10.0, 10.0)))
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
        Ok(Some(at(10.0, 10.0, 10.0, 10.0)))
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

use super::*;
use crate::compare::ink::tests::{WHITE, at, painted};
use crate::compare::normalize::tests::element;
use crate::shots::Picture;
use drawing::element_list::Element;

/// The accent pink that bae's fields draw their caret, focus outline and
/// focused label in.
pub(crate) const PINK: [u8; 3] = [238, 152, 193];
/// The grey of a field's placeholder.
pub(crate) const PLACEHOLDER: [u8; 3] = [168, 168, 179];

pub(crate) fn field(bounds: Bounds) -> Element {
    let mut field = element(Role::Field, Some("Field"), None);
    field.bounds = bounds;
    field
}

fn carets_of(elements: &[Element], picture: &Picture, scale: f64) -> Vec<Bounds> {
    carets(&Side {
        elements,
        picture,
        scale,
        unshot: &[],
        animated: &[],
        pictures: &[],
        slots: &[],
    })
}

/// Bounds within a hundredth of a point of each other: a caret's area is
/// whole pixels, which at three to the point are no whole hundredths.
fn assert_near(found: &[Bounds], expected: &[Bounds]) {
    let near = |a: &Bounds, b: &Bounds| {
        [
            (a.x, b.x),
            (a.y, b.y),
            (a.width, b.width),
            (a.height, b.height),
        ]
        .iter()
        .all(|(one, other)| (one - other).abs() < 0.01)
    };
    assert!(
        found.len() == expected.len() && found.iter().zip(expected).all(|(a, b)| near(a, b)),
        "{found:?} is not {expected:?}"
    );
}

/// The placeholder "Search albums, tracks, composers, and works" as glyphs 12
/// pt high from x 78, its l a bar as tall as the glyphs beside it.
fn placeholder() -> Vec<(Bounds, [u8; 3])> {
    vec![
        (at(78.0, 30.0, 8.0, 12.0), PLACEHOLDER),
        (at(88.0, 33.0, 40.0, 9.0), PLACEHOLDER),
        (at(130.0, 30.0, 8.0, 12.0), PLACEHOLDER),
        (at(139.5, 30.0, 1.0, 12.0), PLACEHOLDER),
        (at(142.0, 30.0, 240.0, 12.0), PLACEHOLDER),
    ]
}

#[test]
fn a_bar_before_a_placeholder_is_a_caret() {
    // android.component.library-header.searching: the shot's caret 24 pt
    // tall at x 76, before the placeholder.
    let mut shapes = placeholder();
    shapes.push((at(76.0, 24.0, 2.0, 24.0), PINK));
    let picture = painted(420.0, 80.0, 2.0, &shapes);
    assert_near(
        &carets_of(&[field(at(60.0, 8.0, 344.0, 56.0))], &picture, 2.0),
        &[at(75.5, 23.5, 3.0, 25.0)],
    );
}

#[test]
fn a_placeholder_alone_draws_no_caret() {
    let picture = painted(420.0, 80.0, 2.0, &placeholder());
    let found = carets_of(&[field(at(60.0, 8.0, 344.0, 56.0))], &picture, 2.0);
    assert!(found.is_empty(), "{found:?}");
}

/// The value "AKIA4EXAMPLENEW" in white glyphs, its cap height from y 40.3
/// to 52.3 as ios.component.s3-key-fields.id-focused draws it, its I a bar
/// as tall as the letters beside it.
fn value() -> Vec<(Bounds, [u8; 3])> {
    vec![
        (at(195.0, 40.3, 21.0, 12.0), WHITE),
        (at(217.3, 40.3, 1.3, 12.0), WHITE),
        (at(220.0, 40.3, 132.0, 12.0), WHITE),
    ]
}

#[test]
fn a_bar_after_a_value_is_a_caret_and_the_value_s_i_is_not() {
    // ios.component.s3-key-fields.id-focused: the board's caret at the end
    // of the value, its pink from y 35 to 56.3 inside its smoothed ends from
    // y 34.7 to 56.7, at three pixels to the point.
    let mut shapes = value();
    shapes.push((at(356.0, 35.0, 2.0, 21.333), PINK));
    let picture = painted(402.0, 134.0, 3.0, &shapes);
    assert_near(
        &carets_of(&[field(at(194.0, 34.5, 176.0, 23.0))], &picture, 3.0),
        &[at(355.667, 34.667, 2.667, 22.0)],
    );
}

#[test]
fn a_bar_beside_letters_of_its_colour_as_tall_is_no_caret() {
    let picture = painted(402.0, 134.0, 3.0, &value());
    let found = carets_of(&[field(at(194.0, 34.5, 176.0, 23.0))], &picture, 3.0);
    assert!(found.is_empty(), "{found:?}");
}

/// A focused outlined field (16, 88, 380 × 56) as Android draws it: a pink
/// outline 2 pt wide, and the pink label "Library name" across its top edge.
fn outlined() -> Vec<(Bounds, [u8; 3])> {
    vec![
        (at(16.0, 88.0, 380.0, 56.0), PINK),
        (at(18.0, 90.0, 376.0, 52.0), [17, 17, 27]),
        (at(32.0, 80.0, 70.0, 14.0), [17, 17, 27]),
        (at(33.0, 82.0, 1.5, 11.0), PINK),
        (at(36.0, 85.0, 60.0, 8.0), PINK),
    ]
}

#[test]
fn a_bar_in_a_field_outlined_in_its_colour_is_a_caret() {
    // android.component.screen.keyboard: the shot's caret before "Home", in
    // a field whose outline and label draw in the caret's pink.
    let mut shapes = outlined();
    shapes.push((at(32.0, 104.0, 2.0, 24.0), PINK));
    shapes.push((at(35.0, 110.0, 30.0, 12.0), [242, 242, 244]));
    let picture = painted(412.0, 160.0, 2.0, &shapes);
    assert_near(
        &carets_of(&[field(at(16.0, 88.0, 380.0, 56.0))], &picture, 2.0),
        &[at(31.5, 103.5, 3.0, 25.0)],
    );
}

#[test]
fn an_outline_s_sides_are_no_caret() {
    let picture = painted(412.0, 160.0, 2.0, &outlined());
    let found = carets_of(&[field(at(16.0, 88.0, 380.0, 56.0))], &picture, 2.0);
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn a_bar_outside_every_field_is_no_caret() {
    let picture = painted(420.0, 80.0, 2.0, &[(at(76.0, 24.0, 2.0, 24.0), PINK)]);
    let mut button = element(Role::Button, Some("Close"), None);
    button.bounds = at(60.0, 8.0, 344.0, 56.0);
    let found = carets_of(&[button], &picture, 2.0);
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn a_bar_from_a_field_s_top_edge_to_its_bottom_is_no_caret() {
    // mac.settings.save-as.format-picker: a divider 1 pt wide across the
    // whole height of the "Name" field.
    let picture = painted(
        600.0,
        260.0,
        2.0,
        &[(at(468.0, 218.0, 1.0, 32.0), [73, 73, 85])],
    );
    let found = carets_of(&[field(at(235.0, 218.0, 322.0, 32.0))], &picture, 2.0);
    assert!(found.is_empty(), "{found:?}");
}

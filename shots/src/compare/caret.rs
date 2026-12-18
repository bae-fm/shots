//! Carets: the text cursor a focused field draws. A caret blinks, so a
//! picture shows one moment of the blink, and one side may draw it where the
//! other does not: its pixels say nothing of where an element draws.

use super::Side;
use super::colour::{Rgb, background_of, is_foreground, pixel};
use super::ink::Rect;
use crate::shots::{Bounds, Role};
use std::collections::HashMap;
use std::ops::RangeInclusive;

/// The narrowest and the widest a caret draws, in points.
const WIDTH: RangeInclusive<f64> = 1.0..=3.0;
/// How many times its width a caret is tall, at least: a caret spans a line.
const ASPECT: f64 = 8.0;
/// The share of its box that a caret's one colour fills, at least: a caret is
/// a solid bar, whose rounded ends leave a few pixels of its box to the
/// smoothing.
const FILL: f64 = 0.9;

/// One shape of a field: pixels of one colour, each beside another.
struct Shape {
    colour: Rgb,
    rect: Rect,
    pixels: usize,
}

/// The carets <side> draws, each the area of its pixels and one pixel around
/// them, in points of the side's frame. A caret is a solid bar of one colour
/// inside a field's box and clear of its edges, 1 to 3 pt wide and at least
/// eight times as tall, where no other shape of that colour, clear of the
/// box's edges, is half as tall. A field's border and the dividers beside it
/// reach the box's edges, where a caret, which spans one line, does not. A
/// text's glyphs draw bars, such as an I's, beside other glyphs of their
/// colour as tall, while a caret draws in a colour of its own or beside
/// letters shorter than it.
pub(crate) fn carets(side: &Side) -> Vec<Bounds> {
    side.elements
        .iter()
        .filter(|element| element.role == Role::Field)
        .flat_map(|field| {
            let area = Rect::of(side.picture, side.scale, field.bounds);
            carets_in(side, area)
        })
        .collect()
}

/// The carets inside <area> of <side>'s picture ([`carets`]).
fn carets_in(side: &Side, area: Rect) -> Vec<Bounds> {
    if area.is_empty() {
        return Vec::new();
    }
    let shapes = shapes(side, area);
    let scale = side.scale;
    let touches_edge = |rect: &Rect| {
        rect.left == area.left
            || rect.right == area.right
            || rect.top == area.top
            || rect.bottom == area.bottom
    };
    let is_bar = |shape: &Shape| {
        let (width, height) = (shape.rect.width(), shape.rect.height());
        let points = width as f64 / scale;
        WIDTH.contains(&points)
            && height as f64 >= ASPECT * width as f64
            && shape.pixels as f64 >= FILL * (width * height) as f64
            && !touches_edge(&shape.rect)
    };
    shapes
        .iter()
        .filter(|caret| is_bar(caret))
        .filter(|caret| {
            !shapes.iter().any(|other| {
                !std::ptr::eq(other, *caret)
                    && other.colour == caret.colour
                    && !touches_edge(&other.rect)
                    && 2 * other.rect.height() >= caret.rect.height()
            })
        })
        .map(|caret| {
            Rect {
                left: caret.rect.left - 1,
                top: caret.rect.top - 1,
                right: caret.rect.right + 1,
                bottom: caret.rect.bottom + 1,
            }
            .points(scale)
        })
        .collect()
}

/// The shapes of <area> of <side>'s picture in colours far from the area's
/// background, the colour of most of its pixels ([`background_of`]), each a
/// run of pixels of one colour that meet at their sides.
fn shapes(side: &Side, area: Rect) -> Vec<Shape> {
    let picture = side.picture;
    let colour_at = |x: i64, y: i64| {
        pixel(picture, x, y).expect("the area, cut to the picture, holds the pixel")
    };
    let mut counts: HashMap<Rgb, usize> = HashMap::new();
    for y in area.top..area.bottom {
        for x in area.left..area.right {
            *counts.entry(colour_at(x, y)).or_default() += 1;
        }
    }
    let (_, centre) = background_of(&counts).expect("a non-empty area has a colour");
    let width = area.width();
    let index = |x: i64, y: i64| ((y - area.top) * width + (x - area.left)) as usize;
    let mut seen = vec![false; (width * area.height()) as usize];
    let mut shapes = Vec::new();
    for y in area.top..area.bottom {
        for x in area.left..area.right {
            if seen[index(x, y)] {
                continue;
            }
            seen[index(x, y)] = true;
            let colour = colour_at(x, y);
            if !is_foreground(centre, colour) {
                continue;
            }
            let mut shape = Shape {
                colour,
                rect: Rect::grown_to(None, x, y),
                pixels: 0,
            };
            let mut next = vec![(x, y)];
            while let Some((x, y)) = next.pop() {
                shape.pixels += 1;
                shape.rect = Rect::grown_to(Some(shape.rect), x, y);
                for (nx, ny) in [(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)] {
                    if area.holds(nx, ny) && !seen[index(nx, ny)] && colour_at(nx, ny) == colour {
                        seen[index(nx, ny)] = true;
                        next.push((nx, ny));
                    }
                }
            }
            shapes.push(shape);
        }
    }
    shapes
}

#[cfg(test)]
#[path = "caret_tests.rs"]
pub(crate) mod tests;

//! The boards and the canvas index: a board is a design file,
//! `design/mocks/<name>.dc.html`, and `design/mocks/canvas.json` places each
//! board on the canvas, gives its size, and names the design system the
//! boards load.

use serde_json::Value;

use crate::{Result, fail};

pub const MOCKS: &str = "design/mocks";
/// The file that places the boards on the canvas and gives each its size.
pub const CANVAS: &str = "design/mocks/canvas.json";
pub const BOARD_SUFFIX: &str = ".dc.html";

/// A board's name, from its name or its path `design/mocks/<name>.dc.html`.
/// A name is one file's, so nothing in it leaves the folder.
pub fn board_name(board: &str) -> Result<String> {
    let name = board.strip_prefix(&format!("{MOCKS}/")).unwrap_or(board);
    let name = name.strip_suffix(BOARD_SUFFIX).unwrap_or(name);
    let fine = !name.is_empty()
        && !name.starts_with('.')
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'));
    if !fine {
        fail!(
            "{board:?} is no board: a board is design/mocks/<name>.dc.html, its name letters, digits, `.`, `-` and `_`"
        );
    }
    Ok(name.to_string())
}

/// The path in the repo of the board named <name>.
pub fn board_path(name: &str) -> String {
    format!("{MOCKS}/{name}{BOARD_SUFFIX}")
}

/// The names of the boards that board markup <body> mounts (`dc-import`), one
/// for each tag. A tag that names none gives "", which is no board's name, so
/// whoever follows the mounts fails on it.
pub fn imports(body: &str) -> Vec<String> {
    body.split("<dc-import")
        .skip(1)
        .filter(|rest| rest.starts_with(|c: char| c.is_whitespace() || matches!(c, '>' | '/')))
        .map(|rest| attribute(rest, "name").unwrap_or_default().to_string())
        .collect()
}

/// The value of the attribute <wanted> of the tag whose text after its name
/// starts <rest>.
fn attribute<'a>(mut rest: &'a str, wanted: &str) -> Option<&'a str> {
    let ends_word = |c: char| c.is_whitespace() || c == '>';
    loop {
        rest = rest.trim_start_matches(|c: char| c.is_whitespace() || c == '/');
        if rest.is_empty() || rest.starts_with('>') {
            return None;
        }
        let end = rest
            .find(|c: char| ends_word(c) || matches!(c, '=' | '/'))
            .unwrap_or(rest.len());
        let (name, after) = rest.split_at(end);
        rest = after.trim_start();
        let Some(value) = rest.strip_prefix('=').map(str::trim_start) else {
            continue;
        };
        let (value, after) = match value.chars().next() {
            Some(quote @ ('"' | '\'')) => value[1..].split_once(quote)?,
            _ => value.split_at(value.find(ends_word).unwrap_or(value.len())),
        };
        if name == wanted {
            return Some(value);
        }
        rest = after;
    }
}

/// The x and y that <canvas>, a parsed `canvas.json`, gives board file
/// <file>.
pub fn canvas_place(canvas: &Value, file: &str) -> Result<(f64, f64)> {
    let board = &canvas["boards"][file];
    match (board["x"].as_f64(), board["y"].as_f64()) {
        (Some(x), Some(y)) => Ok((x, y)),
        _ => fail!("{CANVAS} gives no x and y for {file}"),
    }
}

/// The width and height that <canvas>, a parsed `canvas.json`, gives board
/// file <file>.
pub fn canvas_size(canvas: &Value, file: &str) -> Result<(u64, u64)> {
    let board = &canvas["boards"][file];
    match (board["w"].as_u64(), board["h"].as_u64()) {
        (Some(w), Some(h)) if w > 0 && h > 0 => Ok((w, h)),
        _ => fail!("{CANVAS} gives no width and height for {file}"),
    }
}

/// The namespace of the one design system <canvas>, a parsed `canvas.json`,
/// names: the folder the boards load it from, `ds/<namespace>/`.
pub fn design_namespace(canvas: &Value) -> Result<String> {
    let systems = canvas["designSystems"].as_array().map(Vec::as_slice);
    let [system] = systems.unwrap_or_default() else {
        fail!("{CANVAS} names no design system, or more than one; the boards load one");
    };
    let namespace = system["namespace"].as_str().unwrap_or("");
    let fine = namespace
        .bytes()
        .next()
        .is_some_and(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        && namespace.len() <= 64
        && namespace
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-'));
    if !fine {
        fail!(
            "{CANVAS}'s design system has the namespace {namespace:?}, which is no folder name on a canvas"
        );
    }
    Ok(namespace.to_string())
}

#[cfg(test)]
#[path = "board_tests.rs"]
mod tests;

//! Shots declared with no board to compare against. A screen shot's board is
//! `design/mocks/<name>.dc.html`; a component shot's board is the named row of
//! `design/system/components/<Component>/preview.html`, or the one state
//! `default` when the preview names no row. The lint reads a preview's rows
//! without a browser: the first string argument of each call of the
//! functions the app's `shots-preview-calls` line names.

use crate::declared::Declared;
use drawing::design::board_is_file;
use drawing::names::{Name, Previews, state_id};
use regex::Regex;
use std::path::Path;

/// The ids of the named rows of a preview page: the first argument of each
/// call of one of <calls>, such as `N('…', …)`.
fn states(html: &str, calls: &[String]) -> Vec<String> {
    if calls.is_empty() {
        return Vec::new();
    }
    let names: Vec<String> = calls.iter().map(|c| regex::escape(c)).collect();
    let row = Regex::new(&format!(r"\b(?:{})\('((?:[^'\\]|\\.)*)'", names.join("|"))).unwrap();
    row.captures_iter(html)
        .map(|c| state_id(&c[1].replace("\\'", "'")))
        .collect()
}

/// The state ids of a preview page's rows, each once, in the page's order;
/// `default` alone for a page with no named rows, which draws one state.
pub(crate) fn rows(html: &str, calls: &[String]) -> Vec<String> {
    let mut rows: Vec<String> = Vec::new();
    for state in states(html, calls) {
        if !rows.contains(&state) {
            rows.push(state);
        }
    }
    if rows.is_empty() {
        rows.push("default".to_string());
    }
    rows
}

/// A declared shot with no board.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Problem {
    pub(crate) name: String,
    pub(crate) sentence: String,
}

/// One problem for each declared shot that has no board. <calls> are the
/// functions whose calls name a preview's rows, and <previews> the components
/// a component shot can draw.
pub(crate) fn problems(
    root: &Path,
    calls: &[String],
    previews: &Previews,
    declared: &[Declared],
) -> Vec<Problem> {
    declared
        .iter()
        .filter_map(|d| {
            // A board file that cannot be read is a problem too.
            let why = no_board(root, calls, previews, &d.name).unwrap_or_else(Some)?;
            Some(Problem {
                name: d.name.to_string(),
                sentence: format!("shot '{}' has no board: {why}", d.name),
            })
        })
        .collect()
}

/// Whether <name> has a board to draw, as `problems` judges it with <calls>
/// and <previews>. An error says why a file that would tell cannot be read.
pub(crate) fn has_board(
    root: &Path,
    calls: &[String],
    previews: &Previews,
    name: &Name,
) -> Result<bool, String> {
    no_board(root, calls, previews, name).map(|why| why.is_none())
}

/// Why `name` has no board, when it has none. An error says why a file that
/// would tell cannot be read.
pub(crate) fn no_board(
    root: &Path,
    calls: &[String],
    previews: &Previews,
    name: &Name,
) -> Result<Option<String>, String> {
    match name {
        Name::Screen(_) => {
            let name = name.to_string();
            let path = boards::board_path(&name);
            match board_is_file(root, &name) {
                Ok(true) => Ok(None),
                Ok(false) => Ok(Some(format!("{path} is not a file"))),
                Err(error) => missing(Path::new(&path), &error),
            }
        }
        Name::Component(c) => {
            let component = c.component(previews);
            let preview = std::path::PathBuf::from(boards::preview::preview_path(&component));
            let html = match std::fs::read_to_string(root.join(&preview)) {
                Ok(html) => html,
                Err(error) => return missing(&preview, &error),
            };
            let states = rows(&html, calls);
            Ok((!states.iter().any(|s| s == c.state()))
                .then(|| format!("{component} has the states {}", states.join(", "))))
        }
    }
}

/// A missing file <path> leaves its shot with no board. Another error leaves
/// that unknown.
fn missing(path: &Path, error: &std::io::Error) -> Result<Option<String>, String> {
    if error.kind() == std::io::ErrorKind::NotFound {
        Ok(Some(format!("{} is missing", path.display())))
    } else {
        Err(format!("cannot read {}: {error}", path.display()))
    }
}

#[cfg(test)]
#[path = "lint_tests.rs"]
mod tests;

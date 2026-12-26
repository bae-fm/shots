//! What the pages read of the canvas index (`boards::CANVAS`): its pages, the
//! boards it places and its notes.

use boards::CANVAS;
use serde_json::{Map, Value};

use super::Result;

/// The canvas index in <file>, the text of the file.
pub(super) fn parse(file: &str, label: &str) -> Result<Value> {
    serde_json::from_str(file).map_err(|e| format!("{label}: {e}"))
}

/// The id and name of each page of <index>, in its order; the first is the
/// page of every board and note that names none.
pub(super) fn pages(index: &Value) -> Result<Vec<(&str, &str)>> {
    let list = index["pages"].as_array().map_or(&[][..], Vec::as_slice);
    if list.is_empty() {
        return Err(format!("{CANVAS} lists no pages"));
    }
    list.iter()
        .map(|page| match (page["id"].as_str(), page["name"].as_str()) {
            (Some(id), Some(name)) => Ok((id, name)),
            _ => Err(format!("{CANVAS}: a page has no id or no name: {page}")),
        })
        .collect()
}

/// The boards <index> places, by file name.
pub(super) fn boards(index: &Value) -> Result<&Map<String, Value>> {
    index["boards"]
        .as_object()
        .ok_or_else(|| format!("{CANVAS}: `boards` is not an object of board files"))
}

/// The page that <entry>, a board or a note named <name>, is on: the one it
/// names, or <first>.
pub(super) fn page_of<'a>(name: &str, entry: &'a Value, first: &'a str) -> Result<&'a str> {
    match entry.get("page") {
        None => Ok(first),
        Some(Value::String(page)) => Ok(page),
        Some(other) => Err(format!(
            "{CANVAS}: {name} gives the page {other}, which is no page id"
        )),
    }
}

//! A board as a page of HTML (`board.html`), drawn the way the design canvas
//! draws it: the page follows the boards the board mounts (`dc-import`),
//! applies each board's own values (`renderVals`), `sc-if` and `sc-for`, and
//! loads the design system's files beside it (system.rs). A page read from a
//! file cannot fetch, so it has the boards that the board mounts in itself.

use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

use boards::{MOCKS, Source, board_name, board_path, imports};

use super::{Result, fill, text};

const TEMPLATE: &str = include_str!("board.html");

/// What a board with no script of its own runs.
const NO_SCRIPT: &str =
    "class Component extends DCLogic { renderVals() { return { yes: true }; } }";

/// A board file and what its page takes of it.
pub(super) struct Part {
    /// The file's text.
    file: String,
    /// The markup between `<x-dc>` and `</x-dc>`, less its `<helmet>`.
    body: String,
    /// The first `<style>` of the markup (the helmet's usually).
    style: String,
    script: String,
}

/// Parts of the same file text draw the same.
impl PartialEq for Part {
    fn eq(&self, other: &Part) -> bool {
        self.file == other.file
    }
}

/// A board and each board it mounts, each under the name its page gives it,
/// which for the board itself is `__main__`.
pub(super) type Parts = BTreeMap<String, Rc<Part>>;

/// The boards of one source, each read once.
pub(super) struct Boards<'a> {
    from: Source<'a>,
    /// What an error names the files by.
    named: Source<'a>,
    read: HashMap<String, Option<Rc<Part>>>,
}

impl<'a> Boards<'a> {
    pub(super) fn new(from: Source<'a>) -> Boards<'a> {
        Boards::exported(from, from)
    }

    /// The boards of <of>, read from its export <from>.
    pub(super) fn exported(from: Source<'a>, of: Source<'a>) -> Boards<'a> {
        Boards {
            from,
            named: of,
            read: HashMap::new(),
        }
    }

    /// The board file of the name <name>, or None when the source has none.
    fn part(&mut self, name: &str) -> Result<Option<Rc<Part>>> {
        if let Some(part) = self.read.get(name) {
            return Ok(part.clone());
        }
        let rel = board_path(name);
        let part = match self.from.text(&rel).map_err(text)? {
            Some(file) => Some(Rc::new(parse(&self.named.label(&rel), file)?)),
            None => None,
        };
        self.read.insert(name.to_string(), part.clone());
        Ok(part)
    }

    /// The parts of the board <board>, or None when the source has no file of
    /// it. Fails for a board that mounts one the source lacks.
    pub(super) fn parts(&mut self, board: &str) -> Result<Option<Parts>> {
        let name = board_name(board).map_err(text)?;
        let Some(main) = self.part(&name)? else {
            return Ok(None);
        };
        let mut parts = Parts::new();
        let mut todo = vec![("__main__".to_string(), name, main)];
        while let Some((key, name, read)) = todo.pop() {
            for mounted in imports(&read.body) {
                let mounts = || self.named.label(&board_path(&name));
                let Ok(mounted) = board_name(&mounted) else {
                    return Err(format!(
                        "{} mounts {mounted:?}, which is no board name",
                        mounts()
                    ));
                };
                if parts.contains_key(&mounted) || todo.iter().any(|(k, ..)| *k == mounted) {
                    continue;
                }
                let Some(part) = self.part(&mounted)? else {
                    return Err(format!(
                        "{} mounts the board {mounted}, which is no file in {}",
                        self.named.label(&board_path(&name)),
                        self.named.label(MOCKS)
                    ));
                };
                todo.push((mounted.clone(), mounted, part));
            }
            parts.insert(key, read);
        }
        Ok(Some(parts))
    }
}

/// The text between the first <open> of <text> and the <close> after it.
fn between<'t>(text: &'t str, open: &str, close: &str) -> Option<&'t str> {
    let start = text.find(open)? + open.len();
    let end = text[start..].find(close)? + start;
    Some(&text[start..end])
}

/// The parts of the board file whose text is <file>, which errors name
/// <path>.
fn parse(path: &str, file: String) -> Result<Part> {
    let (Some(open), Some(close)) = (file.find("<x-dc>"), file.rfind("</x-dc>")) else {
        return Err(format!("{path} has no <x-dc>...</x-dc>"));
    };
    if close < open {
        return Err(format!("{path} closes its <x-dc> before it opens"));
    }
    let mut body = file[open + "<x-dc>".len()..close].to_string();
    let style = between(&body, "<style>", "</style>")
        .unwrap_or("")
        .to_string();
    while let Some(start) = body.find("<helmet>") {
        let Some(end) = body[start..].find("</helmet>") else {
            return Err(format!("{path} has a <helmet> that never closes"));
        };
        body.replace_range(start..start + end + "</helmet>".len(), "");
    }
    let script = match file.find("<script type=\"text/x-dc\"") {
        None => NO_SCRIPT.to_string(),
        Some(start) => {
            let script = file[start..]
                .find('>')
                .map(|tag_end| &file[start + tag_end + 1..]);
            let Some((script, _)) = script.and_then(|rest| rest.split_once("</script>")) else {
                return Err(format!("{path} has a <script> that never closes"));
            };
            script.to_string()
        }
    };
    Ok(Part {
        body,
        style,
        script,
        file,
    })
}

/// Inline in a `<script>`: the one string that would end it early is written
/// so that it doesn't, which a script's strings read as the same text.
fn script_safe(js: &str) -> String {
    js.replace("</script", "<\\/script")
}

/// The page that draws the board whose parts are <parts>.
pub(super) fn page(parts: &Parts) -> String {
    let styles: String = parts.values().map(|p| p.style.as_str()).collect();
    let templates: String = parts
        .iter()
        .map(|(k, p)| format!("<template id=\"t-{k}\">{}</template>\n", p.body))
        .collect();
    let classes: String = parts
        .iter()
        .map(|(k, p)| {
            format!(
                "C[\"{k}\"] = (function () {{ {} ; return Component; }})();\n",
                script_safe(&p.script)
            )
        })
        .collect();
    fill(
        TEMPLATE,
        &[
            ("STYLES", &styles),
            ("TEMPLATES", &templates),
            ("CLASSES", &classes),
        ],
    )
}

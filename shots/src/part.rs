//! The part of the design system that some pages draw with, so that a drawing
//! is known by what it is drawn from: an edit to a component, a table entry or
//! a style that no page of a drawing reaches leaves the drawing's part as it
//! was.
//!
//! A page is a board, with the parts it mounts, or a component's preview. Its
//! part is computed from its text and the design system's code (script.rs,
//! style.rs). Some names exist only once a page runs, when code computes them,
//! and the part may lack what such a name finds. So a page draws with a script
//! that records the names it computes (`Reached::watched`), and `Reached::check`
//! fails the draw for a name that neither the page nor its part writes down.
//!
//! The part of a design system that this program cannot take apart is all of
//! it, and so is the part of a page that reaches code that lists the names an
//! object has.
//!
//! The tokens are in each part whole.

mod script;
mod style;
mod words;

use crate::design::DesignSystem;
pub(crate) use script::RECORDER;
use script::{Kept, Script};
use std::collections::BTreeSet;
use style::Style;

/// The syntax tree of <text>; an error says where it is no <language>.
fn parse(language: &tree_sitter::Language, text: &str) -> Result<tree_sitter::Tree, String> {
    let mut parser = tree_sitter::Parser::new();
    parser
        .set_language(language)
        .map_err(|e| format!("the parser: {e}"))?;
    let tree = parser
        .parse(text, None)
        .expect("a parser with a language and no time limit gives a tree");
    match broken(tree.root_node()) {
        None => Ok(tree),
        Some(at) => Err(format!(
            "line {} does not parse",
            at.start_position().row + 1
        )),
    }
}

/// The first place where <node> has a syntax error.
fn broken(node: tree_sitter::Node) -> Option<tree_sitter::Node> {
    if node.is_error() || node.is_missing() {
        return Some(node);
    }
    if !node.has_error() {
        return None;
    }
    node.children(&mut node.walk()).find_map(broken)
}

/// A design system taken apart.
pub(crate) struct Sources<'a> {
    design: &'a DesignSystem,
    /// None for a design system that this program cannot take apart.
    code: Option<(Script, Style)>,
}

impl<'a> Sources<'a> {
    pub(crate) fn of(design: &'a DesignSystem) -> Self {
        let script = Script::read(&design.bundle_js).map_err(|why| ("script", why));
        let style = Style::read(&design.bundle_css).map_err(|why| ("style sheet", why));
        let code = script.and_then(|script| Ok((script, style?)));
        Self {
            design,
            code: code
                .map_err(|(file, why)| {
                    crate::log::note(format_args!(
                        "each page draws with the whole design system, whose {file} shots cannot take apart: {why}"
                    ));
                })
                .ok(),
        }
    }

    /// The part that the pages with these <texts> draw with. A page's texts are
    /// its files and the class its body gets.
    pub(crate) fn reached<'s>(&'s self, texts: &'s [String]) -> Reached<'s> {
        let part = self.code.as_ref().and_then(|(script, style)| {
            let words = texts.iter().flat_map(|text| words::of(text));
            script.reach(words).map(|kept| (kept, style))
        });
        Reached {
            design: self.design,
            part,
        }
    }
}

/// The part of a design system that some pages draw with.
pub(crate) struct Reached<'a> {
    design: &'a DesignSystem,
    /// None when the part is the whole design system.
    part: Option<(Kept<'a>, &'a Style)>,
}

/// The start of each class that the canvas's runtime gives an element.
const RUNTIME_CLASS: &str = "sc-";

/// The names that a page's `RECORDER` recorded, and the classes of the page's
/// elements.
#[derive(Debug, serde::Deserialize)]
struct Recorded {
    /// Those that the page computed and found an entry by.
    found: Vec<String>,
    /// Those that it computed and found no entry by.
    absent: Vec<String>,
    /// The components' names by which it found none among the components.
    missing: Vec<String>,
    /// Whether the page listed the components.
    listed: bool,
    classes: Vec<String>,
}

impl<'a> Reached<'a> {
    /// The part, as the files of a design system.
    pub(crate) fn design(&self) -> DesignSystem {
        self.with_script(Kept::text)
    }

    /// The part with the script that records the names a page computes, which
    /// `check` reads.
    pub(crate) fn watched(&self) -> DesignSystem {
        self.with_script(|kept| {
            let namespace = serde_json::to_string(kept.namespace()).expect("a string serializes");
            format!(
                r#"window.{RECORDER} = {{
  found: new Set(),
  absent: new Set(),
  missing: new Set(),
  listed: false,
  paused: false,
  objects: [],
  isComponent(name) {{
    return typeof name === 'string' && /^[A-Z][A-Za-z0-9]*$/.test(name);
  }},
  // Whether <object> has <name>, with what it inherits. The recorder of the
  // components skips this question.
  has(object, name) {{
    const before = this.paused;
    this.paused = true;
    try {{
      return name in Object(object);
    }} finally {{
      this.paused = before;
    }}
  }},
  record(table, name, found) {{
    if (this.paused || typeof name !== 'string' || !(table || this.isComponent(name))) return;
    (found ? this.found : this.absent).add(name);
  }},
  asks(table, name) {{
    this.record(table, name, false);
    return name;
  }},
  // `from(object)[reads(table, name)]`: JavaScript works out the object, then
  // the name, whose own look-ups are over before `reads` takes the object.
  from(object) {{
    if (object != null) this.objects.push(object);
    return object;
  }},
  reads(table, name) {{
    const object = this.objects.pop();
    if (typeof name === 'string') this.record(table, name, this.has(object, name));
    return name;
  }},
}};
{code}window[{namespace}] = new Proxy(window[{namespace}], {{
  get(components, name) {{
    if (!{RECORDER}.paused && {RECORDER}.isComponent(name)) {{
      (name in components ? {RECORDER}.found : {RECORDER}.missing).add(name);
    }}
    return components[name];
  }},
  has(components, name) {{
    {RECORDER}.asks(false, name);
    return name in components;
  }},
  ownKeys(components) {{
    if (!{RECORDER}.paused) {RECORDER}.listed = true;
    return Reflect.ownKeys(components);
  }},
}});
"#,
                code = kept.watched()
            )
        })
    }

    fn with_script(&self, script: impl FnOnce(&Kept<'a>) -> String) -> DesignSystem {
        let Some((kept, style)) = &self.part else {
            return self.design.clone();
        };
        DesignSystem {
            bundle_js: script(kept),
            bundle_css: style.reached(&kept.words),
            ..self.design.clone()
        }
    }

    /// The JavaScript that gives what `check` reads of a drawn page.
    pub(crate) fn recorded() -> String {
        format!(
            r#"(() => {{
  const {{ found, absent, missing, listed }} = window.{RECORDER}
    ?? {{ found: [], absent: [], missing: [], listed: false }};
  const classes = new Set();
  for (const element of document.querySelectorAll('[class]')) {{
    for (const name of element.classList) classes.add(name);
  }}
  return {{
    found: [...found], absent: [...absent], missing: [...missing], listed, classes: [...classes],
  }};
}})()"#
        )
    }

    /// Fails when a page drawn with `watched` found something by a name that
    /// the part may lack, or uses a component that the design system lacks,
    /// given what `recorded` gives on the page. <runtime> is the script of the
    /// canvas, which gives elements classes of its own.
    pub(crate) fn check(&self, recorded: serde_json::Value, runtime: &str) -> Result<(), String> {
        let Some((kept, _)) = &self.part else {
            return Ok(());
        };
        let recorded: Recorded = serde_json::from_value(recorded)
            .map_err(|e| format!("cannot read the names the page computed: {e}"))?;
        if recorded.listed {
            return Err(
                "the page lists the design system's components, and shots loaded only those that the page's files name: name each component the page draws"
                    .to_string(),
            );
        }
        let of_runtime = |class: &str| class.starts_with(RUNTIME_CLASS) && runtime.contains(class);
        // The whole design system may have an entry where the page found none,
        // and a page finds an entry that its own part lacks when another page
        // of its group reaches it.
        let looked_up = recorded.absent.iter().chain(&recorded.missing);
        let unknown: BTreeSet<&str> = looked_up
            .filter(|key| !kept.words.names(key))
            .chain(recorded.found.iter().filter(|key| kept.lacks(key)))
            .chain(
                recorded
                    .classes
                    .iter()
                    .filter(|class| !kept.words.styles(class) && !of_runtime(class)),
            )
            .map(String::as_str)
            .collect();
        if unknown.is_empty() {
            return match recorded.missing.as_slice() {
                [] => Ok(()),
                missing => Err(format!(
                    "the page uses components that the design system lacks: {}",
                    missing.join(", ")
                )),
            };
        }
        Err(format!(
            "the page computes the names {}, which no file it draws with contains, so shots may have left what they name out of the design system: write each name whole in the page or in the component that computes it",
            unknown.into_iter().collect::<Vec<_>>().join(", ")
        ))
    }
}

#[cfg(test)]
#[path = "part_tests.rs"]
mod tests;

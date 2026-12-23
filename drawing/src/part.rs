//! The part of the design system that some pages draw with, so that a drawing
//! is known by what it is drawn from: an edit to a component, a table entry or
//! a style that no page of a drawing reaches leaves the drawing's part as it
//! was.
//!
//! A page is a board, with the parts it mounts, or a component's preview. Its
//! part is computed from its text and the design system's code (script.rs,
//! style.rs): the script's units that the page can find, and of the sheets the
//! rules, custom properties and font faces that the page and those units can
//! use. Some names exist only once a page runs, when code computes them, and
//! the part may lack what such a name finds. So a page draws with a script
//! that records the names it computes (`Reached::watched`), and `Reached::check`
//! fails the draw for a name that neither the page nor its part writes down,
//! and for a custom property that the page uses and its part lacks.
//!
//! The part of a design system that this program cannot take apart is all of
//! it, and so is the part of a page that reaches code that lists the names an
//! object has.

mod script;
mod style;
mod words;

use crate::design::DesignSystem;
pub(crate) use script::RECORDER;
use script::{Kept, Script, is_component};
use std::collections::BTreeSet;
use style::{Style, Styles};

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
    code: Option<(Script, Styles)>,
}

impl<'a> Sources<'a> {
    pub(crate) fn of(design: &'a DesignSystem) -> Self {
        let script = Script::read(&design.bundle_js).map_err(|why| ("script", why));
        let tokens = Style::read(&design.tokens_css).map_err(|why| ("token sheet", why));
        let bundle = Style::read(&design.bundle_css).map_err(|why| ("style sheet", why));
        let code = script.and_then(|script| {
            let styles = Styles {
                tokens: tokens?,
                bundle: bundle?,
            };
            Ok((script, styles))
        });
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
        let part = self.code.as_ref().map(|(script, styles)| {
            let words = texts.iter().flat_map(|text| words::of(text));
            (script.reach(words), styles)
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
    /// None for a design system that this program cannot take apart.
    part: Option<(Kept<'a>, &'a Styles)>,
}

/// The start of each class that the canvas's runtime gives an element.
const RUNTIME_CLASS: &str = "sc-";

/// What a drawn page gives `check`.
#[derive(Debug, serde::Deserialize)]
struct Recorded {
    /// What the page's `RECORDER` recorded; none for a page without one.
    names: Option<Names>,
    /// The classes of the page's elements.
    classes: Vec<String>,
    /// The custom properties that the page's styles use or its code reads.
    properties: Vec<String>,
}

/// The names that a page's `RECORDER` recorded.
#[derive(Debug, serde::Deserialize)]
struct Names {
    /// Those that the page computed and found an entry by.
    found: Vec<Lookup>,
    /// Those that it computed and found no entry by.
    absent: Vec<Lookup>,
    /// The components' names by which it found none among the components.
    missing: Vec<String>,
    /// Whether the page listed the components.
    listed: bool,
}

/// A name that a page computed to look up in an object.
#[derive(Debug, serde::Deserialize)]
struct Lookup {
    /// The variable of the design system's script that names the object, when
    /// it is a table (script.rs).
    table: Option<String>,
    name: String,
}

impl<'a> Reached<'a> {
    /// The part, as the files of a design system.
    pub(crate) fn design(&self) -> DesignSystem {
        match &self.part {
            Some((kept, styles)) if !kept.whole => {
                let sheets = styles.reached(&kept.words);
                DesignSystem {
                    bundle_js: kept.text(),
                    tokens_css: sheets.tokens_css,
                    bundle_css: sheets.bundle_css,
                    ..self.design.clone()
                }
            }
            _ => self.design.clone(),
        }
    }

    /// The selectors of the list <list> that an element of the part's pages
    /// can match; none when no element can match one.
    pub(crate) fn selector(&self, list: &str) -> Option<String> {
        match &self.part {
            Some((kept, _)) if !kept.whole => style::matching(list, &kept.words),
            _ => Some(list.to_string()),
        }
    }

    /// The part with the script that records the names a page computes, which
    /// `check` reads. The whole of a design system that shots can take apart
    /// has the recorder too, since a browser that loads it for one page also
    /// draws pages whose own part is less.
    pub(crate) fn watched(&self) -> DesignSystem {
        let part = self.design();
        let Some((kept, _)) = &self.part else {
            return part;
        };
        let namespace = serde_json::to_string(kept.namespace()).expect("a string serializes");
        let bundle_js = format!(
            r#"window.{RECORDER} = {{
  found: new Map(),
  absent: new Map(),
  missing: new Set(),
  listed: false,
  paused: false,
  objects: [],
  isComponent(name) {{
    return typeof name === 'string' && /^[A-Z][A-Za-z0-9]*$/.test(name);
  }},
  // The keys that statements of the script set as properties.
  properties: new Set({properties}),
  // The custom properties whose values code read.
  readProperties: new Set(),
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
  // <table> is the name of the table that the page looks <name> up in, or
  // null for another object.
  record(table, name, found) {{
    if (this.paused || typeof name !== 'string') return;
    if (table === null && !this.isComponent(name) && !this.properties.has(name)) return;
    (found ? this.found : this.absent).set(`${{table}} ${{name}}`, {{ table, name }});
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
const readsProperty = CSSStyleDeclaration.prototype.getPropertyValue;
CSSStyleDeclaration.prototype.getPropertyValue = function (name) {{
  if (String(name).startsWith('--')) window.{RECORDER}.readProperties.add(String(name));
  return readsProperty.call(this, name);
}};
{code}window[{namespace}] = new Proxy(window[{namespace}], {{
  get(components, name) {{
    if (!{RECORDER}.paused) {{
      if (name in components) {RECORDER}.record(null, name, true);
      else if ({RECORDER}.isComponent(name)) {RECORDER}.missing.add(name);
      else {RECORDER}.record(null, name, false);
    }}
    return components[name];
  }},
  has(components, name) {{
    {RECORDER}.asks(null, name);
    return name in components;
  }},
  ownKeys(components) {{
    if (!{RECORDER}.paused) {RECORDER}.listed = true;
    return Reflect.ownKeys(components);
  }},
}});
"#,
            code = kept.watched(),
            properties =
                serde_json::to_string(kept.properties()).expect("a set of strings serializes"),
        );
        DesignSystem { bundle_js, ..part }
    }

    /// The JavaScript that gives what `check` reads of a drawn page.
    pub(crate) fn recorded() -> String {
        format!(
            r#"(() => {{
  const recorder = window.{RECORDER};
  const classes = new Set();
  for (const element of document.querySelectorAll('[class]')) {{
    for (const name of element.classList) classes.add(name);
  }}
  // The custom properties that the page's inline styles and attributes use,
  // and its own style sheets. The design system's sheets are its part's, which
  // has what they name.
  const properties = new Set(recorder ? recorder.readProperties : []);
  const use = (text) => {{
    for (const [, name] of text.matchAll(/var\(\s*(--[^\s,()]+)/g)) properties.add(name);
  }};
  for (const element of document.querySelectorAll('*')) {{
    for (const attribute of element.attributes) use(attribute.value);
  }}
  for (const sheet of document.querySelectorAll('style')) use(sheet.textContent);
  return {{
    names: recorder ? {{
      found: [...recorder.found.values()],
      absent: [...recorder.absent.values()],
      missing: [...recorder.missing],
      listed: recorder.listed,
    }} : null,
    classes: [...classes],
    properties: [...properties],
  }};
}})()"#
        )
    }

    /// Fails when a page drawn with `watched` found something by a name that
    /// the part may lack, uses a custom property that the part lacks or uses a
    /// component that the design system lacks,
    /// given what `recorded` gives on the page. <runtime> is the script of the
    /// canvas, which gives elements classes of its own.
    pub(crate) fn check(&self, recorded: serde_json::Value, runtime: &str) -> Result<(), String> {
        let Some((kept, styles)) = &self.part else {
            return Ok(());
        };
        let Recorded {
            names,
            classes,
            properties,
        } = serde_json::from_value(recorded)
            .map_err(|e| format!("cannot read the names the page computed: {e}"))?;
        let names = names.ok_or("the page has no record of the names it computed")?;
        if !kept.whole {
            check_part(kept, &names, &classes, runtime)?;
            check_properties(styles, kept, &properties)?;
        }
        match names.missing.as_slice() {
            [] => Ok(()),
            missing => Err(format!(
                "the page uses components that the design system lacks: {}",
                missing.join(", ")
            )),
        }
    }
}

/// Fails when a page that computed <names> and whose elements have <classes>
/// may miss what <kept> leaves out.
fn check_part(kept: &Kept, names: &Names, classes: &[String], runtime: &str) -> Result<(), String> {
    if names.listed {
        return Err(
            "the page lists the design system's components, and shots loaded only those that the page's files name: name each component the page draws"
                .to_string(),
        );
    }
    let of_runtime = |class: &str| class.starts_with(RUNTIME_CLASS) && runtime.contains(class);
    // A part leaves out the entries of a table that its code does no more with
    // than look keys up in, the entries that name a component and the
    // properties that statements set.
    let may_be_left_out = |lookup: &&Lookup| {
        let table = lookup.table.as_ref();
        is_component(&lookup.name)
            || kept.sets_property(&lookup.name)
            || table.is_some_and(|table| !kept.holds(table))
    };
    // The whole design system may have an entry where the page found none, and
    // a page finds an entry that its own part lacks when another page of its
    // browser reaches it.
    let absent = names.absent.iter().filter(&may_be_left_out);
    let found = names.found.iter().filter(&may_be_left_out);
    let unknown: BTreeSet<&str> = absent
        .map(|lookup| &lookup.name)
        .chain(&names.missing)
        .filter(|name| !kept.words.names(name))
        .chain(
            found
                .map(|lookup| &lookup.name)
                .filter(|name| kept.lacks(name)),
        )
        .chain(
            classes
                .iter()
                .filter(|class| !kept.words.styles(class) && !of_runtime(class)),
        )
        .map(String::as_str)
        .collect();
    if unknown.is_empty() {
        return Ok(());
    }
    Err(format!(
        "the page computes the names {}, which no file it draws with contains, so shots may have left what they name out of the design system: write each name whole in the page or in the component that computes it",
        unknown.into_iter().collect::<Vec<_>>().join(", ")
    ))
}

/// Fails when a page that uses the custom <properties> may miss one that the
/// sheets of <kept> leave out of <styles>.
fn check_properties(styles: &Styles, kept: &Kept, properties: &[String]) -> Result<(), String> {
    let sheets = styles.reached(&kept.words);
    let lacked: BTreeSet<&str> = properties
        .iter()
        .map(String::as_str)
        .filter(|name| sheets.lacked.contains(name))
        .collect();
    if lacked.is_empty() {
        return Ok(());
    }
    Err(format!(
        "the page uses the custom properties {}, which no file it draws with names, so shots left them out of the design system: write each name whole in the page or in the component that computes it",
        lacked.into_iter().collect::<Vec<_>>().join(", ")
    ))
}

#[cfg(test)]
#[path = "part_tests.rs"]
mod tests;

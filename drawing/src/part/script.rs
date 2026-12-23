//! The design system's script, read by a JavaScript parser into units that a
//! page can do without: each function; each variable set to a function, to
//! data, to another name or to a call that only makes a value (shown.rs);
//! each entry of a table; each entry of an object that names a component and
//! is one of those; and each statement of the script's own code that sets one
//! property of the namespace, or of a function or a literal of the script. A
//! page that never finds a unit draws alike without it.
//!
//! `Script::reach` keeps the units a page can find, from the words the page
//! writes down (words.rs):
//!
//! - the script's other code runs as the script loads, so it stays;
//! - a function or a variable stays when code that stays uses its name, and a
//!   call that sets a variable or an entry that is left out does not run;
//! - an entry or a property of the namespace stays when the page or code that
//!   stays writes down its key;
//! - a property of a function or a literal stays when its object does and the
//!   page or code that stays writes down its key, and each property of a
//!   literal stays when code that stays passes the literal on, since what
//!   takes it can list its keys. A property that React or JavaScript reads by
//!   itself is no unit;
//! - an entry that only gives a component another name stays when the component
//!   does, since the element list of a picture names the component that drew
//!   each element (read.rs). Such an entry keeps no other unit.
//!
//! A table is a variable set to an object of data that the code only looks
//! keys up in. Code that does anything else with the variable, such as pass it
//! on or set a key, keeps each of its entries.
//!
//! Two things that code can do with an object would miss an entry or a
//! property that is left out:
//!
//! - Look up a key that it computes. `Kept::watched` prints the script so that
//!   it records each such key and whether the object has it (part.rs), and a
//!   draw fails for a key that finds nothing and that nothing writes down.
//! - List an object's keys. A page that reaches code that does gets the whole
//!   script (`Kept::whole`), unless the code is a loop that copies the entries
//!   to another object, which misses nothing that a lookup in the copy does
//!   not miss.
//!
//! The printed script has no trace of the units it leaves out, not a name or a
//! blank line, and no comments. Reading a printed script again and reaching
//! from fewer words gives what reaching from them in the full script gives.

mod shown;

use super::words::{self, Words};
use std::collections::{BTreeSet, HashMap, HashSet};
use tree_sitter::Node;

type UnitId = usize;

/// The unit of the code that runs as the script loads.
const PROGRAM: UnitId = 0;

/// The object of the page that records the keys a watched script computes.
pub(crate) const RECORDER: &str = "__shotsPart";

/// The properties that React or JavaScript reads of a function or an object
/// with no code of the script that writes their names down.
const READ_BY_ITSELF: [&str; 16] = [
    "$$typeof",
    "__proto__",
    "childContextTypes",
    "constructor",
    "contextType",
    "contextTypes",
    "defaultProps",
    "displayName",
    "getDerivedStateFromError",
    "getDerivedStateFromProps",
    "propTypes",
    "prototype",
    "then",
    "toJSON",
    "toString",
    "valueOf",
];

/// How code finds a unit.
#[derive(Debug)]
enum Found {
    /// The script's own code, which runs as it loads.
    Loading,
    /// By the name a function or a variable declares.
    Name(String),
    /// By the key of an object's entry, or of a property of the namespace.
    Key(String),
    /// By the key of a property that a statement sets on what the variable
    /// <object> names, which is an <own>.
    Property {
        object: String,
        own: shown::Own,
        key: String,
    },
}

/// What a unit only gives another name: `MacRow` in `{ MacRow: MacRow }`, or
/// `MAC.Row` in `var MacRow = MAC.Row`.
#[derive(Debug)]
struct Alias {
    variable: String,
    /// The keys looked up in turn from the variable.
    keys: Vec<String>,
}

#[derive(Debug)]
struct Unit {
    found: Found,
    alias: Option<Alias>,
    /// The unit whose code has this one.
    parent: UnitId,
    children: Vec<UnitId>,
    /// Whether the unit is a variable set to an object of data, whose entries
    /// are its children.
    table: bool,
    /// The names its code uses.
    uses: BTreeSet<String>,
    /// Those of the names that it does more with than look up a key.
    holds: BTreeSet<String>,
    /// The words of its strings and the property names it reads.
    words: BTreeSet<String>,
    /// Whether its code can list an object's keys.
    lists: bool,
}

/// A piece of printed code.
#[derive(Debug)]
enum Piece {
    Text(String),
    /// A key that code computes to look up in an object, which <variable>
    /// names when it is one. <asked> when the code asks whether the object
    /// has the key, and otherwise it reads what the object has there, and an
    /// `Object` piece comes ahead of the key.
    Key {
        key: Vec<Piece>,
        variable: Option<String>,
        asked: bool,
    },
    /// An object that code reads a computed key of.
    Object(Vec<Piece>),
    Run(Run),
}

/// Statements, declarations or entries, of which some may be left out.
#[derive(Debug)]
struct Run {
    before: String,
    separator: &'static str,
    after: &'static str,
    /// Whether <before> and <after> print with nothing between them.
    empty: bool,
    items: Vec<Item>,
}

#[derive(Debug)]
struct Item {
    /// The unit the item is, or none for one that stays with the code around it.
    unit: Option<UnitId>,
    pieces: Vec<Piece>,
}

#[derive(Debug)]
pub(crate) struct Script {
    /// The global that has the components, as the script's header names it.
    namespace: String,
    units: Vec<Unit>,
    program: Vec<Piece>,
    /// The units each name declares.
    declared: HashMap<String, Vec<UnitId>>,
    /// The entries and properties whose key has each word.
    keyed: HashMap<String, Vec<UnitId>>,
    /// The properties that statements set on what each name is bound to.
    set_on: HashMap<String, Vec<UnitId>>,
    /// The keys that statements set as properties.
    properties: BTreeSet<String>,
}

/// The header that the design system's format has on the script's first line.
#[derive(serde::Deserialize, serde::Serialize)]
struct Header {
    namespace: String,
}

const HEADER_START: &str = "/* @ds-bundle: ";
const HEADER_END: &str = " */";

impl Script {
    /// The script <text>; an error says why it cannot be taken apart.
    pub(crate) fn read(text: &str) -> Result<Self, String> {
        let header = text
            .lines()
            .next()
            .and_then(|line| line.strip_prefix(HEADER_START)?.strip_suffix(HEADER_END))
            .ok_or("its first line is no @ds-bundle header")?;
        let Header { namespace } =
            serde_json::from_str(header).map_err(|e| format!("its @ds-bundle header: {e}"))?;
        let tree = super::parse(&tree_sitter_javascript::LANGUAGE.into(), text)?;
        let mut reader = Reader {
            text,
            namespace: &namespace,
            shown: shown::of(tree.root_node(), text),
            units: Vec::new(),
            known: HashSet::new(),
            loading: HashSet::new(),
            properties: BTreeSet::new(),
        };
        reader.unit(Found::Loading, PROGRAM);
        let program = reader.pieces(tree.root_node(), PROGRAM);
        let mut declared: HashMap<String, Vec<UnitId>> = HashMap::new();
        let mut keyed: HashMap<String, Vec<UnitId>> = HashMap::new();
        let mut set_on: HashMap<String, Vec<UnitId>> = HashMap::new();
        for (id, unit) in reader.units.iter().enumerate() {
            match &unit.found {
                Found::Loading => {}
                Found::Name(name) => declared.entry(name.clone()).or_default().push(id),
                Found::Key(key) => {
                    for word in words::of(key) {
                        keyed.entry(word.to_string()).or_default().push(id);
                    }
                }
                Found::Property { object, key, .. } => {
                    set_on.entry(object.clone()).or_default().push(id);
                    for word in words::of(key) {
                        keyed.entry(word.to_string()).or_default().push(id);
                    }
                }
            }
        }
        let Reader {
            units, properties, ..
        } = reader;
        Ok(Self {
            namespace,
            units,
            program,
            declared,
            keyed,
            set_on,
            properties,
        })
    }

    /// The units that a page with the words <page> can find, or each unit when
    /// code that the page reaches can list an object's keys.
    pub(crate) fn reach<'a>(&'a self, page: impl Iterator<Item = &'a str>) -> Kept<'a> {
        let mut kept = Kept {
            script: self,
            whole: false,
            units: vec![false; self.units.len()],
            named: HashSet::new(),
            keys: HashSet::new(),
            uses: HashSet::new(),
            holds: HashSet::new(),
            words: Words::default(),
        };
        for word in page {
            kept.words.say(word);
        }
        kept.units[PROGRAM] = true;
        let mut pending = vec![PROGRAM];
        while let Some(id) = pending.pop() {
            let unit = &self.units[id];
            if unit.lists {
                kept.whole = true;
                kept.units.fill(true);
                return kept;
            }
            let mut candidates = unit.children.clone();
            for name in &unit.uses {
                if kept.uses.insert(name) {
                    candidates.extend(self.declared.get(name).into_iter().flatten());
                    candidates.extend(self.set_on.get(name).into_iter().flatten());
                }
            }
            for name in &unit.holds {
                if kept.holds.insert(name) {
                    for &table in self.declared.get(name).into_iter().flatten() {
                        candidates.extend(&self.units[table].children);
                    }
                    candidates.extend(self.set_on.get(name).into_iter().flatten());
                }
            }
            for word in &unit.words {
                if kept.words.say(word) {
                    candidates.extend(self.keyed.get(word).into_iter().flatten());
                }
            }
            for id in candidates {
                if !kept.units[id] && kept.units[self.units[id].parent] && kept.finds(id) {
                    kept.units[id] = true;
                    if let Found::Key(key) | Found::Property { key, .. } = &self.units[id].found {
                        kept.keys.insert(key);
                    }
                    pending.push(id);
                }
            }
        }
        kept.name_components();
        kept
    }

    /// Whether <name> is a variable set to an object of data.
    fn has_table(&self, name: &str) -> bool {
        let mut declared = self.declared.get(name).into_iter().flatten();
        declared.any(|&id| self.units[id].table)
    }
}

/// The units of a script that a page can find.
#[derive(Debug)]
pub(crate) struct Kept<'a> {
    script: &'a Script,
    /// Whether code that the page reaches can list an object's keys, so that
    /// each unit stays. The other fields then have what was read before that
    /// code.
    pub(crate) whole: bool,
    units: Vec<bool>,
    /// The units besides those that only name a component that stays.
    named: HashSet<UnitId>,
    /// The keys of the entries that stay.
    keys: HashSet<&'a str>,
    uses: HashSet<&'a str>,
    holds: HashSet<&'a str>,
    /// The words of the page and of the units.
    pub(crate) words: Words<'a>,
}

impl<'a> Kept<'a> {
    pub(crate) fn namespace(&self) -> &str {
        &self.script.namespace
    }

    fn stays(&self, id: UnitId) -> bool {
        self.units[id] || self.named.contains(&id)
    }

    /// Adds the entries that only name what stays. One such entry can be what
    /// another names, as `Row` of `{ Row: Row }` is for `MAC.Row`.
    fn name_components(&mut self) {
        let script = self.script;
        loop {
            let mut found = Vec::new();
            for (id, unit) in script.units.iter().enumerate() {
                if let (Found::Key(key), Some(alias)) = (&unit.found, &unit.alias)
                    && !self.stays(id)
                    && self.units[unit.parent]
                    && let Some(variables) = self.names_kept(alias)
                {
                    found.push((id, key, variables));
                }
            }
            if found.is_empty() {
                return;
            }
            for (id, key, variables) in found {
                self.named.insert(id);
                self.named.extend(variables);
                self.keys.insert(key);
            }
        }
    }

    /// Whether what <alias> names stays: none when it does not, and otherwise
    /// the variables that <alias> names it through and that only give it
    /// another name.
    fn names_kept(&self, alias: &'a Alias) -> Option<Vec<UnitId>> {
        let mut through = Vec::new();
        let mut alias = alias;
        loop {
            let known = |key: &String| self.keys.contains(key.as_str()) || self.words.names(key);
            if !alias.keys.iter().all(known) {
                return None;
            }
            if self.uses.contains(alias.variable.as_str()) {
                return Some(through);
            }
            let &[id] = self.script.declared.get(&alias.variable)?.as_slice() else {
                return None;
            };
            let unit = &self.script.units[id];
            if through.contains(&id) || !self.units[unit.parent] {
                return None;
            }
            through.push(id);
            alias = unit.alias.as_ref()?;
        }
    }

    /// Whether the page or a unit that stays finds the unit <id>, whose parent
    /// stays.
    fn finds(&self, id: UnitId) -> bool {
        let unit = &self.script.units[id];
        match &unit.found {
            Found::Loading => true,
            Found::Name(name) => self.uses.contains(name.as_str()),
            Found::Key(key) => {
                let parent = &self.script.units[unit.parent];
                self.words.names(key) || (parent.table && self.held(&parent.found))
            }
            Found::Property { object, own, key } => {
                self.uses.contains(object.as_str())
                    && (self.words.names(key)
                        || (*own == shown::Own::Literal && self.holds(object)))
            }
        }
    }

    fn held(&self, found: &Found) -> bool {
        matches!(found, Found::Name(name) if self.holds(name))
    }

    /// Whether code that stays does more with the variable <name> than look up
    /// a key, so that a table of that name keeps each entry.
    pub(crate) fn holds(&self, name: &str) -> bool {
        self.holds.contains(name)
    }

    /// Whether a statement of the script sets a property <key>.
    pub(crate) fn sets_property(&self, key: &str) -> bool {
        self.script.properties.contains(key)
    }

    /// The keys that statements of the script set as properties.
    pub(crate) fn properties(&self) -> &BTreeSet<String> {
        &self.script.properties
    }

    /// Whether an object that stays has an entry or a property <key> that is
    /// left out.
    pub(crate) fn lacks(&self, key: &str) -> bool {
        words::of(key)
            .take(1)
            .flat_map(|word| self.script.keyed.get(word).into_iter().flatten())
            .any(|&id| {
                let unit = &self.script.units[id];
                !self.stays(id)
                    && self.units[unit.parent]
                    && matches!(
                        &unit.found,
                        Found::Key(known) | Found::Property { key: known, .. } if known == key
                    )
            })
    }

    /// The script with the units that stay and a header that names its
    /// namespace alone.
    pub(crate) fn text(&self) -> String {
        let header = Header {
            namespace: self.script.namespace.clone(),
        };
        let header = serde_json::to_string(&header).expect("a header serializes");
        let mut out = format!("{HEADER_START}{header}{HEADER_END}\n");
        self.print(&self.script.program, false, &mut out);
        out.push('\n');
        out
    }

    /// The code of `text`, which passes each key it computes to the page's
    /// `RECORDER`, with the name of the table it looks the key up in, or null
    /// for an object that is no table: to `asks` when it asks whether an object
    /// has the key, and to `reads` when it reads what the object has there,
    /// after it passes the object to `from`.
    pub(crate) fn watched(&self) -> String {
        let mut out = String::new();
        self.print(&self.script.program, true, &mut out);
        out.push('\n');
        out
    }

    fn print(&self, pieces: &[Piece], watched: bool, out: &mut String) {
        for piece in pieces {
            match piece {
                Piece::Text(text) => out.push_str(text),
                Piece::Key { key, .. } if !watched => self.print(key, watched, out),
                Piece::Object(object) if !watched => self.print(object, watched, out),
                Piece::Object(object) => {
                    out.push_str(&format!("{RECORDER}.from("));
                    self.print(object, watched, out);
                    out.push(')');
                }
                Piece::Key {
                    key,
                    variable,
                    asked,
                } => {
                    let table = variable.as_ref().filter(|name| self.script.has_table(name));
                    let table = serde_json::to_string(&table).expect("a name serializes");
                    let record = if *asked { "asks" } else { "reads" };
                    out.push_str(&format!("{RECORDER}.{record}({table}, ("));
                    self.print(key, watched, out);
                    out.push_str("))");
                }
                Piece::Run(run) => self.print_run(run, watched, out),
            }
        }
    }

    fn print_run(&self, run: &Run, watched: bool, out: &mut String) {
        if run.empty {
            out.push_str(&run.before);
        }
        let mut first = true;
        for item in &run.items {
            if item.unit.is_some_and(|id| !self.stays(id)) {
                continue;
            }
            let start = out.len();
            out.push_str(match (first, run.empty) {
                (false, _) => run.separator,
                (true, false) => &run.before,
                (true, true) => "",
            });
            let body = out.len();
            self.print(&item.pieces, watched, out);
            if out.len() == body {
                out.truncate(start);
            } else {
                first = false;
            }
        }
        if run.empty || !first {
            out.push_str(run.after);
        }
    }
}

/// The functions of `Object` that list no keys and look none up.
const OBJECT_FUNCTIONS: [&str; 3] = ["assign", "freeze", "is"];

/// The statements that a `;` ends.
const ENDED: [&str; 7] = [
    "expression_statement",
    "return_statement",
    "throw_statement",
    "break_statement",
    "continue_statement",
    "debugger_statement",
    "do_statement",
];

fn is_function(node: Node) -> bool {
    matches!(
        node.kind(),
        "function_expression" | "arrow_function" | "generator_function"
    )
}

/// The children of <node> that are code, with its keywords and signs.
fn children<'t>(node: Node<'t>) -> Vec<Node<'t>> {
    node.children(&mut node.walk()).collect()
}

/// The named children of <node>, without comments.
fn parts<'t>(node: Node<'t>) -> Vec<Node<'t>> {
    node.named_children(&mut node.walk())
        .filter(|child| child.kind() != "comment")
        .collect()
}

fn field<'t>(node: Node<'t>, name: &str) -> Option<Node<'t>> {
    node.child_by_field_name(name)
}

/// Whether evaluating <node> only makes a value: it calls nothing and sets
/// nothing.
fn is_data(node: Node) -> bool {
    is_function(node)
        || match node.kind() {
            "string"
            | "number"
            | "true"
            | "false"
            | "null"
            | "undefined"
            | "regex"
            | "identifier"
            | "shorthand_property_identifier" => true,
            "member_expression" => field(node, "object").is_some_and(is_data),
            "object" | "array" | "parenthesized_expression" => parts(node).into_iter().all(is_data),
            "unary_expression" => {
                field(node, "operator").is_some_and(|sign| sign.kind() != "delete")
                    && parts(node).into_iter().all(is_data)
            }
            "pair" => {
                field(node, "key").is_some_and(|key| key.kind() != "computed_property_name")
                    && field(node, "value").is_some_and(is_data)
            }
            _ => false,
        }
}

/// Whether <node> calls nothing and sets nothing outside the functions it
/// makes.
fn is_quiet(node: Node) -> bool {
    is_function(node)
        || !matches!(
            node.kind(),
            "call_expression"
                | "new_expression"
                | "assignment_expression"
                | "augmented_assignment_expression"
                | "update_expression"
                | "await_expression"
                | "yield_expression"
        ) && children(node).into_iter().all(is_quiet)
}

/// Whether code computes the key <node>, and does not write it down there.
fn is_computed(node: Node) -> bool {
    !matches!(node.kind(), "string" | "number")
}

/// Whether <name> can name a component: a capital, then letters and digits.
pub(crate) fn is_component(name: &str) -> bool {
    boards::component_key::ComponentKey::of(name).is_some()
}

struct Reader<'t> {
    text: &'t str,
    /// The global that has the components.
    namespace: &'t str,
    shown: shown::Shown,
    units: Vec<Unit>,
    /// The ids of the nodes that find no entry that is left out: the
    /// `Object.keys` of a loop that copies entries, its lookups of the entry it
    /// copies, and the `Object.hasOwn` of a call whose key is recorded.
    known: HashSet<usize>,
    /// The ids of the blocks that are the script's own code: the bodies of the
    /// functions that it calls as it loads.
    loading: HashSet<usize>,
    /// The keys that statements set as properties.
    properties: BTreeSet<String>,
}

impl<'t> Reader<'t> {
    fn unit(&mut self, found: Found, parent: UnitId) -> UnitId {
        let id = self.units.len();
        self.units.push(Unit {
            found,
            alias: None,
            parent,
            children: Vec::new(),
            table: false,
            uses: BTreeSet::new(),
            holds: BTreeSet::new(),
            words: BTreeSet::new(),
            lists: false,
        });
        if id != PROGRAM {
            self.units[parent].children.push(id);
        }
        id
    }

    fn slice(&self, node: Node) -> &'t str {
        &self.text[node.byte_range()]
    }

    /// What <node> names, when it is a name or the keys looked up from one.
    fn alias(&self, node: Node) -> Option<Alias> {
        match node.kind() {
            "identifier" | "shorthand_property_identifier" => Some(Alias {
                variable: self.slice(node).to_string(),
                keys: Vec::new(),
            }),
            "member_expression" => {
                let mut alias = self.alias(field(node, "object")?)?;
                alias
                    .keys
                    .push(self.slice(field(node, "property")?).to_string());
                Some(alias)
            }
            _ => None,
        }
    }

    fn say(&mut self, text: &str, unit: UnitId) {
        self.units[unit]
            .words
            .extend(words::of(text).map(str::to_string));
    }

    /// The code of <unit> uses the name <node>: to look a key up in it, or,
    /// with <holds>, for more.
    fn uses(&mut self, node: Node, unit: UnitId, holds: bool) {
        let name = self.slice(node).to_string();
        let unit = &mut self.units[unit];
        if matches!(name.as_str(), "Object" | "Reflect" | "eval" | "Function") {
            unit.lists = true;
        }
        if holds {
            unit.holds.insert(name.clone());
        }
        unit.uses.insert(name);
    }

    /// The pieces of <node> as <print> gives them for each of its children.
    /// Between two children stays a line break where the code has one, or a
    /// space where it has a space or a comment.
    fn join(
        &mut self,
        node: Node<'t>,
        mut print: impl FnMut(&mut Self, Node<'t>) -> Vec<Piece>,
    ) -> Vec<Piece> {
        let mut out = Vec::new();
        let mut end = node.start_byte();
        let mut gap = String::new();
        for child in children(node) {
            gap.push_str(&self.text[end..child.start_byte()]);
            end = child.end_byte();
            if child.kind() == "comment" {
                gap.push(' ');
                continue;
            }
            let between = std::mem::take(&mut gap);
            push(
                &mut out,
                match between.trim() {
                    "" if between.contains('\n') => "\n",
                    "" if between.is_empty() => "",
                    "" => " ",
                    _ => &between,
                },
            );
            out.extend(print(self, child));
        }
        push(&mut out, self.text[end..node.end_byte()].trim_end());
        out
    }

    /// The pieces of <node>, whose code is <unit>'s.
    fn pieces(&mut self, node: Node<'t>, unit: UnitId) -> Vec<Piece> {
        match node.kind() {
            "comment" => Vec::new(),
            "program" => vec![self.statements(node, unit, "", "")],
            "statement_block" => vec![self.statements(node, unit, "{", "}")],
            "variable_declaration" | "lexical_declaration" => {
                vec![self.declaration(node, unit, false)]
            }
            "object" => vec![self.object(node, unit, false)],
            "function_declaration"
            | "function_expression"
            | "arrow_function"
            | "generator_function"
            | "generator_function_declaration" => self.function(node, unit),
            "identifier" | "shorthand_property_identifier" => {
                self.uses(node, unit, true);
                text(self.slice(node))
            }
            "property_identifier" | "shorthand_property_identifier_pattern" => {
                self.say(self.slice(node), unit);
                text(self.slice(node))
            }
            "string" => {
                self.say(&cooked(self.text, node), unit);
                text(self.slice(node))
            }
            "template_string" => self.template(node, unit),
            "regex" => text(self.slice(node)),
            "member_expression" => self.member(node, unit),
            "subscript_expression" => self.subscript(node, unit, true),
            "assignment_expression" => self.assignment(node, unit),
            "augmented_assignment_expression" | "update_expression" => {
                self.hold_target(node, unit);
                self.join(node, |reader, child| reader.pieces(child, unit))
            }
            "unary_expression" => {
                if field(node, "operator").is_some_and(|sign| self.slice(sign) == "delete") {
                    self.hold_target(node, unit);
                }
                self.join(node, |reader, child| reader.pieces(child, unit))
            }
            "binary_expression" => self.binary(node, unit),
            "call_expression" => self.call(node, unit),
            "for_in_statement" => {
                if field(node, "operator").is_some_and(|sign| self.slice(sign) == "in") {
                    self.units[unit].lists = true;
                }
                self.join(node, |reader, child| reader.pieces(child, unit))
            }
            "with_statement" => {
                self.units[unit].lists = true;
                text(self.slice(node))
            }
            "object_pattern" => {
                if parts(node).into_iter().any(|part| {
                    field(part, "key").is_some_and(|key| key.kind() == "computed_property_name")
                }) {
                    self.units[unit].lists = true;
                }
                self.join(node, |reader, child| reader.pieces(child, unit))
            }
            _ if node.child_count() == 0 => text(self.slice(node)),
            _ => self.join(node, |reader, child| reader.pieces(child, unit)),
        }
    }

    /// Whether evaluating <node> only makes a value, or calls a function that
    /// only makes one with arguments that are data.
    fn makes(&self, node: Node) -> bool {
        is_data(node) || self.shown.makes.contains(&node.id())
    }

    /// The body of the function that <statement> calls, as in
    /// `(function () { ... })();`.
    fn called_body(statement: Node<'t>) -> Option<Node<'t>> {
        let call = parts(statement)
            .into_iter()
            .find(|part| part.kind() == "call_expression")?;
        let function = field(call, "function")?;
        let function = match function.kind() {
            "parenthesized_expression" => parts(function).into_iter().next()?,
            _ => function,
        };
        field(function, "body").filter(|_| is_function(function))
    }

    /// The unit that <statement> of the script's own code is, when it sets one
    /// property of the namespace, or of a function or a literal of the script,
    /// to data, a function or a name.
    fn property(&mut self, statement: Node<'t>, unit: UnitId) -> Option<UnitId> {
        let &[assignment] = parts(statement).as_slice() else {
            return None;
        };
        if assignment.kind() != "assignment_expression" {
            return None;
        }
        let target = field(assignment, "left").filter(|t| t.kind() == "member_expression")?;
        let value = field(assignment, "right").filter(|value| is_data(*value))?;
        let object = field(target, "object")?;
        let key = self.slice(field(target, "property")?).to_string();
        if READ_BY_ITSELF.contains(&key.as_str()) {
            return None;
        }
        let of_namespace = object.kind() == "member_expression"
            && field(object, "object").is_some_and(|o| self.slice(o) == "window")
            && field(object, "property").is_some_and(|p| self.slice(p) == self.namespace);
        let found = if of_namespace {
            Found::Key(key.clone())
        } else {
            Found::Property {
                object: self.slice(object).to_string(),
                own: *self.shown.sets.get(&assignment.id())?,
                key: key.clone(),
            }
        };
        let id = self.unit(found, unit);
        // The element list of a picture names a component by a property of the
        // namespace, as it does by an entry.
        if of_namespace && is_component(&key) {
            self.units[id].alias = self.alias(value);
        }
        self.properties.insert(key);
        Some(id)
    }

    /// The statements of <node> between <before> and <after>. Each function
    /// among them, each variable that `declaration` makes one and each
    /// statement that `property` makes one is a unit.
    fn statements(
        &mut self,
        node: Node<'t>,
        unit: UnitId,
        before: &str,
        after: &'static str,
    ) -> Piece {
        let own = node.kind() == "program" || self.loading.contains(&node.id());
        let items = parts(node)
            .into_iter()
            .map(|statement| match statement.kind() {
                "function_declaration" => {
                    let name = field(statement, "name").expect("a declared function has a name");
                    let id = self.unit(Found::Name(self.slice(name).to_string()), unit);
                    Item {
                        unit: Some(id),
                        pieces: self.function(statement, id),
                    }
                }
                "variable_declaration" | "lexical_declaration" => Item {
                    unit: None,
                    pieces: vec![self.declaration(statement, unit, true)],
                },
                kind => {
                    let copying = self.copy_loop(statement);
                    self.known.extend(copying.into_iter().flatten());
                    let mut property = None;
                    if own && kind == "expression_statement" {
                        self.loading
                            .extend(Self::called_body(statement).map(|body| body.id()));
                        property = self.property(statement, unit);
                    }
                    let mut pieces = self.pieces(statement, property.unwrap_or(unit));
                    if ENDED.contains(&kind) && !self.slice(statement).ends_with(';') {
                        push(&mut pieces, ";");
                    }
                    Item {
                        unit: property,
                        pieces,
                    }
                }
            })
            .collect();
        Piece::Run(Run {
            before: before.to_string(),
            separator: "\n",
            after,
            empty: true,
            items,
        })
    }

    /// The variables that <node> declares. With <units>, each that is set to a
    /// function, to data, to a name or to a call that `makes` is a unit.
    fn declaration(&mut self, node: Node<'t>, unit: UnitId, units: bool) -> Piece {
        let keyword = children(node)[0];
        let items = parts(node)
            .into_iter()
            .map(|declared| {
                let name = field(declared, "name").expect("a declaration names its variable");
                let value = field(declared, "value");
                let named = (name.kind() == "identifier").then(|| self.slice(name).to_string());
                let id = match (named, value) {
                    (Some(name), Some(value)) if units && self.makes(value) => {
                        Some(self.unit(Found::Name(name), unit))
                    }
                    _ => None,
                };
                let owner = id.unwrap_or(unit);
                let table = id.is_some() && value.is_some_and(|value| value.kind() == "object");
                self.units[owner].table |= table;
                if let (Some(id), Some(value)) = (id, value) {
                    self.units[id].alias = self.alias(value);
                }
                let pieces = self.join(declared, |reader, child| {
                    if child.id() == name.id() && name.kind() == "identifier" {
                        text(reader.slice(child))
                    } else if table && Some(child.id()) == value.map(|value| value.id()) {
                        vec![reader.object(child, owner, true)]
                    } else {
                        reader.pieces(child, owner)
                    }
                });
                Item { unit: id, pieces }
            })
            .collect();
        Piece::Run(Run {
            before: format!("{} ", self.slice(keyword)),
            separator: ", ",
            after: ";",
            empty: false,
            items,
        })
    }

    /// The object <node>. Each entry of a <table> is a unit, and so is an entry
    /// of another object that has a component's name and is a function, a name
    /// or a call that `makes`.
    fn object(&mut self, node: Node<'t>, unit: UnitId, table: bool) -> Piece {
        let items = parts(node)
            .into_iter()
            .map(|entry| {
                let key = match entry.kind() {
                    "pair" => field(entry, "key").and_then(|key| match key.kind() {
                        "string" => Some(cooked(self.text, key)),
                        "computed_property_name" => None,
                        _ => Some(self.slice(key).to_string()),
                    }),
                    "shorthand_property_identifier" => Some(self.slice(entry).to_string()),
                    _ => None,
                };
                let names_value = |entry: Node| match field(entry, "value") {
                    Some(value) => {
                        is_function(value)
                            || matches!(value.kind(), "identifier" | "member_expression")
                                && is_data(value)
                            || self.shown.makes.contains(&value.id())
                    }
                    None => true,
                };
                let id = key
                    .filter(|key| table || (is_component(key) && names_value(entry)))
                    .map(|key| self.unit(Found::Key(key), unit));
                if let Some(id) = id.filter(|_| !table) {
                    self.units[id].alias = self.alias(field(entry, "value").unwrap_or(entry));
                }
                let owner = id.unwrap_or(unit);
                let key = field(entry, "key").filter(|key| key.kind() != "computed_property_name");
                let pieces = match (entry.kind(), key, field(entry, "value")) {
                    ("pair", Some(key), Some(value)) => {
                        let mut pieces = text(self.slice(key));
                        push(&mut pieces, ": ");
                        pieces.extend(self.pieces(value, owner));
                        pieces
                    }
                    _ => self.pieces(entry, owner),
                };
                Item { unit: id, pieces }
            })
            .collect();
        Piece::Run(Run {
            before: "{".to_string(),
            separator: ", ",
            after: "}",
            empty: true,
            items,
        })
    }

    /// The function <node>, whose own name and parameters are no use of a name.
    fn function(&mut self, node: Node<'t>, unit: UnitId) -> Vec<Piece> {
        let own = [field(node, "name"), field(node, "parameter")].map(|n| n.map(|n| n.id()));
        self.join(node, |reader, child| {
            if own.contains(&Some(child.id())) && child.kind() == "identifier" {
                text(reader.slice(child))
            } else if child.kind() == "formal_parameters" {
                reader.join(child, |reader, parameter| {
                    if parameter.kind() == "identifier" {
                        text(reader.slice(parameter))
                    } else {
                        reader.pieces(parameter, unit)
                    }
                })
            } else {
                reader.pieces(child, unit)
            }
        })
    }

    /// The template string <node>, whose text stays as it is.
    fn template(&mut self, node: Node<'t>, unit: UnitId) -> Vec<Piece> {
        let mut out = Vec::new();
        let mut end = node.start_byte();
        for child in parts(node) {
            if child.kind() != "template_substitution" {
                continue;
            }
            let between = &self.text[end..child.start_byte()];
            self.say(between, unit);
            push(&mut out, between);
            out.extend(self.join(child, |reader, child| reader.pieces(child, unit)));
            end = child.end_byte();
        }
        let rest = &self.text[end..node.end_byte()];
        self.say(rest, unit);
        push(&mut out, rest);
        out
    }

    /// <object>, in which the code of <unit> looks a key up.
    fn looked_up(&mut self, object: Node<'t>, unit: UnitId) -> Vec<Piece> {
        if object.kind() == "identifier" {
            self.uses(object, unit, false);
            text(self.slice(object))
        } else {
            self.pieces(object, unit)
        }
    }

    fn member(&mut self, node: Node<'t>, unit: UnitId) -> Vec<Piece> {
        let (Some(object), Some(property)) = (field(node, "object"), field(node, "property"))
        else {
            return self.join(node, |reader, child| reader.pieces(child, unit));
        };
        let read = self.slice(property);
        if matches!(read, "hasOwnProperty" | "propertyIsEnumerable") {
            self.units[unit].lists = true;
        }
        let known = match self.slice(object) {
            "Object" => OBJECT_FUNCTIONS.contains(&read) || self.known.contains(&node.id()),
            _ => false,
        };
        self.join(node, |reader, child| {
            if child.id() != object.id() {
                reader.pieces(child, unit)
            } else if known {
                text(reader.slice(child))
            } else {
                reader.looked_up(child, unit)
            }
        })
    }

    /// The lookup <node>. With <reads>, the code reads what it finds, and does
    /// not set it.
    fn subscript(&mut self, node: Node<'t>, unit: UnitId, reads: bool) -> Vec<Piece> {
        let object = field(node, "object").expect("a lookup has an object");
        let index = field(node, "index").expect("a lookup has a key");
        // A loop that copies entries misses none, and `super` is no value that
        // code can pass on.
        let recorded = reads
            && is_computed(index)
            && !self.known.contains(&node.id())
            && object.kind() != "super";
        self.join(node, |reader, child| {
            if child.id() == object.id() {
                let object = reader.looked_up(child, unit);
                if recorded {
                    vec![Piece::Object(object)]
                } else {
                    object
                }
            } else if child.id() == index.id() && recorded {
                reader.key(child, object, unit, false)
            } else {
                reader.pieces(child, unit)
            }
        })
    }

    /// The key <node> that code looks up in <object>, or, with <asked>, asks
    /// whether <object> has.
    fn key(&mut self, node: Node<'t>, object: Node<'t>, unit: UnitId, asked: bool) -> Vec<Piece> {
        let key = self.pieces(node, unit);
        if !is_computed(node) {
            return key;
        }
        let variable = (object.kind() == "identifier").then(|| self.slice(object).to_string());
        vec![Piece::Key {
            key,
            variable,
            asked,
        }]
    }

    /// Notes that <node>, which sets what its target names, sets a key of a
    /// variable when the target is a lookup in one.
    fn hold_target(&mut self, node: Node<'t>, unit: UnitId) {
        let target = field(node, "left").or_else(|| field(node, "argument"));
        if let Some(object) = target.and_then(|target| field(target, "object"))
            && object.kind() == "identifier"
        {
            self.uses(object, unit, true);
        }
    }

    fn assignment(&mut self, node: Node<'t>, unit: UnitId) -> Vec<Piece> {
        self.hold_target(node, unit);
        let target = field(node, "left").expect("an assignment has a target");
        self.join(node, |reader, child| {
            if child.id() == target.id() && child.kind() == "subscript_expression" {
                reader.subscript(child, unit, false)
            } else {
                reader.pieces(child, unit)
            }
        })
    }

    fn binary(&mut self, node: Node<'t>, unit: UnitId) -> Vec<Piece> {
        let (Some(left), Some(right)) = (field(node, "left"), field(node, "right")) else {
            return self.join(node, |reader, child| reader.pieces(child, unit));
        };
        let finds = field(node, "operator").is_some_and(|sign| self.slice(sign) == "in");
        self.join(node, |reader, child| {
            if finds && child.id() == left.id() {
                reader.key(child, right, unit, true)
            } else if finds && child.id() == right.id() {
                reader.looked_up(child, unit)
            } else {
                reader.pieces(child, unit)
            }
        })
    }

    fn call(&mut self, node: Node<'t>, unit: UnitId) -> Vec<Piece> {
        let arguments = field(node, "arguments");
        let question = field(node, "function").filter(|asks| self.slice(*asks) == "Object.hasOwn");
        let asked = match (question, arguments.map(parts).as_deref()) {
            (Some(question), Some(&[object, key]))
                if [object, key]
                    .iter()
                    .all(|part| part.kind() != "spread_element") =>
            {
                self.known.insert(question.id());
                Some((object, key))
            }
            _ => None,
        };
        self.join(node, |reader, child| match asked {
            Some((object, key)) if Some(child.id()) == arguments.map(|a| a.id()) => {
                reader.join(child, |reader, child| {
                    if child.id() == object.id() {
                        reader.looked_up(child, unit)
                    } else if child.id() == key.id() {
                        reader.key(child, object, unit, true)
                    } else {
                        reader.pieces(child, unit)
                    }
                })
            }
            _ => reader.pieces(child, unit),
        })
    }

    /// The ids of the `Object.keys` of <statement>, and of its lookups of the
    /// entry it copies, when it is a loop that copies entries:
    /// `Object.keys(from).forEach(function (key) { ... })`, whose function only
    /// reads entries of that key into variables and sets entries of that key.
    /// `from` has each such entry. A lookup of the key in another object may
    /// miss one, and so may a lookup in a function that runs later.
    fn copy_loop(&self, statement: Node<'t>) -> Option<Vec<usize>> {
        let only = |node: Node<'t>| match parts(node).as_slice() {
            &[part] => Some(part),
            _ => None,
        };
        let is = |node: Option<Node<'t>>, kind: &str| node.filter(|node| node.kind() == kind);
        let call = is(
            (statement.kind() == "expression_statement")
                .then(|| only(statement))
                .flatten(),
            "call_expression",
        )?;
        let each = is(field(call, "function"), "member_expression")?;
        let listing = is(field(each, "object"), "call_expression")?;
        let keys = field(listing, "function")?;
        if self.slice(keys) != "Object.keys" || self.slice(field(each, "property")?) != "forEach" {
            return None;
        }
        let from = is(only(field(listing, "arguments")?), "identifier")?;
        let copy = is(only(field(call, "arguments")?), "function_expression")?;
        let key = is(only(field(copy, "parameters")?), "identifier")?;
        let at_key = |node: Node<'t>| {
            node.kind() == "subscript_expression"
                && field(node, "object").is_some_and(|object| object.kind() == "identifier")
                && field(node, "index").is_some_and(|index| self.slice(index) == self.slice(key))
        };
        let renames = |declared: Node<'t>| {
            field(declared, "name").is_none_or(|name| {
                name.kind() != "identifier"
                    || [from, key]
                        .map(|node| self.slice(node))
                        .contains(&self.slice(name))
            })
        };
        let copies = |step: Node<'t>| match step.kind() {
            "variable_declaration" | "lexical_declaration" => parts(step)
                .into_iter()
                .all(|declared| !renames(declared) && field(declared, "value").is_some_and(at_key)),
            "expression_statement" => is(only(step), "assignment_expression").is_some_and(|set| {
                field(set, "left").is_some_and(at_key) && field(set, "right").is_some_and(is_quiet)
            }),
            _ => false,
        };
        let body = field(copy, "body")?;
        if !parts(body).into_iter().all(copies) {
            return None;
        }
        let mut found = vec![keys.id()];
        let mut pending = vec![body];
        while let Some(node) = pending.pop() {
            if at_key(node)
                && field(node, "object").map(|o| self.slice(o)) == Some(self.slice(from))
            {
                found.push(node.id());
            }
            pending.extend(parts(node).into_iter().filter(|part| !is_function(*part)));
        }
        Some(found)
    }
}

fn text(text: &str) -> Vec<Piece> {
    let mut out = Vec::new();
    push(&mut out, text);
    out
}

/// Adds <text> to the end of <pieces>.
fn push(pieces: &mut Vec<Piece>, text: &str) {
    match pieces.last_mut() {
        _ if text.is_empty() => {}
        Some(Piece::Text(last)) => last.push_str(text),
        _ => pieces.push(Piece::Text(text.to_string())),
    }
}

/// The value of the string literal <node> of <text>.
fn cooked(text: &str, node: Node) -> String {
    let mut out = String::new();
    for part in parts(node) {
        let part_text = &text[part.byte_range()];
        if part.kind() != "escape_sequence" {
            out.push_str(part_text);
            continue;
        }
        let escape = &part_text[1..];
        let code = |digits: &str| {
            u32::from_str_radix(digits, 16)
                .ok()
                .and_then(char::from_u32)
                // Half of a surrogate pair, which no word has.
                .unwrap_or(char::REPLACEMENT_CHARACTER)
        };
        let rest = &escape[escape.chars().next().map_or(0, char::len_utf8)..];
        match escape.chars().next() {
            Some('u') => out.push(code(rest.trim_matches(['{', '}']))),
            Some('x') => out.push(code(rest)),
            Some('n' | 'r' | 't' | 'b' | 'v' | 'f' | '0') => out.push(' '),
            // A line break after a backslash is no part of the string.
            Some('\n' | '\r') | None => {}
            Some(other) => out.push(other),
        }
    }
    out
}

#[cfg(test)]
#[path = "script_tests.rs"]
mod tests;

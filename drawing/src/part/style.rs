//! The design system's token sheet and style sheet, read by a CSS parser into
//! rules, of which `Styles::reached` keeps what can change a page:
//!
//! - a rule that has a selector whose classes elements of the page can have
//!   (words.rs, `styles`). `matching` cuts a list of selectors the same way;
//! - of the custom properties that a rule declares, those that a page or its
//!   code can name (words.rs, `sets`) or that what stays names, and those that
//!   the values of these name in turn;
//! - the `@font-face` rules of the families whose words the page, its code or
//!   what stays writes down.
//!
//! What a page draws is checked against the same after the draw (part.rs,
//! `Reached::check`): each class of an element, and each custom property that
//! its styles use or its code reads.

use super::words::{self, Words};
use std::collections::{BTreeSet, HashMap, HashSet};
use tree_sitter::Node;

#[derive(Debug)]
enum Item {
    Rule(Rule),
    /// The rules inside a condition, such as `@media`.
    Group {
        condition: String,
        items: Vec<Item>,
    },
    FontFace {
        /// The words of the family's name, in lower case.
        family: Vec<String>,
        text: String,
    },
    /// What applies to a page whatever its classes, such as `@keyframes`.
    Other(String),
}

#[derive(Debug)]
struct Rule {
    /// The classes each selector of the rule needs.
    needs: Vec<BTreeSet<String>>,
    text: String,
    /// The selectors as written, and what the braces after them have.
    head: String,
    body: Vec<Declaration>,
}

/// A declaration of a rule, or a rule nested in one.
#[derive(Debug)]
struct Declaration {
    /// The custom property that it declares.
    custom: Option<String>,
    text: String,
}

#[derive(Debug)]
pub(crate) struct Style(Vec<Item>);

impl Style {
    /// The style sheet <text>; an error says why it cannot be taken apart.
    pub(crate) fn read(text: &str) -> Result<Self, String> {
        let tree = super::parse(&tree_sitter_css::LANGUAGE.into(), text)?;
        Ok(Self(items(tree.root_node(), text)))
    }
}

/// The token sheet and the style sheet of a design system.
#[derive(Debug)]
pub(crate) struct Styles {
    pub(crate) tokens: Style,
    pub(crate) bundle: Style,
}

/// What a page draws with of a design system's sheets.
pub(crate) struct Sheets<'a> {
    pub(crate) tokens_css: String,
    pub(crate) bundle_css: String,
    /// The custom properties that a rule which can apply to the page declares
    /// and the sheets leave out.
    pub(crate) lacked: HashSet<&'a str>,
}

impl Styles {
    /// The rules that can apply to a page with <words>, without comments.
    pub(crate) fn reached<'a>(&'a self, words: &Words) -> Sheets<'a> {
        let mut names = Names::default();
        for sheet in [&self.tokens, &self.bundle] {
            names.read(&sheet.0, words);
        }
        let (named, lacked) = names.named(words);
        let mut families: HashSet<String> = words.iter().map(str::to_lowercase).collect();
        for sheet in [&self.tokens, &self.bundle] {
            let mut out = String::new();
            print(&sheet.0, words, &named, None, &mut out);
            families.extend(words::of(&out).map(str::to_lowercase));
        }
        let [tokens_css, bundle_css] = [&self.tokens, &self.bundle].map(|sheet| {
            let mut out = String::new();
            print(&sheet.0, words, &named, Some(&families), &mut out);
            out
        });
        Sheets {
            tokens_css,
            bundle_css,
            lacked,
        }
    }
}

/// The custom properties that <text> names.
fn properties(text: &str) -> impl Iterator<Item = &str> {
    words::of(text).filter(|word| word.len() > 2 && word.starts_with("--"))
}

/// The custom properties that the rules of the sheets which apply to a page
/// declare and name.
#[derive(Default)]
struct Names<'a> {
    /// Those that each declared property's values name.
    declared: HashMap<&'a str, Vec<&'a str>>,
    /// Those that anything else names.
    used: Vec<&'a str>,
}

impl<'a> Names<'a> {
    fn read(&mut self, items: &'a [Item], words: &Words) {
        for item in items {
            match item {
                Item::Rule(rule) if rule.applies(words) => {
                    self.used.extend(properties(&rule.head));
                    for declaration in &rule.body {
                        match &declaration.custom {
                            Some(name) => {
                                self.declared.entry(name).or_default().extend(
                                    properties(&declaration.text).filter(|used| used != name),
                                )
                            }
                            None => self.used.extend(properties(&declaration.text)),
                        }
                    }
                }
                Item::Rule(_) | Item::FontFace { .. } => {}
                Item::Group { condition, items } => {
                    self.used.extend(properties(condition));
                    self.read(items, words);
                }
                Item::Other(text) => self.used.extend(properties(text)),
            }
        }
    }

    /// The properties that stay, those that <words> can name or that are used
    /// and those that their values name in turn, and the declared ones that
    /// do not.
    fn named(mut self, words: &Words) -> (HashSet<&'a str>, HashSet<&'a str>) {
        let mut pending: Vec<&str> = self
            .declared
            .keys()
            .copied()
            .filter(|name| words.sets(name))
            .chain(self.used)
            .collect();
        let mut named = HashSet::new();
        while let Some(name) = pending.pop() {
            if named.insert(name) {
                pending.extend(self.declared.remove(name).into_iter().flatten());
            }
        }
        (named, self.declared.into_keys().collect())
    }
}

impl Rule {
    fn applies(&self, words: &Words) -> bool {
        self.needs.iter().any(|classes| can_have(classes, words))
    }
}

/// Writes what of <items> stays to <out>. The `@font-face` rules stay when
/// <families> has each word of their family, and with no <families> none does.
fn print(
    items: &[Item],
    words: &Words,
    named: &HashSet<&str>,
    families: Option<&HashSet<String>>,
    out: &mut String,
) {
    let mut line = |text: &str| {
        out.push_str(text);
        out.push('\n');
    };
    for item in items {
        match item {
            Item::Rule(rule) if rule.applies(words) => {
                if rule.body.iter().all(|d| d.custom.is_none()) {
                    line(&rule.text);
                    continue;
                }
                let kept: Vec<&str> = rule
                    .body
                    .iter()
                    .filter(|d| d.custom.as_deref().is_none_or(|name| named.contains(name)))
                    .map(|d| d.text.as_str())
                    .collect();
                if !kept.is_empty() {
                    line(&format!("{} {{ {} }}", rule.head, kept.join(" ")));
                }
            }
            Item::Rule(_) => {}
            Item::Group { condition, items } => {
                let mut inside = String::new();
                print(items, words, named, families, &mut inside);
                if !inside.is_empty() {
                    line(&format!("{condition}{{\n{inside}}}"));
                }
            }
            Item::FontFace { family, text } => {
                if families.is_some_and(|said| family.iter().all(|word| said.contains(word))) {
                    line(text);
                }
            }
            Item::Other(text) => line(text),
        }
    }
}

/// Whether an element of a page with <words> can have each of <classes>. The
/// canvas's runtime gives elements classes of its own, which no page writes
/// down.
fn can_have(classes: &BTreeSet<String>, words: &Words) -> bool {
    classes
        .iter()
        .all(|class| class.starts_with(super::RUNTIME_CLASS) || words.styles(class))
}

/// The selectors of the list <list>, such as a marker setting's, that an
/// element of a page with <words> can match, as the list writes them; none
/// when no element can match one. A list that does not parse stays.
pub(crate) fn matching(list: &str, words: &Words) -> Option<String> {
    let whole = |why: &str| {
        crate::log::note(format_args!(
            "a marker's selector list `{list}` stays whole, which shots cannot take apart: {why}"
        ));
        Some(list.to_string())
    };
    let rule = format!("{list}{{}}");
    let tree = match super::parse(&tree_sitter_css::LANGUAGE.into(), &rule) {
        Ok(tree) => tree,
        Err(why) => return whole(&why),
    };
    let set = tree
        .root_node()
        .named_child(0)
        .filter(|set| set.kind() == "rule_set" && set.end_byte() == rule.len());
    let Some(set) = set else {
        return whole("it is not one list of selectors");
    };
    let selectors = selector_nodes(set);
    let kept: Vec<&str> = selectors
        .iter()
        .filter(|selector| can_have(&needs(**selector, &rule), words))
        .map(|selector| &rule[selector.byte_range()])
        .collect();
    match kept.len() {
        0 => None,
        all if all == selectors.len() => Some(list.to_string()),
        _ => Some(kept.join(",")),
    }
}

fn items(node: Node, text: &str) -> Vec<Item> {
    let mut found = Vec::new();
    for child in node.named_children(&mut node.walk()) {
        match child.kind() {
            "comment" => {}
            "rule_set" => found.push(Item::Rule(rule(child, text))),
            "media_statement" | "supports_statement" => {
                let block = block(child).expect("a condition has a block");
                found.push(Item::Group {
                    condition: uncommented(child, block.start_byte(), text),
                    items: items(block, text),
                });
            }
            _ => {
                let whole = uncommented(child, child.end_byte(), text);
                found.push(match font_family(child, text) {
                    Some(family) => Item::FontFace {
                        family,
                        text: whole,
                    },
                    None => Item::Other(whole),
                });
            }
        }
    }
    found
}

fn block(node: Node) -> Option<Node> {
    node.named_children(&mut node.walk())
        .find(|part| part.kind() == "block")
}

fn rule(node: Node, text: &str) -> Rule {
    let block = block(node).expect("a rule has a block");
    let body = block
        .named_children(&mut block.walk())
        .filter(|child| child.kind() != "comment")
        .map(|child| {
            let mut written = uncommented(child, child.end_byte(), text);
            let declared = (child.kind() == "declaration")
                .then(|| written.split_once(':'))
                .flatten();
            let custom = declared
                .map(|(property, _)| property.trim())
                .filter(|property| property.starts_with("--"))
                .map(str::to_string);
            if child.kind() == "declaration" && !written.ends_with(';') {
                written.push(';');
            }
            Declaration {
                custom,
                text: written,
            }
        })
        .collect();
    Rule {
        needs: selector_nodes(node)
            .into_iter()
            .map(|selector| needs(selector, text))
            .collect(),
        text: uncommented(node, node.end_byte(), text),
        head: uncommented(node, block.start_byte(), text)
            .trim_end()
            .to_string(),
        body,
    }
}

/// The words of the family that <node> gives a face of, when it is a
/// `@font-face` rule that names one.
fn font_family(node: Node, text: &str) -> Option<Vec<String>> {
    let keyword = node.child(0)?;
    if &text[keyword.byte_range()] != "@font-face" {
        return None;
    }
    let block = block(node)?;
    block
        .named_children(&mut block.walk())
        .filter(|child| child.kind() == "declaration")
        .find_map(|child| {
            let written = uncommented(child, child.end_byte(), text);
            let (property, value) = written.split_once(':')?;
            (property.trim() == "font-family")
                .then(|| words::of(value).map(str::to_lowercase).collect())
        })
}

/// The text of <node> up to <end>, without its comments.
fn uncommented(node: Node, end: usize, text: &str) -> String {
    fn comments(node: Node, found: &mut Vec<std::ops::Range<usize>>) {
        if node.kind() == "comment" {
            found.push(node.byte_range());
        }
        for child in node.children(&mut node.walk()) {
            comments(child, found);
        }
    }
    let mut found = Vec::new();
    comments(node, &mut found);
    let mut out = String::new();
    let mut from = node.start_byte();
    for comment in found.into_iter().filter(|comment| comment.end <= end) {
        out.push_str(&text[from..comment.start]);
        from = comment.end;
    }
    out.push_str(&text[from..end]);
    out
}

/// The selectors of the rule <node>.
fn selector_nodes(node: Node) -> Vec<Node> {
    let list = node
        .named_children(&mut node.walk())
        .find(|part| part.kind() == "selectors")
        .expect("a rule has selectors");
    list.named_children(&mut list.walk())
        .filter(|selector| selector.kind() != "comment")
        .collect()
}

/// The classes that <selector> needs an element, or one around or beside it,
/// to have. The arguments of a pseudo-class, as in `:not(.off)`, are no such
/// need.
fn needs(selector: Node, text: &str) -> BTreeSet<String> {
    fn classes(node: Node, text: &str, found: &mut BTreeSet<String>) {
        if node.kind() == "arguments" {
            return;
        }
        for child in node.children(&mut node.walk()) {
            // The parser calls the name of a pseudo-class, as in `:root`, a
            // class_name too.
            if node.kind() == "class_selector" && child.kind() == "class_name" {
                let class = &text[child.byte_range()];
                // An escaped class counts as no need: its rule stays.
                if !class.contains('\\') {
                    found.insert(class.to_string());
                }
            } else {
                classes(child, text, found);
            }
        }
    }
    let mut found = BTreeSet::new();
    classes(selector, text, &mut found);
    found
}

#[cfg(test)]
#[path = "style_tests.rs"]
mod tests;

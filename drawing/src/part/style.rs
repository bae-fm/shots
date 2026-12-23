//! The design system's style sheet, read by a CSS parser into rules. A rule
//! whose selectors each need a class that no element of a page can have
//! (words.rs, `styles`) changes nothing on the page, so `Style::reached` leaves
//! it out, and `matching` leaves such a selector out of a list of them. The
//! class of an element that a page draws is checked against the same words
//! after the draw (part.rs, `Reached::check`).

use super::words::Words;
use std::collections::BTreeSet;
use tree_sitter::Node;

#[derive(Debug)]
enum Item {
    Rule {
        /// The classes each selector of the rule needs.
        needs: Vec<BTreeSet<String>>,
        text: String,
    },
    /// The rules inside a condition, such as `@media`.
    Group { condition: String, items: Vec<Item> },
    /// What applies to a page whatever its classes, such as `@font-face`.
    Other(String),
}

#[derive(Debug)]
pub(crate) struct Style(Vec<Item>);

impl Style {
    /// The style sheet <text>; an error says why it cannot be taken apart.
    pub(crate) fn read(text: &str) -> Result<Self, String> {
        let tree = super::parse(&tree_sitter_css::LANGUAGE.into(), text)?;
        Ok(Self(items(tree.root_node(), text)))
    }

    /// The rules that can apply to a page with <words>, without comments.
    pub(crate) fn reached(&self, words: &Words) -> String {
        let mut out = String::new();
        print(&self.0, words, &mut out);
        out
    }
}

fn print(items: &[Item], words: &Words, out: &mut String) {
    for item in items {
        match item {
            Item::Rule { needs, text } => {
                if needs.iter().any(|classes| can_have(classes, words)) {
                    out.push_str(text);
                    out.push('\n');
                }
            }
            Item::Group { condition, items } => {
                let mut inside = String::new();
                print(items, words, &mut inside);
                if !inside.is_empty() {
                    out.push_str(&format!("{condition}{{\n{inside}}}\n"));
                }
            }
            Item::Other(text) => {
                out.push_str(text);
                out.push('\n');
            }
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
    let rule = format!("{list}{{}}");
    let parsed = super::parse(&tree_sitter_css::LANGUAGE.into(), &rule);
    let set = parsed.as_ref().ok().and_then(|tree| {
        tree.root_node()
            .named_child(0)
            .filter(|set| set.kind() == "rule_set" && set.end_byte() == rule.len())
    });
    let Some(set) = set else {
        return Some(list.to_string());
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
            "rule_set" => found.push(Item::Rule {
                needs: selector_nodes(child)
                    .into_iter()
                    .map(|selector| needs(selector, text))
                    .collect(),
                text: uncommented(child, child.end_byte(), text),
            }),
            "media_statement" | "supports_statement" => {
                let block = child
                    .named_children(&mut child.walk())
                    .find(|part| part.kind() == "block")
                    .expect("a condition has a block");
                found.push(Item::Group {
                    condition: uncommented(child, block.start_byte(), text),
                    items: items(block, text),
                });
            }
            _ => found.push(Item::Other(uncommented(child, child.end_byte(), text))),
        }
    }
    found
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

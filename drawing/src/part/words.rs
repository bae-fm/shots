//! The words that a page and the design system's code it runs write down: the
//! runs of letters, digits, `-`, `_` and `$` in their strings, their property
//! names and the page's text.
//!
//! A page finds a component, an entry of a table or a style by a name that is
//! one of these words, or by a name that code puts together from them. The two
//! ways that names are put together have a rule each: `names` for the key of
//! an object, and `styles` for a class.

use std::collections::HashSet;

/// The longest word that a set stores. A longer one, such as a picture's
/// data, counts as written down.
const LONGEST: usize = 128;

fn in_word(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '-' | '$')
}

/// The words of <text>, in order. A `data:` URL gives none.
pub(crate) fn of(text: &str) -> impl Iterator<Item = &str> {
    let text = if text.starts_with("data:") { "" } else { text };
    text.split(|c| !in_word(c)).filter(|word| !word.is_empty())
}

#[derive(Debug, Default)]
pub(crate) struct Words<'a>(HashSet<&'a str>);

impl<'a> Words<'a> {
    /// Adds <word>; true when the set lacked it.
    pub(crate) fn say(&mut self, word: &'a str) -> bool {
        word.len() <= LONGEST && self.0.insert(word)
    }

    /// Whether <word> is written down, or is a number, which code counts to.
    pub(crate) fn said(&self, word: &str) -> bool {
        word.len() > LONGEST || word.bytes().all(|b| b.is_ascii_digit()) || self.0.contains(word)
    }

    /// Whether code can look up the key <name>: each word of <name> is
    /// written down, as `gear` and `bold` are for `gear:bold`.
    pub(crate) fn names(&self, name: &str) -> bool {
        of(name).all(|word| self.said(word))
    }

    /// The words that are written down.
    pub(crate) fn iter(&self) -> impl Iterator<Item = &'a str> {
        self.0.iter().copied()
    }

    /// Whether code or a page can name the custom property <name>, which
    /// starts with `--`: it is written down, with or without its dashes, as
    /// `gap` is for `'var(--' + 'gap'`; or a written start or end can make
    /// what follows the dashes, as `styles` decides for a class, or the start
    /// with its dashes, as `--accent-` does. The dashes alone, which each
    /// HTML comment writes, make none.
    pub(crate) fn sets(&self, name: &str) -> bool {
        let bare = &name[2..];
        self.said(name)
            || self.styles(bare)
            || bare
                .char_indices()
                .any(|(at, c)| at > 0 && matches!(c, '-' | '_') && self.0.contains(&name[..at + 3]))
    }

    /// Whether an element can have the class <class>: the class is written
    /// down, or it starts with a word that ends in `-` or `_`, as `button-`
    /// does in `'button-' + kind`, or it ends with a word that starts with one
    /// and the rest is such a class.
    pub(crate) fn styles(&self, class: &str) -> bool {
        self.said(class)
            || class.char_indices().any(|(at, c)| {
                matches!(c, '-' | '_')
                    && (self.0.contains(&class[..=at])
                        || (at > 0 && self.0.contains(&class[at..]) && self.styles(&class[..at])))
            })
    }
}

#[cfg(test)]
#[path = "words_tests.rs"]
mod tests;

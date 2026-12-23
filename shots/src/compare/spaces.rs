//! Spaces: the runs of spaces between a text's words. Matching compares
//! words with each run of spaces read as one (`words`), so a text whose shot
//! sets two spaces where its board sets one matches, and its wider box falls
//! within the glyph slack; this check compares the runs of each matched text
//! after the pair is made.

use super::Warning;
use super::normalize::Entry;
use drawing::element_list::{Element, Role};
use unicode_normalization::UnicodeNormalization;

/// Where a text's runs of spaces differ: the word before the first run that
/// differs, and the run's length in spaces on each side.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct Gap {
    pub(crate) after: String,
    pub(crate) board: usize,
    pub(crate) shot: usize,
}

/// The words of <entry>'s text in <list> and the run of spaces after each
/// word but the last, as the side draws them: the element's text and the
/// texts folded into it, each trimmed, with one space between two elements,
/// since the layout and no character sets the gap between two elements. A
/// run that holds a line break is none: it sets no gap on a line, and a board
/// writes a break between two paragraphs as one space.
fn words_and_runs(list: &[Element], entry: &Entry) -> (Vec<String>, Vec<Option<usize>>) {
    let text = std::iter::once(entry.index)
        .chain(entry.folded.iter().copied())
        .filter_map(|index| list[index].label.as_deref())
        .map(|label| label.nfc().collect::<String>().trim().to_string())
        .filter(|label| !label.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    let (mut words, mut runs) = (Vec::new(), Vec::new());
    let mut word = String::new();
    let (mut run, mut breaks) = (0, false);
    for character in text.chars() {
        if character.is_whitespace() {
            run += 1;
            breaks |= matches!(
                character,
                '\n' | '\r' | '\u{0B}' | '\u{0C}' | '\u{85}' | '\u{2028}' | '\u{2029}'
            );
            continue;
        }
        if run > 0 && !word.is_empty() {
            words.push(std::mem::take(&mut word));
            runs.push((!breaks).then_some(run));
        }
        (run, breaks) = (0, false);
        word.push(character);
    }
    if !word.is_empty() {
        words.push(word);
    }
    (words, runs)
}

/// The first run of spaces of the text pair <b>, <s> that differs, when the
/// two sides set the same number of words; a run that holds a line break on
/// either side is not compared.
pub(crate) fn gap(board: &[Element], shot: &[Element], b: &Entry, s: &Entry) -> Option<Gap> {
    let (words, board_runs) = words_and_runs(board, b);
    let (shot_words, shot_runs) = words_and_runs(shot, s);
    if words.len() != shot_words.len() {
        return None;
    }
    board_runs
        .iter()
        .zip(&shot_runs)
        .enumerate()
        .find_map(|(at, runs)| match runs {
            (Some(on_board), Some(in_shot)) if on_board != in_shot => Some(Gap {
                after: words[at].clone(),
                board: *on_board,
                shot: *in_shot,
            }),
            _ => None,
        })
}

/// A warning for each matched text whose runs of spaces differ.
pub(crate) fn warnings(
    board: &[Element],
    shot: &[Element],
    pairs: &[(Entry, Entry)],
) -> Vec<Warning> {
    pairs
        .iter()
        .filter(|(b, _)| b.kind == Role::Text)
        .filter_map(|(b, s)| {
            gap(board, shot, b, s).map(|gap| Warning::Spaces {
                entry: b.clone(),
                gap,
            })
        })
        .collect()
}

#[cfg(test)]
#[path = "spaces_tests.rs"]
mod tests;

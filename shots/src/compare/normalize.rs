//! Bringing a board's element list and a shot's to the same terms before they
//! are aligned: words as `shots::words` makes them, the text inside a named
//! control folded into the control's name, and elements with no words (which
//! are structure, or pictures the regions check covers) left out, and so are
//! elements with no area inside the picture. Characters that draw one glyph
//! read as one character ([`HYPHENS`]).

use super::EDGE_TOLERANCE;
use crate::shots::{Bounds, Cover, Element, Role, Size, words};

/// An element as the comparison sees it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct Entry {
    /// The element's index in the list it came from.
    pub(crate) index: usize,
    /// The indices of the elements folded into this one by [`fold_merged`]:
    /// the texts after a board field or text that the shot holds as one.
    pub(crate) folded: Vec<usize>,
    pub(crate) kind: Role,
    pub(crate) words: String,
    /// A field's text, `on` or `off`, a pop-up's choice, a slider's number;
    /// empty when none, and for every role whose value the board does not
    /// state (`Role::has_value`), whatever the list says.
    pub(crate) value: String,
    /// Static text has no enabled state of its own.
    pub(crate) enabled: Option<bool>,
    pub(crate) selected: bool,
    /// A field's keyboard focus, when its list states it; none for every
    /// other role.
    pub(crate) focused: Option<bool>,
    /// The words of a field's text selection; none when it selects none.
    pub(crate) selection: Option<String>,
}

impl Entry {
    /// The box of the element, with the boxes of what was folded into it:
    /// the shot draws all of them as one.
    pub(crate) fn bounds(&self, list: &[Element]) -> Bounds {
        Bounds::union(
            list[self.index].bounds,
            self.folded.iter().map(|i| list[*i].bounds),
        )
    }

    /// The indices of the elements that make up this entry: the element, what
    /// was folded into it, and the inner half of each selectable text among
    /// them ([`is_selectable_copy`]), which the outer half stands for.
    pub(crate) fn elements(&self, list: &[Element]) -> Vec<usize> {
        let mut own: Vec<usize> = std::iter::once(self.index)
            .chain(self.folded.iter().copied())
            .collect();
        let copies: Vec<usize> = (0..list.len())
            .filter(|&i| {
                is_selectable_copy(list, i)
                    && list[i].parent.is_some_and(|parent| own.contains(&parent))
            })
            .collect();
        own.extend(copies);
        own
    }

    pub(crate) fn key(&self) -> (Role, String) {
        (self.kind, self.words.clone())
    }
}

/// The characters that draw as a hyphen-minus (U+002D): the hyphen (U+2010)
/// and the non-breaking hyphen (U+2011), which an app writes so that a line
/// never breaks inside a word such as "16‑bit".
pub(crate) const HYPHENS: [char; 2] = ['\u{2010}', '\u{2011}'];

/// `text` as `shots::words` makes it, with each of [`HYPHENS`] read as a
/// hyphen-minus.
fn keyed(text: &str) -> String {
    words(text).replace(HYPHENS, "-")
}

/// The words an element is known by: its label, or for a field with none the
/// placeholder it shows. SwiftUI joins the texts of a combined control with
/// ", " where a board joins them with a space, so a control's label reads
/// each ", " as a space, on both sides. A text and a field keep their own
/// commas: no platform joins their words.
fn name(element: &Element) -> String {
    let label = element.label.as_deref().map(keyed).unwrap_or_default();
    let label = if matches!(element.role, Role::Text | Role::Field) {
        label
    } else {
        words(&label.replace(", ", " "))
    };
    match (&element.placeholder, label.is_empty(), element.role) {
        (Some(placeholder), true, Role::Field) => keyed(placeholder),
        _ => label,
    }
}

/// AppKit can report a parent's disabled state on a static label.
pub(crate) fn enabled_state(kind: Role, enabled: bool) -> Option<bool> {
    (kind != Role::Text).then_some(enabled)
}

/// Whether the text at `index` is the inner half of a selectable text. SwiftUI
/// shows `.textSelection(.enabled)` text to accessibility as a static text
/// that holds one static text with the same label at the same frame. The pair
/// is one text, which the outer element stands for.
pub(crate) fn is_selectable_copy(list: &[Element], index: usize) -> bool {
    let element = &list[index];
    let Some(parent) = element.parent else {
        return false;
    };
    let holder = &list[parent];
    element.role == Role::Text
        && holder.role == Role::Text
        && element.bounds == holder.bounds
        && name(element) == name(holder)
        && list.iter().filter(|e| e.parent == Some(parent)).count() == 1
}

/// Entries in tests that supply no picture.
#[cfg(test)]
pub(crate) fn entries(list: &[Element]) -> Vec<Entry> {
    entries_in(list, super::Slots::NONE.frame)
}

pub(super) fn text_indices(entries: &[Entry]) -> Vec<usize> {
    entries
        .iter()
        .filter(|entry| entry.kind == Role::Text)
        .map(|entry| entry.index)
        .collect()
}

/// The entries of `list` in reading order. A scrolled list can retain
/// unplaced controls and text whose glyphs lie past the picture's edge.
pub(super) fn entries_in(list: &[Element], size: Size) -> Vec<Entry> {
    let frame = Bounds {
        x: 0.0,
        y: 0.0,
        width: size.width,
        height: size.height,
    };
    // Whether this element or an ancestor is a visible named control.
    let mut named_control = vec![false; list.len()];
    let mut entries = Vec::new();
    for (index, element) in list.iter().enumerate() {
        let words = name(element);
        let visible = element.bounds.inside(frame).is_some();
        let inside_control = element.parent.is_some_and(|parent| named_control[parent]);
        named_control[index] =
            inside_control || (visible && element.role.is_control() && !words.is_empty());
        let structure = match element.role {
            Role::Text | Role::Image | Role::Other => words.is_empty(),
            _ => false,
        };
        if structure
            || !visible
            || (element.role == Role::Text && inside_control)
            || is_selectable_copy(list, index)
        {
            continue;
        }
        entries.push(Entry {
            index,
            folded: Vec::new(),
            kind: element.role,
            words,
            value: element
                .value
                .as_deref()
                .filter(|_| element.role.has_value())
                .map(keyed)
                .unwrap_or_default(),
            enabled: enabled_state(element.role, element.enabled),
            selected: element.selected.unwrap_or(false),
            focused: element.focused.filter(|_| element.role == Role::Field),
            selection: element
                .selection
                .as_deref()
                .filter(|_| element.role == Role::Field)
                .map(keyed),
        });
    }
    entries
}

/// The board's entries in the shot's terms, where the shot's tree merges what
/// the board keeps apart: a field named with the supporting text under it, and
/// a tile, row or title whose texts the platform reads as one text. A text or
/// field followed by a run of texts whose words, joined in order with one of
/// `joints` (the platform's `Allowances::text_joints`), are one element of
/// the same kind in the shot is that one element. A run that does not join to
/// something the shot holds, or that has another kind of element inside it,
/// is left as it is, and the comparison reports it.
///
/// A board text that its frame or a clipping ancestor cuts at its end
/// ([`cut_off`]) is the start of the platform's text, which names its whole
/// words however much of them shows: the board's reader lists none of the
/// texts that the cut hides whole. <lists>, the board's elements and the
/// shot's, give the boxes of the entries.
pub(crate) fn fold_merged(
    board: Vec<Entry>,
    shot: &[Entry],
    lists: (&[Element], &[Element]),
    joints: &[&str],
) -> Vec<Entry> {
    let board = fold_labels(board, &shot.iter().map(Entry::key).collect::<Vec<_>>());
    // The shot's entries not yet taken by a fold.
    let mut available: Vec<&Entry> = shot.iter().collect();
    let mut folded = Vec::with_capacity(board.len());
    let mut at = 0;
    while at < board.len() {
        let head = &board[at];
        let run = if matches!(head.kind, Role::Field | Role::Text) {
            board[at + 1..]
                .iter()
                .take_while(|e| e.kind == Role::Text)
                .count()
        } else {
            0
        };
        let merged = (1..=run)
            .rev()
            .find_map(|tail| {
                let parts = words_of(&board[at..=at + tail]);
                joints.iter().find_map(|joint| {
                    let key = (head.kind, parts.join(joint));
                    available
                        .iter()
                        .position(|s| s.key() == key)
                        .map(|place| (tail, place))
                })
            })
            .or_else(|| cut_off(&board[at..=at + run], &available, lists, joints));
        match merged {
            Some((tail, place)) => {
                let whole = available.swap_remove(place);
                let with: Vec<usize> = board[at + 1..=at + tail].iter().map(|e| e.index).collect();
                let mut all = head.folded.clone();
                all.extend(with);
                folded.push(Entry {
                    words: whole.words.clone(),
                    folded: all,
                    ..head.clone()
                });
                at += tail + 1;
            }
            None => {
                folded.push(head.clone());
                at += 1;
            }
        }
    }
    folded
}

/// The words of each of <entries>, in order.
fn words_of(entries: &[Entry]) -> Vec<&str> {
    entries.iter().map(|e| e.words.as_str()).collect()
}

/// How many texts after the first of <run>, a board text and the texts after
/// it, are a text that the board cuts at its end, and the place in
/// <available> of the shot's text whose words they start: the last of them is
/// cut (`Cover::Clipped`), their words joined with one of <joints> and then
/// that joint start the shot text's words, and their boxes run past the end
/// of the shot text's box by more than [`EDGE_TOLERANCE`], as the board's
/// words run on past the cut that ends the shot's box.
fn cut_off(
    run: &[Entry],
    available: &[&Entry],
    (boards, shots): (&[Element], &[Element]),
    joints: &[&str],
) -> Option<(usize, usize)> {
    let head = run.first().filter(|head| head.kind == Role::Text)?;
    (0..run.len()).rev().find_map(|tail| {
        let texts = &run[..=tail];
        if boards[texts[tail].index].cover != Cover::Clipped {
            return None;
        }
        let board_box = Bounds::union(
            head.bounds(boards),
            texts[1..].iter().map(|e| e.bounds(boards)),
        );
        joints.iter().find_map(|joint| {
            let start = words_of(texts).join(joint);
            available
                .iter()
                .position(|s| {
                    let whole = s.bounds(shots);
                    s.kind == Role::Text
                        && s.words
                            .strip_prefix(start.as_str())
                            .is_some_and(|rest| rest.starts_with(joint))
                        && board_box.x + board_box.width > whole.x + whole.width + EDGE_TOLERANCE
                })
                .map(|place| (tail, place))
        })
    })
}

/// The board's fields and toggles with the label text before each one folded
/// in, where the shot draws the label inside the control: a Compose field or
/// switch row is one element that holds its label, and the supporting text
/// that comes between the label and the control. A label text is a text
/// before a field or toggle that is named with the same words, and any texts
/// between them are its supporting text. When the shot holds the control
/// named with the label and that supporting text, they are that control; when
/// it holds the control by the label alone and no text of the label's words,
/// the label is the control's. A shot that draws the label as a text (the Mac
/// draws it beside the field) keeps the board's text as a text.
fn fold_labels(board: Vec<Entry>, available: &[(Role, String)]) -> Vec<Entry> {
    let mut out: Vec<Entry> = Vec::with_capacity(board.len());
    // The texts just before the entry being looked at, not yet written out.
    let mut texts: Vec<Entry> = Vec::new();
    for entry in board {
        if entry.kind == Role::Text {
            texts.push(entry);
            continue;
        }
        let label = matches!(entry.kind, Role::Field | Role::Toggle)
            .then(|| texts.iter().rposition(|t| t.words == entry.words))
            .flatten();
        match label {
            Some(at) => {
                out.extend(texts.drain(..at));
                out.extend(fold_label(entry, std::mem::take(&mut texts), available));
            }
            None => {
                out.append(&mut texts);
                out.push(entry);
            }
        }
    }
    out.append(&mut texts);
    out
}

/// `control`, the label text that opens `texts` and the supporting texts after
/// it, as the entries the comparison sees: the control with what the shot draws
/// inside it folded in, then the texts that stay.
fn fold_label(
    mut control: Entry,
    mut texts: Vec<Entry>,
    available: &[(Role, String)],
) -> Vec<Entry> {
    let label = texts.remove(0);
    let kind = control.kind;
    let holds = |words: &str| available.iter().any(|k| *k == (kind, words.to_string()));
    let with_support = std::iter::once(label.words.as_str())
        .chain(texts.iter().map(|t| t.words.as_str()))
        .collect::<Vec<_>>()
        .join(" ");
    if !texts.is_empty() && holds(&with_support) {
        control.words = with_support;
        control
            .folded
            .extend(std::iter::once(&label).chain(&texts).map(|t| t.index));
        return vec![control];
    }
    if available
        .iter()
        .any(|k| *k == (Role::Text, label.words.clone()))
    {
        let mut out = vec![label];
        out.extend(texts);
        out.push(control);
        return out;
    }
    control.folded.push(label.index);
    texts.push(control);
    texts
}

#[cfg(test)]
#[path = "normalize_tests.rs"]
pub(crate) mod tests;

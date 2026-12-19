use super::*;
use crate::compare::normalize::entries;
use crate::compare::normalize::tests::element;

fn text(label: &str) -> Element {
    element(Role::Text, Some(label), None)
}

/// The entry of the text at <index> of <list>, with the texts at <folded>
/// joined to its words by a space, as `fold_merged` folds them.
fn entry(list: &[Element], index: usize, folded: &[usize]) -> Entry {
    let all = entries(list);
    let mut entry = all
        .iter()
        .find(|e| e.index == index)
        .expect("an entry")
        .clone();
    for at in folded {
        let words = &all.iter().find(|e| e.index == *at).expect("an entry").words;
        entry.words = format!("{} {words}", entry.words);
    }
    entry.folded = folded.to_vec();
    entry
}

#[test]
fn a_doubled_space_in_the_shot_where_the_board_merges_two_texts_warns() {
    // android.component.album-header.with-play: the board sets "Mara Quill"
    // and "· 1992" as two texts, the shot "Mara Quill  · 1992" as one.
    let board = [text("Mara Quill"), text("· 1992")];
    let shot = [text("Mara Quill  · 1992")];
    let found = warnings(
        &board,
        &shot,
        &[(entry(&board, 0, &[1]), entry(&shot, 0, &[]))],
    );
    assert_eq!(
        found,
        [Warning::Spaces {
            entry: entry(&board, 0, &[1]),
            gap: Gap {
                after: "Quill".to_string(),
                board: 1,
                shot: 2,
            },
        }]
    );
    assert_eq!(
        found[0].sentence(),
        "“Mara Quill · 1992” has 2 spaces after “Quill” in the shot and 1 on the board"
    );
}

#[test]
fn merged_texts_whose_spaces_agree_do_not_warn() {
    let board = [text("Mara Quill"), text("· 1992")];
    let shot = [text("Mara Quill · 1992")];
    let found = warnings(
        &board,
        &shot,
        &[(entry(&board, 0, &[1]), entry(&shot, 0, &[]))],
    );
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn a_space_doubled_on_the_board_warns_too() {
    let board = [text("Low  Tide Hours")];
    let shot = [text("Low Tide Hours")];
    let found = warnings(
        &board,
        &shot,
        &[(entry(&board, 0, &[]), entry(&shot, 0, &[]))],
    );
    assert_eq!(
        found.iter().map(Warning::sentence).collect::<Vec<_>>(),
        ["“Low Tide Hours” has 1 space after “Low” in the shot and 2 on the board"]
    );
}

#[test]
fn a_paragraph_break_the_board_writes_as_a_space_does_not_warn() {
    // mac.errors.alert: the board's one text reads "cloud. dns", the shot's
    // "cloud.\n\ndns", and both draw two paragraphs.
    let board = [text(
        "Could not reach the cloud. dns error: failed to lookup address",
    )];
    let shot = [text(
        "Could not reach the cloud.\n\ndns error: failed to lookup address",
    )];
    let found = warnings(
        &board,
        &shot,
        &[(entry(&board, 0, &[]), entry(&shot, 0, &[]))],
    );
    assert!(found.is_empty(), "{found:?}");
}

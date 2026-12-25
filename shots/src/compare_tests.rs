use super::*;
use crate::compare::normalize::tests::element;
use crate::shots::Picture;
use drawing::element_list::{Role, Size};
use std::sync::LazyLock;

const FRAME: Size = Size {
    width: 1000.0,
    height: 420.0,
};

fn text(words: &str) -> Element {
    element(Role::Text, Some(words), None)
}

fn button(words: &str) -> Element {
    element(Role::Button, Some(words), None)
}

fn sentences(board: &[Element], shot: &[Element]) -> Vec<String> {
    compare(Platform::Android, board, shot, Slots::NONE, false)
        .findings
        .iter()
        .map(Finding::sentence)
        .collect()
}

#[test]
fn equal_lists_have_no_findings() {
    let list = [text("Title"), button("Set up")];
    assert!(
        compare(Platform::Android, &list, &list, Slots::NONE, false)
            .findings
            .is_empty()
    );
}

#[test]
fn a_board_element_the_shot_lacks_is_missing() {
    assert_eq!(
        sentences(&[text("Title"), button("Set up")], &[text("Title")]),
        ["Shot is missing the button “Set up”"]
    );
}

#[test]
fn a_word_with_a_non_breaking_hyphen_matches_the_boards_hyphen_minus() {
    // mac.component.release-details.resting: the app writes U+2011.
    assert!(
        sentences(
            &[text("FLAC · 44.1 kHz · 16-bit · Stereo")],
            &[text("FLAC · 44.1 kHz · 16\u{2011}bit · Stereo")]
        )
        .is_empty()
    );
}

#[test]
fn a_shot_element_the_board_lacks_is_extra() {
    assert_eq!(
        sentences(&[text("Title")], &[text("Title"), text("Beta")]),
        ["Shot has the text “Beta”, which the board does not"]
    );
}

fn dialog() -> Element {
    let mut dialog = element(Role::Other, None, None);
    dialog.native = "alertdialog".to_string();
    dialog
}

#[test]
fn a_dialog_the_shot_lists_first_is_not_out_of_order() {
    let board = [
        text("Title"),
        button("Play"),
        dialog(),
        text("Delete"),
        button("OK"),
    ]
    .into_iter()
    .enumerate()
    .map(|(i, mut e)| {
        if i > 2 {
            e.parent = Some(2);
        }
        e
    })
    .collect::<Vec<_>>();
    let shot = [text("Delete"), button("OK"), text("Title"), button("Play")];
    assert!(
        compare(Platform::Android, &board, &shot, Slots::NONE, false)
            .findings
            .is_empty()
    );
}

#[test]
fn a_dialog_read_in_another_order_inside_itself_is_out_of_order() {
    let board = [text("Title"), dialog(), text("Delete"), button("OK")]
        .into_iter()
        .enumerate()
        .map(|(i, mut e)| {
            if i > 1 {
                e.parent = Some(1);
            }
            e
        })
        .collect::<Vec<_>>();
    let shot = [button("OK"), text("Delete"), text("Title")];
    assert_eq!(
        compare(Platform::Android, &board, &shot, Slots::NONE, false)
            .findings
            .len(),
        1
    );
}

#[test]
fn a_swapped_pair_is_one_out_of_order_finding_not_two() {
    let result = compare(
        Platform::Android,
        &[text("A"), text("B"), text("C")],
        &[text("A"), text("C"), text("B")],
        Slots::NONE,
        false,
    );
    assert_eq!(result.findings.len(), 1);
    assert!(matches!(result.findings[0], Finding::OutOfOrder { .. }));
    assert_eq!(
        result.findings[0].sentence(),
        "The text “B” is in another place in the shot's reading order"
    );
}

#[test]
fn the_same_words_in_another_kind_at_the_same_place_is_a_role_difference() {
    let result = compare(
        Platform::Android,
        &[text("Title"), button("Set up"), text("End")],
        &[text("Title"), text("Set up"), text("End")],
        Slots::NONE,
        false,
    );
    assert_eq!(result.findings.len(), 1);
    assert_eq!(
        result.findings[0].sentence(),
        "“Set up” is a button on the board and a text in the shot"
    );
}

#[test]
fn the_same_words_in_another_kind_far_apart_are_missing_and_extra() {
    let result = compare(
        Platform::Android,
        &[button("Go"), text("A"), text("B"), text("C")],
        &[text("A"), text("B"), text("C"), text("Go")],
        Slots::NONE,
        false,
    );
    let kinds: Vec<_> = result.findings.iter().map(Finding::sentence).collect();
    assert_eq!(
        kinds,
        [
            "Shot is missing the button “Go”",
            "Shot has the text “Go”, which the board does not"
        ]
    );
}

#[test]
fn a_matched_pair_whose_state_differs_says_which_part() {
    let mut on = element(Role::Toggle, Some("Sync"), None);
    on.value = Some("on".to_string());
    let mut off = on.clone();
    off.value = Some("off".to_string());
    assert_eq!(
        sentences(&[on.clone()], &[off]),
        ["The toggle “Sync” has the value “on” on the board and “off” in the shot"]
    );

    let mut disabled = button("Go");
    disabled.enabled = false;
    assert_eq!(
        sentences(&[button("Go")], &[disabled]),
        ["The button “Go” is enabled on the board and disabled in the shot"]
    );

    let mut selected = element(Role::Tab, Some("Library"), None);
    selected.selected = Some(true);
    assert_eq!(
        sentences(&[selected], &[element(Role::Tab, Some("Library"), None)]),
        ["The tab “Library” is selected on the board and not selected in the shot"]
    );
}

/// The findings of a Mac shot against a board that states its fields' text
/// selections or not, as `states_selection` says.
fn mac_sentences(board: &[Element], shot: &[Element], states_selection: bool) -> Vec<String> {
    compare(Platform::Mac, board, shot, Slots::NONE, states_selection)
        .findings
        .iter()
        .map(Finding::sentence)
        .collect()
}

/// A field with the focus state `focused` and the selection `selection`.
fn focus_field(words: &str, focused: Option<bool>, selection: Option<&str>) -> Element {
    let mut field = field(words);
    field.focused = focused;
    field.selection = selection.map(str::to_string);
    field
}

#[test]
fn a_field_with_the_focus_on_one_side_alone_differs_in_its_focus() {
    // mac.component.s3-key-fields.empty: the board draws the focus on
    // "Secret access key" and the shot's "Access key ID" has it.
    let board = [
        focus_field("Access key ID", Some(false), None),
        focus_field("Secret access key", Some(true), None),
    ];
    let shot = [
        focus_field("Access key ID", Some(true), None),
        focus_field("Secret access key", Some(false), None),
    ];
    assert_eq!(
        mac_sentences(&board, &shot, false),
        [
            "The field “Access key ID” is not focused on the board and focused in the shot",
            "The field “Secret access key” is focused on the board and not focused in the shot"
        ]
    );
}

#[test]
fn a_field_whose_text_the_shot_selects_and_the_board_does_not_differs_in_its_selection() {
    // mac.settings.invite.dropbox: the shot selects all of the address in
    // the focused field; the board draws no selection.
    let board = [focus_field("Email", Some(true), None)];
    let shot = [focus_field("Email", Some(true), Some("dan@example.com"))];
    assert_eq!(
        mac_sentences(&board, &shot, true),
        ["The field “Email” has no text selected on the board and “dan@example.com” in the shot"]
    );
    assert!(mac_sentences(&shot, &shot, true).is_empty());
}

#[test]
fn a_board_that_marks_no_focus_compares_no_focus_or_selection() {
    let board = [focus_field("Email", None, None)];
    let shot = [focus_field("Email", Some(true), Some("dan@example.com"))];
    assert!(mac_sentences(&board, &shot, false).is_empty());
}

#[test]
fn a_board_that_states_no_selection_compares_none_of_its_focused_fields() {
    // A board whose field Chrome focuses, or whose app marks the focus and
    // no selection, never read the field's selection.
    let board = [focus_field("Email", Some(true), None)];
    let shot = [focus_field("Email", Some(true), Some("dan@example.com"))];
    assert!(mac_sentences(&board, &shot, false).is_empty());
}

#[test]
fn enablement_differences_report_the_button_and_keep_static_text_matched() {
    let board = [text("Reading file"), button("Save")];
    let mut shot = board.clone();
    shot[0].enabled = false;
    shot[1].enabled = false;

    let comparison = compare(Platform::Android, &board, &shot, Slots::NONE, false);
    assert_eq!(comparison.pairs.len(), 2);
    let findings: Vec<_> = comparison.findings.iter().map(Finding::sentence).collect();
    assert_eq!(
        findings,
        ["The button “Save” is enabled on the board and disabled in the shot"]
    );
}

#[test]
fn a_field_with_no_text_on_one_side_and_an_empty_string_on_the_other_agrees() {
    let mut empty = element(Role::Field, Some("Name"), None);
    empty.value = Some(String::new());
    let absent = element(Role::Field, Some("Name"), None);
    assert!(
        compare(Platform::Android, &[empty], &[absent], Slots::NONE, false)
            .findings
            .is_empty()
    );
}

#[test]
fn findings_come_in_reading_order() {
    let result = compare(
        Platform::Android,
        &[text("A"), button("B"), text("C"), button("D")],
        &[text("A"), text("C"), button("D"), text("E")],
        Slots::NONE,
        false,
    );
    let sentences: Vec<_> = result.findings.iter().map(Finding::sentence).collect();
    assert_eq!(
        sentences,
        [
            "Shot is missing the button “B”",
            "Shot has the text “E”, which the board does not"
        ]
    );
}

#[test]
fn an_element_with_no_words_is_described_as_unlabelled() {
    let toggle = element(Role::Toggle, None, None);
    assert_eq!(
        sentences(&[toggle], &[]),
        ["Shot is missing the unlabelled toggle"]
    );
}

/// A picture <width> by <height> points, one pixel to the point, in which each
/// of <elements> draws its box.
fn drawn(elements: &[Element], width: f64, height: f64) -> Picture {
    let boxes: Vec<_> = elements
        .iter()
        .map(|e| (e.bounds, ink::tests::WHITE))
        .collect();
    ink::tests::painted(width, height, 1.0, &boxes)
}

/// The warnings of the lists <board> and <shot>, each element drawing its
/// box on a picture <width> by <height> points.
fn drawn_warnings(
    platform: Platform,
    board: &[Element],
    shot: &[Element],
    width: f64,
    height: f64,
) -> Vec<String> {
    let (board_picture, shot_picture) = (drawn(board, width, height), drawn(shot, width, height));
    let board = Side {
        elements: board,
        picture: &board_picture,
        scale: 1.0,
        unshot: &[],
        animated: &[],
        pictures: &[],
        slots: &[],
    };
    let shot = Side {
        elements: shot,
        picture: &shot_picture,
        scale: 1.0,
        unshot: &[],
        animated: &[],
        pictures: &[],
        slots: &[],
    };
    let found = compare_sides(platform, &board, &shot, false);
    warnings(platform, &board, &shot, None, &[], &found)
        .differences
        .iter()
        .map(Warning::sentence)
        .collect()
}

/// The sentences of the warnings of four buttons in a column, each drawing
/// its box, whose shot moves button <i> by <moves>(<i>).
fn moved_buttons(moves: impl Fn(usize) -> (f64, f64)) -> Vec<String> {
    let board: Vec<Element> = (0..4)
        .map(|i| {
            let mut e = button(&format!("Button {i}"));
            e.bounds = drawing::element_list::Bounds {
                x: 10.0,
                y: 10.0 + 40.0 * f64::from(i),
                width: 80.0,
                height: 30.0,
            };
            e
        })
        .collect();
    let shot: Vec<Element> = board
        .iter()
        .enumerate()
        .map(|(i, e)| {
            let mut e = e.clone();
            let (dx, dy) = moves(i);
            e.bounds.x += dx;
            e.bounds.y += dy;
            e
        })
        .collect();
    drawn_warnings(Platform::Mac, &board, &shot, 120.0, 200.0)
}

#[test]
fn the_elements_that_moved_are_named_and_the_one_that_stayed_is_not() {
    // Three of the four buttons move 8 pt down: they outnumber the one that
    // stays, which is still where the board draws it.
    assert_eq!(
        moved_buttons(|i| if i == 0 { (0.0, 0.0) } else { (0.0, 8.0) }),
        [
            "“Button 1” moved 8 pt down in the shot",
            "“Button 2” moved 8 pt down in the shot",
            "“Button 3” moved 8 pt down in the shot",
        ]
    );
}

#[test]
fn elements_that_all_moved_are_each_named_with_their_move() {
    assert_eq!(
        moved_buttons(|_| (5.0, 1.0)),
        (0..4)
            .map(|i| format!("“Button {i}” moved 5 pt right in the shot"))
            .collect::<Vec<_>>()
    );
}

#[test]
fn a_move_within_the_tolerance_is_not_reported() {
    let mut board = button("Go");
    board.bounds = drawing::element_list::Bounds {
        x: 10.0,
        y: 10.0,
        width: 80.0,
        height: 30.0,
    };
    let mut shot = board.clone();
    // One pixel to the point: a move of whole pixels within the tolerance.
    shot.bounds.x += 1.0;
    assert!(drawn_warnings(Platform::Mac, &[board], &[shot], 120.0, 60.0).is_empty());
}

fn field(words: &str) -> Element {
    element(Role::Field, Some(words), None)
}

#[test]
fn a_field_named_with_the_text_under_it_is_the_board_field_and_that_text() {
    let board = [
        text("Title"),
        field("Name"),
        text("Everyone sees this."),
        button("Save"),
    ];
    let shot = [
        text("Title"),
        field("Name Everyone sees this."),
        button("Save"),
    ];
    assert!(
        compare(Platform::Android, &board, &shot, Slots::NONE, false)
            .findings
            .is_empty()
    );
}

#[test]
fn the_label_text_above_a_field_is_the_field_when_the_shot_draws_it_inside() {
    let board = [
        text("Title"),
        text("Name"),
        field("Name"),
        text("Everyone sees this."),
        button("Save"),
    ];
    let shot = [
        text("Title"),
        field("Name Everyone sees this."),
        button("Save"),
    ];
    assert!(
        compare(Platform::Android, &board, &shot, Slots::NONE, false)
            .findings
            .is_empty()
    );
}

#[test]
fn the_label_text_above_a_field_stays_a_text_when_the_shot_draws_it_beside() {
    let board = [text("Name"), field("Name")];
    let shot = [text("Name"), field("Name")];
    let found = compare(Platform::Android, &board, &shot, Slots::NONE, false);
    assert!(found.findings.is_empty());
    assert_eq!(found.pairs.len(), 2);
}

fn toggle(words: &str) -> Element {
    element(Role::Toggle, Some(words), None)
}

#[test]
fn a_label_and_its_supporting_text_before_a_toggle_are_the_toggle_the_shot_words_as_one() {
    let board = [
        text("Restore"),
        text("Restores the last session."),
        toggle("Restore"),
    ];
    let shot = [toggle("Restore Restores the last session.")];
    assert!(
        compare(Platform::Android, &board, &shot, Slots::NONE, false)
            .findings
            .is_empty()
    );
}

#[test]
fn a_label_before_a_toggle_is_the_toggle_when_the_shot_has_no_text_of_it() {
    assert!(
        compare(
            Platform::Android,
            &[text("Pause"), toggle("Pause")],
            &[toggle("Pause")],
            Slots::NONE,
            false
        )
        .findings
        .is_empty()
    );
}

#[test]
fn a_text_that_names_no_field_after_it_is_not_a_label() {
    let board = [text("Name"), button("Go"), field("Name")];
    let shot = [button("Go"), field("Name")];
    assert_eq!(
        sentences(&board, &shot),
        ["Shot is missing the text “Name”"]
    );
}

#[test]
fn a_field_name_that_adds_other_words_is_not_folded() {
    let board = [field("Name"), text("Everyone sees this.")];
    let shot = [field("Name Someone sees this.")];
    assert_eq!(
        sentences(&board, &shot),
        [
            "Shot is missing the field “Name”",
            "Shot is missing the text “Everyone sees this.”",
            "Shot has the field “Name Someone sees this.”, which the board does not"
        ]
    );
}

#[test]
fn the_text_under_a_field_is_not_folded_across_another_element() {
    let board = [field("Name"), button("Go"), text("Everyone sees this.")];
    let shot = [field("Name Everyone sees this."), button("Go")];
    assert!(
        !compare(Platform::Android, &board, &shot, Slots::NONE, false)
            .findings
            .is_empty()
    );
}

#[test]
fn a_run_of_texts_the_shot_merges_in_order_is_that_one_text() {
    let board = [text("Title"), text("Artist"), text("3:41"), button("Play")];
    let shot = [text("Title Artist 3:41"), button("Play")];
    assert!(
        compare(Platform::Android, &board, &shot, Slots::NONE, false)
            .findings
            .is_empty()
    );
}

#[test]
fn a_run_of_texts_swiftui_combines_with_commas_is_that_one_text() {
    let board = [text("Storage"), text("On this iPhone")];
    let shot = [text("Storage, On this iPhone")];
    assert!(
        compare(Platform::Ios, &board, &shot, Slots::NONE, false)
            .findings
            .is_empty()
    );
    assert!(
        !compare(Platform::Android, &board, &shot, Slots::NONE, false)
            .findings
            .is_empty()
    );
}

#[test]
fn texts_the_shot_merges_in_another_order_are_not_folded() {
    let board = [text("Title"), text("Artist")];
    let shot = [text("Artist Title")];
    assert_eq!(
        compare(Platform::Android, &board, &shot, Slots::NONE, false)
            .findings
            .len(),
        3
    );
}

#[test]
fn texts_are_not_folded_across_another_element() {
    let board = [text("Title"), button("Play"), text("Artist")];
    let shot = [text("Title Artist"), button("Play")];
    assert!(
        !compare(Platform::Android, &board, &shot, Slots::NONE, false)
            .findings
            .is_empty()
    );
}

#[test]
fn a_merged_text_is_not_matched_where_the_shot_keeps_the_texts_apart() {
    let board = [text("Title"), text("Artist")];
    let shot = [text("Title"), text("Artist")];
    let result = compare(Platform::Android, &board, &shot, Slots::NONE, false);
    assert!(result.findings.is_empty());
    assert_eq!(result.pairs.len(), 2);
}

/// A board text that its cell cuts at its end, with the box of each part the
/// board lists.
fn cut(words: &[(&str, f64, f64)]) -> Vec<Element> {
    let mut texts: Vec<Element> = words
        .iter()
        .map(|(w, x, width)| boxed(text(w), *x, 0.0, *width, 16.0))
        .collect();
    if let Some(last) = texts.last_mut() {
        last.cover = drawing::element_list::Cover::Clipped;
    }
    texts
}

#[test]
fn a_text_the_board_cuts_at_its_end_is_the_shots_whole_text() {
    // mac.import.identify.records-differ: the notes cell lists the runs that
    // show, and the Mac names its one cut text by its whole words.
    let board = cut(&[("first pressing", 0.0, 79.0), ("MusicBrainz", 79.0, 77.0)]);
    let shot = [boxed(
        text("first pressing MusicBrainz / club edition Discogs"),
        0.0,
        0.0,
        82.0,
        16.0,
    )];
    let result = compare(Platform::Mac, &board, &shot, Slots::NONE, false);
    assert!(result.findings.is_empty(), "{:?}", result.findings);
    assert_eq!(result.pairs.len(), 1);
}

#[test]
fn a_cut_text_whose_words_shown_differ_is_not_the_shots_text() {
    let board = cut(&[("second pressing", 0.0, 156.0)]);
    let shot = [boxed(
        text("first pressing MusicBrainz"),
        0.0,
        0.0,
        82.0,
        16.0,
    )];
    assert_eq!(
        sentences(&board, &shot),
        [
            "Shot is missing the text “second pressing”",
            "Shot has the text “first pressing MusicBrainz”, which the board does not"
        ]
    );
}

#[test]
fn a_cut_text_that_ends_inside_a_word_of_the_shots_is_not_that_text() {
    let board = cut(&[("first press", 0.0, 120.0)]);
    let shot = [boxed(text("first pressing"), 0.0, 0.0, 82.0, 16.0)];
    assert_eq!(sentences(&board, &shot).len(), 2);
}

#[test]
fn a_text_that_ends_before_the_end_of_the_shots_box_is_not_cut_at_its_end() {
    // A scroll view's edge cuts the text's lines, and the shot's longer text
    // shows words the board's does not.
    let board = cut(&[("Harbor", 0.0, 50.0)]);
    let shot = [boxed(text("Harbor Records"), 0.0, 0.0, 95.0, 16.0)];
    assert_eq!(sentences(&board, &shot).len(), 2);
}

#[test]
fn a_text_the_board_does_not_cut_is_not_the_start_of_a_longer_text() {
    let board = [boxed(text("first pressing"), 0.0, 0.0, 156.0, 16.0)];
    let shot = [boxed(
        text("first pressing MusicBrainz"),
        0.0,
        0.0,
        82.0,
        16.0,
    )];
    assert_eq!(sentences(&board, &shot).len(), 2);
}

fn boxed(mut element: Element, x: f64, y: f64, width: f64, height: f64) -> Element {
    element.bounds = drawing::element_list::Bounds {
        x,
        y,
        width,
        height,
    };
    element
}

#[test]
fn what_either_side_draws_inside_a_preview_slot_is_left_out() {
    let slot = drawing::element_list::Bounds {
        x: 10.0,
        y: 100.0,
        width: 200.0,
        height: 80.0,
    };
    let board = [
        boxed(text("Container"), 10.0, 10.0, 80.0, 20.0),
        boxed(text("The section's content"), 20.0, 110.0, 120.0, 20.0),
        boxed(button("Done"), 10.0, 200.0, 60.0, 30.0),
    ];
    // The shot's frame sits 4 points down; its real content fills the slot.
    let shot = [
        boxed(text("Container"), 10.0, 14.0, 80.0, 20.0),
        boxed(button("Open"), 20.0, 114.0, 50.0, 30.0),
        boxed(text("Albums"), 20.0, 150.0, 50.0, 20.0),
        boxed(button("Done"), 10.0, 204.0, 60.0, 30.0),
    ];
    assert_eq!(
        compare(Platform::Android, &board, &shot, Slots::NONE, false)
            .findings
            .len(),
        3
    );
    let found = compare(
        Platform::Android,
        &board,
        &shot,
        Slots::new(&[slot], FRAME),
        false,
    );
    assert!(found.findings.is_empty(), "{:?}", found.findings);
    assert_eq!(found.pairs.len(), 2);
}

#[test]
fn a_difference_outside_a_preview_slot_is_still_found() {
    let slot = drawing::element_list::Bounds {
        x: 10.0,
        y: 100.0,
        width: 200.0,
        height: 80.0,
    };
    let board = [
        boxed(text("Container"), 10.0, 10.0, 80.0, 20.0),
        boxed(text("Stand-in"), 20.0, 110.0, 60.0, 20.0),
    ];
    let shot = [boxed(text("Other"), 10.0, 10.0, 80.0, 20.0)];
    let found = compare(
        Platform::Android,
        &board,
        &shot,
        Slots::new(&[slot], FRAME),
        false,
    );
    assert_eq!(found.findings.len(), 2);
}

#[test]
fn slots_wholly_past_the_frame_give_no_warning() {
    let below = |top| [at(0.0, top, 100.0, 40.0)];
    let (board, shot) = (below(900.0), below(902.0));
    let paired = Slots::new(&board, FRAME).paired_with(Slots::new(&shot, FRAME));
    assert_eq!(paired.warnings().count(), 0);
}

#[test]
fn a_shot_element_that_runs_past_a_preview_slot_is_left_out() {
    // The slot reaches the frame's bottom edge; the real pane scrolls on
    // below it, and a button straddles the slot's top edge.
    let slot = drawing::element_list::Bounds {
        x: 100.0,
        y: 50.0,
        width: 300.0,
        height: 370.0,
    };
    let board = [boxed(text("Container"), 10.0, 10.0, 80.0, 20.0)];
    let shot = [
        boxed(text("Container"), 10.0, 10.0, 80.0, 20.0),
        boxed(button("Reveal"), 120.0, 44.0, 40.0, 20.0),
        boxed(text("Track"), 120.0, 900.0, 40.0, 20.0),
    ];
    let (board_picture, shot_picture) = (blank(420.0, 420.0), blank(420.0, 920.0));
    let board = Side {
        elements: &board,
        picture: &board_picture,
        scale: 2.0,
        unshot: &[],
        animated: &[],
        pictures: &[],
        slots: &[],
    };
    let shot = Side {
        elements: &shot,
        picture: &shot_picture,
        scale: 2.0,
        unshot: &[],
        animated: &[],
        pictures: &[],
        slots: &[],
    };
    let without_slot = compare_sides(Platform::Android, &board, &shot, false);
    assert_eq!(
        without_slot
            .findings
            .iter()
            .map(Finding::sentence)
            .collect::<Vec<_>>(),
        [
            "Shot has the button “Reveal”, which the board does not",
            "Shot has the text “Track”, which the board does not",
        ],
    );
    let covered = Slots::new(&[slot], board.size()).covered();
    let [board, shot] = [board, shot].map(|side| Side {
        slots: &covered,
        ..side
    });
    let found = compare_sides(Platform::Android, &board, &shot, false);
    assert!(found.findings.is_empty(), "{:?}", found.findings);
}

#[test]
fn a_value_of_a_role_whose_value_the_board_never_states_is_no_finding() {
    let mut with_value = button("Go");
    with_value.value = Some("0.5".to_string());
    assert!(sentences(&[button("Go")], &[with_value]).is_empty());
}

fn child_of_dialog(mut e: Element) -> Element {
    e.parent = Some(1);
    e
}

fn sheet() -> Element {
    let mut sheet = element(Role::Other, Some("Discard the join?"), None);
    sheet.native = "Sheet".to_string();
    sheet
}

#[test]
fn an_ios_confirmation_sheet_has_no_cancel_for_the_boards_cancel() {
    let mut named = dialog();
    named.label = Some("Discard the join?".to_string());
    let board = [
        text("Home"),
        named,
        child_of_dialog(button("Discard")),
        child_of_dialog(button("Cancel")),
    ];
    let shot = [text("Home"), sheet(), button("Discard")];
    let found = |platform| {
        compare(platform, &board, &shot, Slots::NONE, false)
            .findings
            .iter()
            .map(Finding::sentence)
            .collect::<Vec<_>>()
    };
    assert!(
        found(Platform::Ios).is_empty(),
        "{:?}",
        found(Platform::Ios)
    );
    assert_eq!(
        found(Platform::Mac),
        ["Shot is missing the button “Cancel”"]
    );
}

#[test]
fn an_ios_alert_that_lists_its_cancel_is_compared_with_it() {
    let mut board = [dialog(), button("Remove"), button("Cancel")];
    board[1].parent = Some(0);
    board[2].parent = Some(0);
    let shot = [button("Remove")];
    assert_eq!(
        compare(Platform::Ios, &board, &shot, Slots::NONE, false)
            .findings
            .iter()
            .map(Finding::sentence)
            .collect::<Vec<_>>(),
        ["Shot is missing the button “Cancel”"]
    );
}

#[test]
fn a_drawing_that_moves_in_a_box_that_stays_is_changed_since_the_base() {
    // A clock right-aligned in its box in the shot and left-aligned in the
    // before run's shot: the box stays, and what it draws moves 3.5 pt.
    let mut clock = button("1:42");
    clock.bounds = ink::tests::at(5.0, 5.0, 40.0, 20.0);
    let board = [clock];
    let pairs = compare(Platform::Android, &board, &board, Slots::NONE, false).pairs;
    let drawn_at = |x: f64| {
        ink::tests::painted(
            60.0,
            30.0,
            2.0,
            &[(ink::tests::at(x, 9.0, 20.0, 12.0), ink::tests::WHITE)],
        )
    };
    let (now, base) = (drawn_at(9.5), drawn_at(6.0));
    let matched = |picture| Matched {
        materials: &[],
        side: Side {
            elements: &board,
            picture,
            scale: 2.0,
            unshot: &[],
            animated: &[],
            pictures: &[],
            slots: &[],
        },
        pairs: pairs.clone(),
        clips: &[],
    };
    let entry = &pairs[0].0;
    assert!(!unchanged(
        Platform::Android,
        entry,
        &matched(&now),
        &matched(&base)
    ));
    assert!(unchanged(
        Platform::Android,
        entry,
        &matched(&now),
        &matched(&now)
    ));
}

/// An element of <role> with <words> at (<x>, <y>), <width> by <height>, under
/// <parent>, as the Chrome role or the Compose node <native>.
fn placed(
    role: Role,
    words: Option<&str>,
    parent: Option<usize>,
    native: &str,
    (x, y, width, height): (f64, f64, f64, f64),
) -> Element {
    let mut e = element(role, words, parent);
    e.native = native.to_string();
    e.bounds = drawing::element_list::Bounds {
        x,
        y,
        width,
        height,
    };
    e
}

/// The board of android.album.release-sheet: the release sheet (0, 708,
/// 412 x 208), a window the board lists first, over the album page and its
/// six tracks.
fn release_sheet_board() -> Vec<Element> {
    use Role::{Button, Other, Text};
    vec![
        placed(
            Other,
            Some("Release"),
            None,
            "dialog",
            (0.0, 708.0, 412.0, 208.0),
        ),
        placed(
            Text,
            Some("Release"),
            Some(0),
            "StaticText",
            (24.0, 757.0, 77.2, 26.0),
        ),
        placed(Other, None, Some(0), "menuitem", (8.0, 796.0, 396.0, 48.0)),
        placed(
            Text,
            Some("CD"),
            Some(2),
            "StaticText",
            (20.0, 811.5, 18.3, 16.5),
        ),
        placed(Other, None, None, "main", (0.0, 64.0, 412.0, 771.5)),
        placed(
            Button,
            Some("CD"),
            Some(4),
            "button",
            (231.4, 374.0, 62.3, 32.0),
        ),
        placed(
            Text,
            Some("6"),
            Some(4),
            "StaticText",
            (16.0, 781.5, 7.9, 16.5),
        ),
        placed(
            Text,
            Some("Margins"),
            Some(4),
            "StaticText",
            (56.0, 780.5, 58.4, 19.0),
        ),
    ]
}

/// The shot of android.album.release-sheet: the sheet's tree first, then the
/// page's, whose seventh track ("7", "Weather Report Card", "4:36", y 829 to
/// 848) lies under the sheet.
fn release_sheet_shot() -> Vec<Element> {
    use Role::{Button, Other, Text};
    vec![
        placed(Other, None, None, "Node", (0.0, 0.0, 412.0, 916.0)),
        placed(
            Other,
            Some("Release"),
            Some(0),
            "Node",
            (0.0, 708.0, 412.0, 208.0),
        ),
        placed(
            Text,
            Some("Release"),
            Some(1),
            "Text",
            (24.0, 757.1, 77.5, 25.8),
        ),
        placed(
            Text,
            Some("Release"),
            Some(1),
            "Text",
            (20.0, 811.5, 50.0, 16.4),
        ),
        placed(Other, None, None, "Node", (0.0, 0.0, 412.0, 916.0)),
        placed(
            Button,
            Some("Release"),
            Some(4),
            "Button",
            (217.5, 370.0, 94.0, 32.0),
        ),
        placed(Text, Some("6"), Some(4), "Text", (16.0, 773.5, 40.0, 16.4)),
        placed(
            Text,
            Some("Margins"),
            Some(4),
            "Text",
            (56.0, 772.7, 58.5, 18.8),
        ),
        placed(Text, Some("7"), Some(4), "Text", (16.0, 829.5, 40.0, 16.4)),
        placed(
            Text,
            Some("Weather Report Card"),
            Some(4),
            "Text",
            (56.0, 828.7, 149.5, 18.8),
        ),
        placed(
            Text,
            Some("4:36"),
            Some(4),
            "Text",
            (372.5, 830.9, 23.5, 14.1),
        ),
    ]
}

#[test]
fn a_shot_element_under_a_sheet_the_board_lists_is_not_extra() {
    // android.album.release-sheet: the sheet hides the shot's seventh track,
    // and the "CD" the shot draws as "Release" still differs, in the sheet and
    // on the page.
    assert_eq!(
        sentences(&release_sheet_board(), &release_sheet_shot()),
        [
            "Shot is missing the button “CD”",
            "Shot is missing the text “CD”",
            "Shot has the text “Release”, which the board does not",
            "Shot has the button “Release”, which the board does not",
        ]
    );
}

#[test]
fn a_board_element_under_a_sheet_the_board_lists_is_not_missing() {
    // The board's sixth track, whose middle the sheet's box holds, is hidden;
    // the shot draws no track there.
    let board = release_sheet_board();
    let mut shot = release_sheet_shot();
    shot.truncate(6);
    assert_eq!(
        sentences(&board, &shot),
        [
            "Shot is missing the button “CD”",
            "Shot is missing the text “CD”",
            "Shot has the text “Release”, which the board does not",
            "Shot has the button “Release”, which the board does not",
        ]
    );
}

#[test]
fn a_board_text_under_a_mac_sheet_the_shot_does_not_list_is_not_missing() {
    // mac.album.edit: the edit sheet hides the album page's track rows, which
    // the board lists and the shot's page, laid out 0 pt wide under the
    // sheet, does not.
    use Role::{Other, Text};
    let board = [
        placed(
            Text,
            Some("2"),
            None,
            "StaticText",
            (434.5, 692.75, 7.3, 14.0),
        ),
        placed(
            Text,
            Some("Margins"),
            None,
            "StaticText",
            (454.0, 692.0, 49.5, 16.0),
        ),
        placed(
            Text,
            Some("3:58"),
            None,
            "StaticText",
            (680.5, 692.75, 25.3, 14.0),
        ),
        placed(Other, None, None, "dialog", (50.0, 50.0, 1100.0, 1000.0)),
        placed(
            Text,
            Some("Edit release"),
            Some(3),
            "StaticText",
            (66.0, 63.75, 83.8, 19.0),
        ),
    ];
    let shot = [
        placed(Other, None, None, "AXWindow", (0.0, 0.0, 1200.0, 1100.0)),
        placed(Other, None, Some(0), "AXGroup", (420.0, 640.0, 0.0, 160.0)),
        placed(
            Other,
            None,
            Some(0),
            "AXSheet",
            (50.0, 50.0, 1100.0, 1000.0),
        ),
        placed(
            Text,
            Some("Edit release"),
            Some(2),
            "AXStaticText",
            (66.0, 64.0, 84.0, 19.0),
        ),
    ];
    let sentences: Vec<String> = compare(Platform::Mac, &board, &shot, Slots::NONE, false)
        .findings
        .iter()
        .map(Finding::sentence)
        .collect();
    assert!(sentences.is_empty(), "{sentences:?}");
}

#[test]
fn a_shot_element_under_a_menu_the_shot_lists_inside_the_page_is_not_extra() {
    // android.component.source-field.each-source-answered: the board's menu
    // (91.8, 24, 272.2 x 178), listed first, is a window over the bio; the
    // shot lists the menu after the bio, inside the page's one tree, and both
    // bios lie under it. The reading order of "Bio" and "Source" still differs.
    use Role::{Button, Other, Text};
    let bio = "Juno Vale is a singer and pianist who writes slow, close songs";
    let items = [
        (
            "✓ Wikipedia",
            "Juno Vale is a singer and pianist from Bergen.",
        ),
        ("Discogs", "Singer and pianist from Bergen."),
        ("MusicBrainz", "No bio"),
    ];
    let mut board = vec![placed(
        Other,
        None,
        None,
        "menu",
        (91.8, 24.0, 272.2, 178.0),
    )];
    let mut shot = vec![
        placed(Other, None, None, "Node", (0.0, 0.0, 412.0, 280.0)),
        placed(Text, Some("Bio"), Some(0), "Text", (16.0, 0.9, 17.5, 14.1)),
        placed(
            Button,
            Some("Source"),
            Some(0),
            "Button",
            (328.0, 0.0, 68.0, 16.0),
        ),
        placed(Text, Some(bio), Some(0), "Text", (16.0, 25.5, 380.0, 36.4)),
        placed(Other, None, Some(0), "Node", (96.0, 22.0, 300.0, 178.0)),
    ];
    for (row, (name, said)) in items.into_iter().enumerate() {
        let y = 56.0 * row as f64;
        let item = board.len();
        board.push(placed(
            Other,
            None,
            Some(0),
            "menuitem",
            (97.8, 30.0 + y, 260.2, 54.0),
        ));
        board.push(placed(
            Text,
            Some(name),
            Some(item),
            "StaticText",
            (105.8, 38.5 + y, 88.2, 19.0),
        ));
        board.push(placed(
            Text,
            Some(said),
            Some(item),
            "StaticText",
            (105.8, 63.0 + y, 244.2, 14.0),
        ));
        let item = shot.len();
        shot.push(placed(
            Other,
            None,
            Some(4),
            "Node",
            (102.0, 28.0 + y, 288.0, 54.0),
        ));
        shot.push(placed(
            Text,
            Some(name),
            Some(item),
            "Text",
            (110.0, 37.2 + y, 87.5, 18.8),
        ));
        shot.push(placed(
            Text,
            Some(said),
            Some(item),
            "Text",
            (110.0, 60.9 + y, 244.5, 14.1),
        ));
    }
    board.push(placed(
        Text,
        Some("Bio"),
        None,
        "StaticText",
        (0.0, 1.0, 17.2, 14.0),
    ));
    board.push(placed(
        Button,
        Some("Source"),
        None,
        "button",
        (296.1, 0.0, 67.9, 16.0),
    ));
    board.push(placed(
        Text,
        Some(bio),
        None,
        "StaticText",
        (0.0, 24.0, 357.2, 30.0),
    ));
    assert_eq!(
        sentences(&board, &shot),
        [
            "The text “Bio” is in another place in the shot's reading order",
            "The button “Source” is in another place in the shot's reading order",
        ]
    );
}

/// A side of a blank picture <width> by <height> pt at 2 pixels a point.
fn blank(width: f64, height: f64) -> Picture {
    Picture {
        width: (width * 2.0) as u32,
        height: (height * 2.0) as u32,
        pixels: vec![0; (width * 2.0 * height * 2.0 * 4.0) as usize],
    }
}

fn size_sentence(board: (f64, f64), shot: (f64, f64)) -> Option<String> {
    let (board, shot) = (blank(board.0, board.1), blank(shot.0, shot.1));
    let side = |picture| Side {
        elements: &[],
        picture,
        scale: 2.0,
        unshot: &[],
        animated: &[],
        pictures: &[],
        slots: &[],
    };
    picture_size(&side(&board), &side(&shot)).map(|warning| warning.sentence())
}

#[test]
fn a_shot_taller_than_its_board_warns_with_the_difference() {
    // mac.component.table.selected: the shot 842 by 150, the board 842 by 120.
    assert_eq!(
        size_sentence((842.0, 120.0), (842.0, 150.0)).as_deref(),
        Some("The shot's picture is 30 pt taller than the board's")
    );
    // mac.component.storage-footer.queues-held: 40 pt tall against 33.
    assert_eq!(
        size_sentence((300.0, 33.0), (300.0, 40.0)).as_deref(),
        Some("The shot's picture is 7 pt taller than the board's")
    );
}

#[test]
fn a_shot_narrower_and_taller_than_its_board_names_both() {
    // mac.component.table.beside-the-inspector: the shot 560 by 150, the
    // board 842 by 120.
    assert_eq!(
        size_sentence((842.0, 120.0), (560.0, 150.0)).as_deref(),
        Some("The shot's picture is 282 pt narrower and 30 pt taller than the board's")
    );
}

#[test]
fn sizes_that_differ_by_rounding_do_not_warn() {
    // The album-tile scenes differ by 0.34 pt.
    assert_eq!(size_sentence((160.0, 200.0), (160.5, 200.0)), None);
}

static MENU: LazyLock<Element> =
    LazyLock::new(|| placed(Role::Other, None, None, "menu", (8.0, 8.0, 80.0, 64.0)));
static MENU_BOARD: LazyLock<Picture> = LazyLock::new(|| menu_picture(&[]));

fn menu_picture(changes: &[(Bounds, Rgb)]) -> Picture {
    use ink::tests::{at, painted};
    let shapes = [
        (MENU.bounds, [41, 41, 49]),
        (at(8.0, 8.0, 80.0, 1.0), [83, 80, 88]),
        (at(8.0, 71.0, 80.0, 1.0), [79, 79, 85]),
    ];
    painted(96.0, 80.0, 2.0, &[&shapes[..], changes].concat())
}

fn menu_warnings(platform: Platform, changes: &[(Bounds, Rgb)], unshot: &[Bounds]) -> Vec<Warning> {
    menu_warnings_with_materials(platform, &MENU_BOARD, changes, unshot, &[]).differences
}

/// The board marks the menu. The app draws the glass itself, so UIKit
/// supplies no system menu frame. Both pictures have a one-point rim.
fn menu_warnings_with_materials(
    platform: Platform,
    board_picture: &Picture,
    shot_changes: &[(Bounds, Rgb)],
    unshot: &[Bounds],
    materials: &[Bounds],
) -> Warnings {
    let shot = menu_picture(shot_changes);
    let board = Side {
        elements: std::slice::from_ref(&*MENU),
        picture: board_picture,
        scale: 2.0,
        unshot: &[],
        animated: &[],
        pictures: &[],
        slots: &[],
    };
    let shot = Side {
        elements: &[],
        picture: &shot,
        scale: 2.0,
        unshot,
        animated: &[],
        pictures: &[],
        slots: &[],
    };
    let found = compare_sides(platform, &board, &shot, false);
    warnings(platform, &board, &shot, None, materials, &found)
}

#[test]
fn ios_menu_glass_keeps_a_missing_corner_icon_the_colour_of_the_rim() {
    let board = menu_picture(&[(ink::tests::at(10.0, 10.0, 14.0, 14.0), [83, 80, 88])]);
    let found = menu_warnings_with_materials(Platform::Ios, &board, &[], &[], &[]).differences;
    assert!(
        found
            .iter()
            .any(|warning| matches!(warning, Warning::Region(_)))
    );
}

#[test]
fn ios_menu_glass_reads_the_rim_outside_overlapping_system_material() {
    use ink::tests::at;
    let material = at(36.0, 7.0, 24.0, 2.0);
    let found = menu_warnings_with_materials(
        Platform::Ios,
        &MENU_BOARD,
        &[
            (material, [0, 0, 0]),
            (at(8.0, 9.0, 80.0, 12.0), [54, 40, 53]),
        ],
        &[],
        &[material],
    )
    .differences;
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn ios_menu_glass_reports_why_a_rim_sample_is_unreadable() {
    let rim = ink::tests::at(28.0, 8.0, 40.0, 1.0);
    let found = menu_warnings_with_materials(Platform::Ios, &MENU_BOARD, &[], &[], &[rim]);
    assert_eq!(
        found
            .unread_glass
            .iter()
            .map(UnreadGlass::sentence)
            .collect::<Vec<_>>(),
        [
            "The checker compared the glass menu as a picture because the 40.0 by 1.0 pt board sample at (28.0, 8.0) has every pixel hidden."
        ],
    );
    assert!(found.differences.is_empty(), "{:?}", found.differences);
}

#[test]
fn unread_glass_requires_a_glass_kind() {
    let warning = r#"{
        "picture": "board",
        "sample": {"x": 28.0, "y": 8.0, "width": 40.0, "height": 1.0},
        "reason": "AreaHidden"
    }"#;
    let error =
        serde_json::from_str::<UnreadGlass>(warning).expect_err("the record omits the glass kind");
    assert!(
        error.to_string().starts_with("missing field `glass`"),
        "{error}"
    );
}

#[test]
fn ios_menu_glass_can_reflect_a_button_and_fade_at_a_corner() {
    use ink::tests::at;
    let found = menu_warnings(
        Platform::Ios,
        &[
            (at(8.0, 9.0, 80.0, 12.0), [54, 40, 53]),
            (at(8.0, 71.0, 16.0, 1.0), [41, 41, 49]),
        ],
        &[],
    );
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn ios_menu_glass_reads_the_visible_part_of_a_rim() {
    use ink::tests::at;
    // The shot omits most of the strip that measures the top highlight.
    let missing = at(36.0, 8.0, 24.0, 1.0);
    let found = menu_warnings(
        Platform::Ios,
        &[
            (missing, [0, 0, 0]),
            (at(8.0, 9.0, 80.0, 12.0), [54, 40, 53]),
        ],
        &[missing],
    );
    assert!(found.is_empty(), "{found:?}");
}

/// A row of the menu, its top at <top>, as wide as the menu.
fn menu_row(words: &str, parent: Option<usize>, top: f64) -> Element {
    placed(
        Role::Button,
        Some(words),
        parent,
        "button",
        (8.0, top, 80.0, 24.0),
    )
}

/// The warnings of an iPhone glass menu 128 pt high with the rows "Play" and
/// "Remove" at its top and bottom, drawn at 3 pixels a point. The board draws
/// the menu at y 8, and the shot draws it <lower> pt below that. The tint and
/// the rows of pixels of the rims are those of ios.playback.queue.track-menu:
/// the board's rim is one colour, and iOS's fades into the glass. <board> and
/// <shot> are painted over the glass of their side.
fn menu_with_rows_warnings(
    lower: f64,
    board: &[(Bounds, Rgb)],
    shot: &[(Bounds, Rgb)],
) -> Vec<Warning> {
    menu_with_moved_rows_warnings(lower, [(0.0, 0.0); 2], board, shot)
}

/// [`menu_with_rows_warnings`] with the shot's rows "Play" and "Remove" each
/// moved inside the menu by its pair of <moved>, in points right and down.
fn menu_with_moved_rows_warnings(
    lower: f64,
    moved: [(f64, f64); 2],
    board: &[(Bounds, Rgb)],
    shot: &[(Bounds, Rgb)],
) -> Vec<Warning> {
    use ink::tests::{at, painted};
    let pixel = 1.0 / 3.0;
    let picture = |top: f64, rims: [&[Rgb]; 2], changes: &[(Bounds, Rgb)]| {
        let mut shapes = vec![(at(8.0, top, 80.0, 128.0), [40, 40, 48])];
        shapes.extend(changes);
        for (row, colour) in rims[0].iter().enumerate() {
            shapes.push((at(8.0, top + row as f64 * pixel, 80.0, pixel), *colour));
        }
        for (row, colour) in rims[1].iter().enumerate() {
            let y = top + 128.0 - (row + 1) as f64 * pixel;
            shapes.push((at(8.0, y, 80.0, pixel), *colour));
        }
        painted(96.0, 144.0, 3.0, &shapes)
    };
    let flat: &[Rgb] = &[[78, 78, 85]; 3];
    let (top, bottom): (&[Rgb], &[Rgb]) = (
        &[[99, 99, 113], [83, 83, 95], [68, 68, 78], [52, 51, 61]],
        &[
            [91, 91, 100],
            [76, 76, 84],
            [63, 63, 71],
            [48, 48, 56],
            [46, 46, 54],
            [45, 45, 52],
            [44, 44, 51],
            [43, 43, 50],
            [42, 42, 49],
            [42, 42, 49],
            [41, 41, 48],
            [41, 41, 48],
        ],
    );
    let board_picture = picture(8.0, [flat, flat], board);
    let shot_picture = picture(8.0 + lower, [top, bottom], shot);
    let rows = |parent, top: f64, moved: [(f64, f64); 2]| {
        let mut rows = [
            menu_row("Play", parent, top + 8.0),
            menu_row("Remove", parent, top + 96.0),
        ];
        for (row, by) in rows.iter_mut().zip(moved) {
            row.bounds = row.bounds.moved(by);
        }
        rows
    };
    let menu = placed(Role::Other, None, None, "menu", (8.0, 8.0, 80.0, 128.0));
    let board_elements = [vec![menu], rows(Some(0), 8.0, [(0.0, 0.0); 2]).to_vec()].concat();
    let shot_elements = rows(None, 8.0 + lower, moved);
    let side = |elements, picture| Side {
        elements,
        picture,
        scale: 3.0,
        unshot: &[],
        animated: &[],
        pictures: &[],
        slots: &[],
    };
    let board = side(&board_elements[..], &board_picture);
    let shot = side(&shot_elements[..], &shot_picture);
    let found = compare_sides(Platform::Ios, &board, &shot, false);
    assert_eq!(found.pairs.len(), 2);
    warnings(Platform::Ios, &board, &shot, None, &[], &found).differences
}

/// The colour <colour> showing through the glass of the menu's lower row,
/// blurred: it fades into the menu's tint over 12 pt at its top, right and
/// bottom, by at most 2 ΔE a point.
fn blurred_through_the_lower_row(colour: Rgb) -> Vec<(Bounds, Rgb)> {
    let tint: Rgb = [40, 40, 48];
    let steps = 36;
    (0..=steps)
        .map(|step| {
            let part = f64::from(step) / f64::from(steps);
            let inset = 12.0 * part;
            let shade = std::array::from_fn(|channel| {
                let (from, to) = (f64::from(tint[channel]), f64::from(colour[channel]));
                (from + (to - from) * part).round() as u8
            });
            (
                ink::tests::at(8.0, 94.0 + inset, 72.0 - inset, 40.0 - 2.0 * inset),
                shade,
            )
        })
        .collect()
}

/// ios.playback.queue.track-menu: the board draws the menu at y 353.33 pt and
/// the app draws it one pixel lower, at y 353.67 pt.
#[test]
fn ios_menu_glass_reads_the_rims_where_the_shot_draws_the_menu() {
    let behind = blurred_through_the_lower_row([60, 46, 60]);
    let found = menu_with_rows_warnings(1.0 / 3.0, &[], &behind);
    assert!(found.is_empty(), "{found:?}");
}

/// One of the menu's two rows moved inside it, so the rows alone do not say
/// where the shot draws the menu.
#[test]
fn ios_menu_glass_reads_the_rims_where_the_menu_is_when_a_row_moved_inside_it() {
    let behind = blurred_through_the_lower_row([60, 46, 60]);
    let found = menu_with_moved_rows_warnings(0.0, [(0.0, 0.0), (0.0, 5.0)], &[], &behind);
    assert!(found.is_empty(), "{found:?}");
}

/// A light from behind the menu's top left corner, blurred: it fades by about
/// 1 ΔE a point to the right and less from there on and down.
fn light_through_the_top_left() -> Vec<(Bounds, Rgb)> {
    let (width, height) = (2.0, 4.0);
    (0..40)
        .flat_map(|column| (0..12).map(move |row| (column, row)))
        .map(|(column, row)| (f64::from(column) * width, f64::from(row) * height))
        .map(|(x, y)| {
            let across = (56.0 - 2.5 * x).max(14.0 * (80.0 - x) / 63.0);
            let lighter = (across * (1.0 - y / 48.0)).round() as u8;
            (
                ink::tests::at(8.0 + x, 8.0 + y, width, height),
                [40 + lighter, 40 + lighter, 48 + lighter],
            )
        })
        .collect()
}

/// The row "Play" moved 5 pt to the right inside the menu, where the glass
/// under the top rim is darker, so the rim stands out more there than where
/// the shot draws the menu.
#[test]
fn ios_menu_glass_stays_in_place_when_one_row_moved_across_inside_it() {
    let behind = light_through_the_top_left();
    let found = menu_with_moved_rows_warnings(0.0, [(5.0, 0.0), (0.0, 0.0)], &[], &behind);
    assert!(found.is_empty(), "{found:?}");
}

/// ios.playlists.track-menu: the row behind the menu shows through iOS's glass
/// as #5B334A where the board's glass draws #4F3748.
#[test]
fn ios_menu_glass_allows_a_colour_from_behind_that_is_stronger_than_the_boards() {
    let found = menu_with_rows_warnings(
        0.0,
        &blurred_through_the_lower_row([79, 55, 72]),
        &blurred_through_the_lower_row([91, 51, 74]),
    );
    assert!(found.is_empty(), "{found:?}");
}

/// The upright strokes of a label in the menu's lower row, in <colour>.
fn label_in_the_lower_row(colour: Rgb) -> Vec<(Bounds, Rgb)> {
    (0..8)
        .map(|stroke| {
            let x = 16.0 + 4.0 * f64::from(stroke);
            (ink::tests::at(x, 110.0, 1.5, 12.0), colour)
        })
        .collect()
}

#[test]
fn ios_menu_glass_keeps_a_label_in_another_colour_over_a_colour_from_behind() {
    let row = |behind, label| {
        [
            blurred_through_the_lower_row(behind),
            label_in_the_lower_row(label),
        ]
        .concat()
    };
    let (red, white) = ([255, 105, 120], [255, 255, 255]);
    let board = row([79, 55, 72], red);
    let same = menu_with_rows_warnings(0.0, &board, &row([91, 51, 74], red));
    assert!(same.is_empty(), "{same:?}");
    let other = menu_with_rows_warnings(0.0, &board, &row([91, 51, 74], white));
    assert!(
        other
            .iter()
            .any(|warning| matches!(warning, Warning::Region(_))),
        "{other:?}"
    );
}

/// A fill that the app draws on the glass ends at an edge, where a colour from
/// behind the glass fades.
#[test]
fn ios_menu_glass_keeps_a_fill_in_the_colour_of_what_is_behind() {
    let board = blurred_through_the_lower_row([79, 55, 72]);
    let fill = [(ink::tests::at(8.0, 104.0, 72.0, 24.0), [91, 51, 74])];
    let found = menu_with_rows_warnings(0.0, &board, &fill);
    let kinds: [fn(&Warning) -> bool; 2] = [
        |warning| matches!(warning, Warning::Region(_)),
        |warning| matches!(warning, Warning::ForegroundColour { .. }),
    ];
    for kind in kinds {
        assert!(found.iter().any(kind), "{found:?}");
    }
}

#[test]
fn ios_menu_glass_warns_of_a_faint_fill_that_the_shot_lacks() {
    let fill = [(ink::tests::at(8.0, 104.0, 80.0, 24.0), [52, 52, 60])];
    let found = menu_with_rows_warnings(0.0, &fill, &[]);
    assert!(
        found.iter().any(|warning| matches!(
            warning,
            Warning::Colour {
                part: Part::Background,
                board: [52, 52, 60],
                shot: [40, 40, 48],
                ..
            }
        )),
        "{found:?}"
    );
}

/// mac.errors.alert.play-outcome: the closed letters of a label cut off pockets
/// of the glass, which a cover behind it colours near the glass's tint.
#[test]
fn ios_menu_glass_allows_a_colour_from_behind_inside_a_closed_letter() {
    use ink::tests::at;
    let row = |behind: Rgb| {
        let glow = (0..=24_u8).map(|step| {
            let part = f64::from(step) / 24.0;
            let shade = std::array::from_fn(|channel| {
                let tint = f64::from([40_u8, 40, 48][channel]);
                (tint + (f64::from(behind[channel]) - tint) * part).round() as u8
            });
            (at(8.0, 96.0 + 8.0 * part, 80.0, 36.0 - 14.0 * part), shade)
        });
        let letter = [
            (at(9.0, 104.5, 78.0, 22.0), ink::tests::WHITE),
            (at(10.0, 105.5, 76.0, 20.0), behind),
        ];
        glow.chain(letter).collect::<Vec<_>>()
    };
    let found = menu_with_rows_warnings(0.0, &row([52, 52, 60]), &row([58, 50, 64]));
    assert!(found.is_empty(), "{found:?}");
}

/// mac.errors.alert.play-outcome: three colours from behind fade into each other
/// across the glass, and the median of each channel mixes them into a tint that
/// no pixel of the glass is near.
#[test]
fn ios_menu_glass_allows_colours_from_behind_whose_median_shows_nowhere() {
    let across = |left: Rgb| {
        let (middle, right): (Rgb, Rgb) = ([70, 58, 74], [52, 36, 30]);
        (0..240)
            .map(|column| {
                let x = f64::from(column) / 3.0;
                let to_middle = ((x - 36.0) / 8.0).clamp(0.0, 1.0);
                let to_right = ((x - 56.0) / 8.0).clamp(0.0, 1.0);
                let shade = std::array::from_fn(|channel| {
                    let [left, middle, right] =
                        [left, middle, right].map(|colour| f64::from(colour[channel]));
                    let shade = left + (middle - left) * to_middle;
                    (shade + (right - shade) * to_right).round() as u8
                });
                (ink::tests::at(8.0 + x, 8.0, 1.0 / 3.0, 128.0), shade)
            })
            .collect::<Vec<_>>()
    };
    let found = menu_with_rows_warnings(0.0, &across([36, 30, 49]), &across([45, 24, 46]));
    assert!(found.is_empty(), "{found:?}");
}

/// ios.playlists.track-menu: a row of the page goes under the menu's left edge,
/// where iOS's glass draws a dark line two pixels wide.
#[test]
fn ios_menu_glass_draws_a_dark_line_and_no_light_one_outside_its_edge() {
    use ink::tests::at;
    let row = [
        (at(8.0, 104.0, 72.0, 24.0), [86, 52, 74]),
        (at(0.0, 104.0, 8.0, 24.0), [88, 29, 58]),
    ];
    let with_line = |outer, inner| {
        let column = |pixel: f64, colour| (at(pixel / 3.0, 104.0, 1.0 / 3.0, 24.0), colour);
        [&row[..], &[column(22.0, outer), column(23.0, inner)]].concat()
    };
    let dark = menu_with_rows_warnings(0.0, &row, &with_line([59, 17, 37], [32, 7, 17]));
    assert!(dark.is_empty(), "{dark:?}");
    let light = menu_with_rows_warnings(0.0, &row, &with_line([150, 80, 110], [150, 80, 110]));
    assert!(
        light
            .iter()
            .any(|warning| matches!(warning, Warning::Region(_))),
        "{light:?}"
    );
}

#[test]
fn ios_menu_glass_with_another_tint_warns() {
    let found = menu_warnings(
        Platform::Ios,
        &[(ink::tests::at(8.0, 9.0, 80.0, 62.0), [56, 56, 64])],
        &[],
    );
    assert!(!found.is_empty());
}

#[test]
fn ios_menu_glass_without_a_bottom_rim_warns() {
    let found = menu_warnings(
        Platform::Ios,
        &[(ink::tests::at(8.0, 71.0, 80.0, 1.0), [41, 41, 49])],
        &[],
    );
    assert!(!found.is_empty());
}

#[test]
fn mac_alert_glass_allows_different_rim_strengths() {
    let shot = menu_picture(&[
        (ink::tests::at(8.0, 8.0, 80.0, 1.0), [160, 160, 160]),
        (ink::tests::at(8.0, 71.0, 80.0, 1.0), [140, 140, 140]),
    ]);
    let found = mac_alert_regions(&MENU_BOARD, &shot);
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn mac_alert_glass_warns_when_the_board_lacks_a_bottom_rim() {
    let board = menu_picture(&[(ink::tests::at(8.0, 71.0, 80.0, 1.0), [41, 41, 49])]);
    assert!(!mac_alert_regions(&board, &MENU_BOARD).is_empty());
}

#[test]
fn mac_alert_glass_warns_when_the_tint_differs() {
    let board = menu_picture(&[(ink::tests::at(8.0, 9.0, 80.0, 62.0), [56, 56, 64])]);
    assert!(!mac_alert_regions(&board, &MENU_BOARD).is_empty());
}

/// mac.errors.alert.play-outcome: the cover behind the alert ends beside the
/// alert's left edge. The glass is lighter than its tint over the cover, where
/// it fades into the tint, and darker past the cover's end.
#[test]
fn mac_alert_glass_allows_a_cover_behind_it_to_end_beside_its_edge() {
    use ink::tests::at;
    let face = |past_the_cover| {
        let cover = (0..=23_u8).map(|step| {
            let width = 47.0 - f64::from(step);
            let shade = [41 + step, 41 + step, 49 + step];
            (at(28.0, 12.0, width, 56.0), shade)
        });
        let edge = (at(8.0, 12.0, 20.0, 56.0), past_the_cover);
        menu_picture(&cover.chain([edge]).collect::<Vec<_>>())
    };
    let found = mac_alert_regions(&face([24, 24, 31]), &face([36, 26, 28]));
    assert!(found.is_empty(), "{found:?}");
}

/// mac.playlists.delete: an album cover under the alert's bottom edge colours
/// the rim in the middle of the edge and fades out toward both ends.
#[test]
fn mac_alert_glass_allows_a_rim_that_a_cover_behind_it_colours() {
    use ink::tests::at;
    let shot = menu_picture(
        &(0..160)
            .map(|column| {
                let x = 8.0 + f64::from(column) / 2.0;
                let part = 1.0 - ((x - 34.0).abs() / 26.0).min(1.0);
                let shade = [97.0 + 45.0 * part, 97.0 + 10.0 * part, 102.0 - 30.0 * part];
                (
                    at(x, 71.0, 0.5, 1.0),
                    shade.map(|level| level.round() as u8),
                )
            })
            .collect::<Vec<_>>(),
    );
    let found = mac_alert_regions(&MENU_BOARD, &shot);
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn mac_alert_glass_warns_of_a_line_drawn_on_its_rim() {
    let shot = menu_picture(&[(ink::tests::at(16.0, 71.0, 16.0, 1.0), [142, 107, 72])]);
    assert!(!mac_alert_regions(&MENU_BOARD, &shot).is_empty());
}

fn mac_alert_regions(board: &Picture, shot: &Picture) -> Vec<Warning> {
    let alert = placed(
        Role::Other,
        None,
        None,
        "alertdialog",
        (8.0, 8.0, 80.0, 64.0),
    );
    let board = Side {
        elements: std::slice::from_ref(&alert),
        picture: board,
        scale: 2.0,
        unshot: &[],
        animated: &[],
        pictures: &[],
        slots: &[],
    };
    let shot = Side {
        elements: &[],
        picture: shot,
        scale: 2.0,
        unshot: &[],
        animated: &[],
        pictures: &[],
        slots: &[],
    };
    let compared = compare_sides(Platform::Mac, &board, &shot, false);
    warnings(Platform::Mac, &board, &shot, None, &[], &compared)
        .differences
        .into_iter()
        .filter(|warning| matches!(warning, Warning::Region(_)))
        .collect()
}

#[test]
fn ios_menu_glass_keeps_an_icon_in_the_picture_comparison() {
    let found = menu_warnings(
        Platform::Ios,
        &[(ink::tests::at(16.0, 12.0, 10.0, 10.0), ink::tests::WHITE)],
        &[],
    );
    assert!(!found.is_empty());
}

#[test]
fn ios_menu_glass_keeps_an_icon_the_colour_of_the_rim() {
    let found = menu_warnings(
        Platform::Ios,
        &[(ink::tests::at(32.0, 32.0, 16.0, 16.0), [83, 80, 88])],
        &[],
    );
    assert!(!found.is_empty());
}

#[test]
fn an_android_menu_compares_the_colour_under_its_top_edge() {
    let found = menu_warnings(
        Platform::Android,
        &[(ink::tests::at(8.0, 9.0, 80.0, 12.0), [54, 40, 53])],
        &[],
    );
    assert!(!found.is_empty());
}

#[test]
fn gpui_capture_reports_a_displaced_caption_button() {
    let mut board = button("Close");
    board.bounds = Bounds {
        x: 64.0,
        y: 12.0,
        width: 24.0,
        height: 24.0,
    };
    let mut shot = board.clone();
    shot.bounds.x += 8.0;
    assert_eq!(
        drawn_warnings(Platform::Gpui, &[board], &[shot], 120.0, 60.0),
        ["“Close” moved 8 pt right in the shot"]
    );
}

#[test]
fn gpui_capture_reports_focus_and_selection() {
    let board = [focus_field("Email", Some(true), Some("dan"))];
    let shot = [focus_field("Email", Some(false), None)];
    let compared = compare(Platform::Gpui, &board, &shot, Slots::NONE, true);
    assert_eq!(compared.findings.len(), 2);
}

#[test]
fn gpui_capture_keeps_the_top_menu_visible_above_a_dialog() {
    let mut menu = element(Role::Other, None, None);
    menu.native = "menu".to_owned();
    let board = [
        button("Behind"),
        dialog(),
        menu.clone(),
        element(Role::Button, Some("Open"), Some(2)),
    ];
    let shot = [dialog(), menu];
    let compared = compare(Platform::Gpui, &board, &shot, Slots::NONE, false);
    assert_eq!(
        compared
            .findings
            .iter()
            .map(Finding::sentence)
            .collect::<Vec<_>>(),
        ["Shot is missing the button “Open”"]
    );
}

#[test]
fn gpui_capture_reports_an_extra_menu_item_when_the_shot_lacks_the_dialog_below() {
    let mut menu = element(Role::Other, None, None);
    menu.native = "menu".to_owned();
    let board = [dialog(), menu.clone()];
    let shot = [
        button("Behind"),
        menu,
        element(Role::Button, Some("Open"), Some(1)),
    ];
    let compared = compare(Platform::Gpui, &board, &shot, Slots::NONE, false);
    assert_eq!(
        compared
            .findings
            .iter()
            .map(Finding::sentence)
            .collect::<Vec<_>>(),
        ["Shot has the button “Open”, which the board does not"]
    );
}

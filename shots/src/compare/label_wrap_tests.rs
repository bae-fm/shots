//! A control's labels read on a board in Chrome, compared with a shot of the
//! control: the comparison warns when the two break a label's lines
//! differently.

use super::{Side, Slots, Warning, compare, warnings};
use crate::shots::Picture;
use drawing::design::Frame;
use drawing::element_list::{Bounds, Cover, Element, ElementList, Role, TextStyle};
use drawing::names::{App, Platform};
use drawing::render::{self, board, fixture};
use drawing::settings::Settings;

const CONTROL_NOTE: &str = "This library is only on this Mac.";
const CONTROL_BOARD_PNG: &[u8] = include_bytes!("../../tests/fixtures/control-label-board.png");
const CONTROL_SHOT_PNG: &[u8] = include_bytes!("../../tests/fixtures/control-label-shot.png");

async fn read_sync_control(note: &str, scrim: &str) -> Vec<Element> {
    let markup = r#"<x-dc><helmet><style>
body { margin: 0; background: #19191b; color: white; }
.row { position: absolute; left: 4px; top: 4px; width: 157px; height: 48px;
       display: flex; flex-direction: column; gap: 4px; font: 13px/16px Roboto; }
.note { font-size: 11.5px; line-height: 14px; white-space: pre-line; }
.scrim { position: absolute; inset: 0; background: SCRIM_COLOR; }
.sheet { position: absolute; top: 54px; left: 30px; width: 105px; height: 40px;
         background: #242426; }
</style></helmet>
<div class="row" role="button" aria-label="Sync, This library is only on this Mac.">
  <span>Sync</span>
  <span class="note">NOTE_TEXT</span>
</div>
<div class="scrim" aria-hidden="true"><div class="sheet" role="dialog"></div></div>
</x-dc>"#
        .replace("SCRIM_COLOR", scrim)
        .replace("NOTE_TEXT", note);
    let root = fixture::tree(&[("fixture.sync", &markup)]);
    fixture::with_browser(root.path(), async |server, chrome| {
        let page = chrome.new_page().await.unwrap();
        let url = server.board_url("fixture.sync");
        let rendered = board::render(&page, "fixture.sync", &url, Frame { w: 165, h: 56 })
            .await
            .unwrap();
        let markers = Settings::default();
        let app = App::named_for(Platform::Mac);
        render::read_page(&page, markers.markers(&app), rendered.frame, Platform::Mac)
            .await
            .unwrap()
            .elements
    })
    .await
}

async fn dimmed_sync_board() -> Vec<Element> {
    static BOARD: tokio::sync::OnceCell<Vec<Element>> = tokio::sync::OnceCell::const_new();
    BOARD
        .get_or_init(|| read_sync_control("This library is only on this\nMac.", "#1414149c"))
        .await
        .clone()
}

fn sync_shot() -> ElementList {
    ElementList::parse(
        r#"{
            "board": "fixture.sync", "platform": "macos",
            "size": {"width": 165, "height": 56}, "scale": 2,
            "elements": [{
                "role": "button", "native": "AXButton", "parent": null,
                "label": "Sync, This library is only on this Mac.",
                "value": null, "enabled": true, "selected": null, "focused": null,
                "bounds": {"x": 4, "y": 4, "width": 157, "height": 48}
            }]
        }"#,
    )
    .unwrap()
}

fn sync_breaks(
    board_elements: Vec<Element>,
    board_picture: &[u8],
    shot: &ElementList,
) -> Vec<Warning> {
    let board = ElementList {
        elements: board_elements,
        ..shot.clone()
    };
    let board = ElementList::parse(&serde_json::to_string(&board).unwrap()).unwrap();
    let found = compare(
        shot.platform,
        &board.elements,
        &shot.elements,
        Slots::NONE,
        board.states_selection,
    );
    assert!(found.findings.is_empty(), "{:?}", found.findings);
    let [(board_button, shot_button)] = found.pairs.as_slice() else {
        panic!("expected one matched button, found {:?}", found.pairs);
    };
    assert_eq!(board_button.kind, Role::Button);
    assert_eq!(shot_button.kind, Role::Button);
    assert_eq!(board.elements[board_button.index].cover, Cover::Covered);
    assert_eq!(
        board.elements[board_button.index].bounds,
        shot.elements[shot_button.index].bounds
    );

    let board_png = Picture::decode(board_picture).unwrap();
    let shot_png = Picture::decode(CONTROL_SHOT_PNG).unwrap();
    warnings(
        shot.platform,
        &Side {
            elements: &board.elements,
            picture: &board_png,
            scale: board.scale,
            unshot: &board.unshot,
            animated: &[],
            pictures: &[],
            slots: &[],
        },
        &Side {
            elements: &shot.elements,
            picture: &shot_png,
            scale: shot.scale,
            unshot: &shot.unshot,
            animated: &[],
            pictures: &[],
            slots: &[],
        },
        board.window.as_ref(),
        &shot.materials,
        &found,
    )
    .differences
    .into_iter()
    .filter(|warning| matches!(warning, Warning::LineBreaks { .. }))
    .inspect(|warning| assert_eq!(warning.entry(), Some(board_button)))
    .collect()
}

fn assert_sync_wrap(warnings: &[Warning]) {
    let [
        warning @ Warning::LineBreaks {
            label,
            breaks: widths,
            ..
        },
    ] = warnings
    else {
        panic!("expected one line-breaks warning, found {warnings:?}");
    };
    assert_eq!(label.as_deref(), Some(CONTROL_NOTE));
    assert!(warning.sentence().contains(&format!("“{CONTROL_NOTE}”")));
    assert_eq!(widths.board.len(), 2);
    assert_eq!(widths.shot.len(), 2);
    assert!(widths.shot[0] < widths.board[0], "{widths:?}");
    assert!(widths.shot[1] > widths.board[1], "{widths:?}");
    assert!((20.0..30.0).contains(&widths.board[1]), "{widths:?}");
}

#[tokio::test]
async fn control_label_wrap_under_dimming() {
    let board = dimmed_sync_board().await;
    assert_sync_wrap(&sync_breaks(board, CONTROL_BOARD_PNG, &sync_shot()));
}

#[tokio::test]
async fn control_label_wrap_matches_the_same_label() {
    let board = read_sync_control("This library is only on\nthis Mac.", "#1414149c").await;
    let labels = board
        .iter()
        .find_map(|element| element.label_texts.as_ref())
        .unwrap();
    assert_eq!(
        labels
            .iter()
            .map(|label| (label.words.as_str(), label.lines.len()))
            .collect::<Vec<_>>(),
        [("Sync", 1), (CONTROL_NOTE, 2)]
    );
    assert!(sync_breaks(board, CONTROL_SHOT_PNG, &sync_shot()).is_empty());
}

#[tokio::test]
async fn control_label_wrap_under_an_opaque_cover_is_skipped() {
    let board = read_sync_control("This library is only on this\nMac.", "#141414").await;
    assert!(sync_breaks(board, CONTROL_BOARD_PNG, &sync_shot()).is_empty());
}

#[tokio::test]
async fn control_label_wrap_skips_single_lines() {
    let board = read_sync_control("Not synced", "#1414149c").await;
    assert!(board.iter().all(|element| element.label_texts.is_none()));
}

#[tokio::test]
async fn control_label_wrap_with_an_iphone_leaf() {
    let board = dimmed_sync_board().await;
    let mut shot = sync_shot();
    shot.platform = Platform::Ios;
    shot.elements[0].native = "Button".into();
    assert_sync_wrap(&sync_breaks(board, CONTROL_BOARD_PNG, &shot));
}

#[tokio::test]
async fn control_label_wrap_with_android_text_children() {
    let board = dimmed_sync_board().await;
    let mut shot = sync_shot();
    shot.platform = Platform::Android;
    shot.elements[0].native = "Button".into();
    for (words, y, height, size) in [("Sync", 4.0, 16.0, 13.0), (CONTROL_NOTE, 24.0, 28.0, 11.5)] {
        shot.elements.push(Element {
            role: Role::Text,
            native: "Text".into(),
            label: Some(words.into()),
            parent: Some(0),
            bounds: Bounds {
                y,
                height,
                ..shot.elements[0].bounds
            },
            text: Some(TextStyle {
                size: Some(size),
                weight: None,
                color: None,
                family: None,
            }),
            ..shot.elements[0].clone()
        });
    }
    // Compose lists the dialog before the page behind it.
    shot.elements.push(Element {
        role: Role::Other,
        native: "View".into(),
        label: None,
        ..shot.elements[0].clone()
    });
    assert_sync_wrap(&sync_breaks(board, CONTROL_BOARD_PNG, &shot));
}

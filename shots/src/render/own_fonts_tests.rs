use super::check;
use crate::render::{board, fixture};
use chromiumoxide::cdp::browser_protocol::dom::{
    DescribeNodeParams, GetDocumentParams, QuerySelectorParams,
};

/// A board that loads Roboto from Google Fonts, which has no check mark, and
/// writes <body> in it.
fn page(body: &str) -> String {
    format!(
        "<x-dc><link rel=\"stylesheet\" href=\"https://fonts.googleapis.com/css2?family=Roboto\">\
<style>body{{font:400 16px Roboto}} input{{font:inherit}} .done::after{{content:\"✓\"}}</style>{body}</x-dc>"
    )
}

/// What `check` says of the board that writes <body>.
async fn checked(body: &str) -> Result<(), String> {
    let root = fixture::tree(&[("fixture.fonts", &page(body))]);
    fixture::with_browser(root.path(), async |server, chrome| {
        chrome
            .with_page("board fixture.fonts", async |page| {
                let url = server.board_url("fixture.fonts");
                let frame = crate::design::Frame { w: 300, h: 200 };
                board::render(page, "fixture.fonts", &url, frame)
                    .await
                    .map_err(|e| e.to_string())?;
                check(page, None).await
            })
            .await
    })
    .await
}

#[tokio::test]
async fn text_that_the_page_s_fonts_draw_passes() {
    checked("<div>Done</div><input value=\"Name\">")
        .await
        .unwrap();
}

#[tokio::test]
async fn a_character_no_loaded_font_has_fails_naming_it_and_its_text() {
    let error = checked("<div>Done ✓</div>").await.unwrap_err();
    assert!(error.contains("the text \"Done ✓\""), "{error}");
    assert!(error.contains("'✓' (U+2713)"), "{error}");
}

#[tokio::test]
async fn a_character_of_a_pseudo_element_and_of_a_field_s_value_fails_too() {
    let error = checked("<div class=\"done\">Done</div><input value=\"Saved ✓\">")
        .await
        .unwrap_err();
    assert!(error.contains("the ::after text \"✓\""), "{error}");
    assert!(error.contains("the text \"Saved ✓\""), "{error}");
}

#[tokio::test]
async fn a_character_outside_the_element_the_picture_is_of_takes_no_part() {
    let body = "<div>Done ✓</div><div id=\"cell\">Done</div>";
    let root = fixture::tree(&[("fixture.fonts", &page(body))]);
    fixture::with_browser(root.path(), async |server, chrome| {
        chrome
            .with_page("board fixture.fonts", async |page| {
                let url = server.board_url("fixture.fonts");
                let frame = crate::design::Frame { w: 300, h: 200 };
                board::render(page, "fixture.fonts", &url, frame)
                    .await
                    .map_err(|e| e.to_string())?;
                let document = page
                    .run(GetDocumentParams::default())
                    .await
                    .map_err(|e| e.to_string())?
                    .result
                    .root;
                let cell = page
                    .run(QuerySelectorParams::new(document.node_id, "#cell"))
                    .await
                    .map_err(|e| e.to_string())?
                    .result
                    .node_id;
                let described = page
                    .run(DescribeNodeParams::builder().node_id(cell).build())
                    .await
                    .map_err(|e| e.to_string())?;
                check(page, Some(described.result.node.backend_node_id)).await
            })
            .await
    })
    .await
    .unwrap();
}

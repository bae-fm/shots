use super::*;
use crate::design::tests::system;
use serde_json::json;

const SCRIPT: &str = r#"/* @ds-bundle: {"namespace":"Demo"} */
(function () {
  function Row(props) { return React.createElement('div', { className: 'row' }, props.label); }
  function Card() { return React.createElement('div', { className: 'card' }); }
  var SIZES = { small: 1 };
  function Sizes() { return React.createElement('p', null, JSON.stringify(SIZES)); }
  function Listing(props) { return React.createElement('p', null, Object.keys(props).join()); }
  Card.over = true;
  window.Demo = Object.assign({}, { Row: Row, Card: Card, Sizes: Sizes, Listing: Listing });
})();"#;

const STYLES: &str = ".row { top: 0 }\n.card { top: 1px }\n";

const TOKENS: &str = ":root { --gap: 1px; --ink: var(--black); --black: #000; --paper: #fff; }\n";

fn check(page: &str, recorded: serde_json::Value) -> Result<(), String> {
    let design = system(TOKENS, STYLES, SCRIPT);
    let texts = [page.to_string()];
    Sources::of(&design)
        .reached(&texts)
        .check(recorded, "the canvas gives sc-host-x")
}

#[test]
fn a_part_has_the_code_and_the_styles_its_page_reaches() {
    let design = system(TOKENS, STYLES, SCRIPT);
    let texts = ["Demo.Row".to_string()];
    let part = Sources::of(&design).reached(&texts).design();
    assert_eq!(part.bundle_css, ".row { top: 0 }\n");
    assert!(part.bundle_js.contains("props.label"), "{}", part.bundle_js);
    assert!(!part.bundle_js.contains("Card"), "{}", part.bundle_js);
}

/// The part of the design system with <tokens> and <styles> that a page that
/// writes <page> draws with.
fn part_of(tokens: &str, styles: &str, page: &str) -> DesignSystem {
    let design = system(tokens, styles, SCRIPT);
    let texts = [page.to_string()];
    Sources::of(&design).reached(&texts).design()
}

#[test]
fn a_part_has_the_tokens_its_page_and_styles_name_and_those_that_these_name() {
    let styles = ".row { margin: var(--gap) }\n.card { color: var(--paper) }\n";
    let part = part_of(TOKENS, styles, "Demo.Row var(--ink)");
    assert_eq!(
        part.tokens_css,
        ":root { --gap: 1px; --ink: var(--black); --black: #000; }\n"
    );
}

#[test]
fn an_edit_of_a_token_that_a_page_does_not_reach_leaves_its_part() {
    let before = part_of(TOKENS, STYLES, "Demo.Row var(--gap)");
    let edited = TOKENS.replace("#fff; }", "#eee; --new: 2px; }");
    assert_eq!(part_of(&edited, STYLES, "Demo.Row var(--gap)"), before);
}

#[test]
fn a_part_has_no_custom_property_that_the_style_sheet_declares_and_nothing_names() {
    let styles = ":root { --unused: 1px; top: 0 }\n.row { --inner: 2px; margin: var(--inner) }\n";
    let part = part_of("", styles, "Demo.Row");
    assert_eq!(
        part.bundle_css,
        ":root { top: 0; }\n.row { --inner: 2px; margin: var(--inner); }\n"
    );
}

#[test]
fn a_part_has_the_font_face_of_a_family_it_uses_and_not_of_another() {
    let tokens = ":root { --font-row: \"Row Sans\", sans-serif; --font-card: \"Card Sans\" }\n";
    let styles = "@font-face { font-family: 'Row Sans'; src: url(row.woff2) }\n\
                  @font-face { font-family: 'Card Sans'; src: url(card.woff2) }\n\
                  .row { font-family: var(--font-row) }\n";
    let part = part_of(tokens, styles, "Demo.Row");
    assert!(part.bundle_css.contains("row.woff2"), "{}", part.bundle_css);
    assert!(
        !part.bundle_css.contains("card.woff2"),
        "{}",
        part.bundle_css
    );
}

#[test]
fn a_part_has_the_font_face_of_a_family_that_its_page_names_in_another_case() {
    let styles = "@font-face { font-family: 'Card Sans'; src: url(card.woff2) }\n";
    let part = part_of("", styles, "Demo.Row style='font-family: card sans'");
    assert!(
        part.bundle_css.contains("card.woff2"),
        "{}",
        part.bundle_css
    );
}

/// What a page gives that computed no name and uses the custom <property>.
fn used(property: &str) -> serde_json::Value {
    let mut drawn = recorded("listed", json!(false));
    drawn["properties"] = json!([property]);
    drawn
}

#[test]
fn a_page_that_uses_a_token_its_part_lacks_fails_with_the_token() {
    let error = check("Demo.Row", used("--paper")).unwrap_err();
    assert!(error.contains("custom properties --paper,"), "{error}");
}

#[test]
fn a_page_that_uses_a_token_its_part_has_passes() {
    check("Demo.Row var(--paper)", used("--paper")).unwrap();
}

#[test]
fn a_page_that_uses_a_custom_property_the_design_system_lacks_passes() {
    check("Demo.Row", used("--of-the-page")).unwrap();
}

fn check_that_a_page_draws_with_the_whole_of(design: DesignSystem) {
    let texts = ["Demo.Row".to_string()];
    let sources = Sources::of(&design);
    assert_eq!(sources.reached(&texts).design(), design);
    assert_eq!(sources.reached(&texts).watched(), design);
}

#[test]
fn a_script_that_does_not_parse_is_in_each_page_s_part_whole() {
    check_that_a_page_draws_with_the_whole_of(system(TOKENS, STYLES, "window.Demo = {};"));
}

#[test]
fn a_style_sheet_that_does_not_parse_is_in_each_page_s_part_whole() {
    check_that_a_page_draws_with_the_whole_of(system(TOKENS, ".row {", SCRIPT));
}

#[test]
fn a_token_sheet_that_does_not_parse_is_in_each_page_s_part_whole() {
    check_that_a_page_draws_with_the_whole_of(system(":root {", STYLES, SCRIPT));
}

/// What a page gives that computed no name and draws no class, with <field> of
/// its names set to <value>.
fn recorded(field: &str, value: serde_json::Value) -> serde_json::Value {
    let mut names = json!({ "found": [], "absent": [], "missing": [], "listed": false });
    names[field] = value;
    json!({ "names": names, "classes": [], "properties": [] })
}

/// A look-up of <name> in the object <table>, or in one that is no table.
fn lookup(table: Option<&str>, name: &str) -> serde_json::Value {
    json!([{ "table": table, "name": name }])
}

/// What a page gives that computed no name and whose element has <class>.
fn drew(class: &str) -> serde_json::Value {
    let mut drawn = recorded("listed", json!(false));
    drawn["classes"] = json!([class]);
    drawn
}

#[test]
fn a_page_that_finds_a_component_its_files_name_passes() {
    check("Demo.Row", recorded("found", lookup(None, "Row"))).unwrap();
}

#[test]
fn a_page_that_finds_what_the_design_system_leaves_in_each_part_passes() {
    check("Demo.Row", recorded("found", lookup(None, "toString"))).unwrap();
}

#[test]
fn a_page_that_finds_no_entry_by_a_name_its_files_have_passes() {
    check(
        "Demo.Row",
        recorded("absent", lookup(Some("SIZES"), "label")),
    )
    .unwrap();
}

#[test]
fn a_page_that_draws_a_class_its_code_has_passes() {
    check("Demo.Row", drew("row")).unwrap();
}

#[test]
fn a_page_that_draws_a_class_of_the_runtime_passes() {
    check("Demo.Row", drew("sc-host-x")).unwrap();
}

fn check_that_the_page_fails_with(name: &str, recorded: serde_json::Value) {
    let error = check("Demo.Row", recorded).unwrap_err();
    assert!(error.contains(&format!("the names {name},")), "{error}");
}

#[test]
fn a_page_that_finds_a_component_its_part_lacks_fails_with_the_name() {
    check_that_the_page_fails_with("Card", recorded("found", lookup(None, "Card")));
}

#[test]
fn a_page_that_finds_no_entry_by_a_name_no_file_has_fails_with_the_name() {
    check_that_the_page_fails_with("gear", recorded("absent", lookup(Some("SIZES"), "gear")));
}

#[test]
fn a_page_that_finds_no_component_by_a_name_no_file_has_fails_with_the_name() {
    check_that_the_page_fails_with("Gone", recorded("missing", json!(["Gone"])));
}

#[test]
fn a_page_that_draws_a_class_no_file_has_fails_with_the_class() {
    check_that_the_page_fails_with("card", drew("card"));
}

#[test]
fn a_page_that_draws_a_word_of_the_runtime_that_is_no_class_of_it_fails() {
    check_that_the_page_fails_with("canvas", drew("canvas"));
}

/// A page's own part has each entry of a table that its code passes on, so a
/// name that finds none there is no miss.
#[test]
fn a_page_that_finds_no_entry_in_a_table_its_part_has_whole_passes() {
    check(
        "Demo.Sizes",
        recorded("absent", lookup(Some("SIZES"), "gear")),
    )
    .unwrap();
}

#[test]
fn a_page_that_finds_no_property_by_a_computed_name_no_file_has_fails_with_the_name() {
    check_that_the_page_fails_with("over", recorded("absent", lookup(None, "over")));
}

#[test]
fn a_watched_part_records_the_keys_that_statements_set_as_properties() {
    let design = system(TOKENS, STYLES, SCRIPT);
    let texts = ["Demo.Row".to_string()];
    let watched = Sources::of(&design).reached(&texts).watched();
    let script = watched.bundle_js;
    assert!(
        script.contains(r#"properties: new Set(["over"]),"#),
        "{script}"
    );
}

#[test]
fn a_page_without_a_record_of_its_names_fails() {
    let recorded = json!({ "names": null, "classes": [], "properties": [] });
    let error = check("Demo.Row", recorded).unwrap_err();
    assert!(error.contains("no record"), "{error}");
}

#[test]
fn a_page_that_lists_keys_passes_with_a_name_no_file_has() {
    check("Demo.Listing", recorded("found", lookup(None, "Card"))).unwrap();
}

#[test]
fn a_page_that_lists_keys_and_uses_a_component_the_design_system_lacks_fails() {
    let error = check("Demo.Listing", recorded("missing", json!(["Gone"]))).unwrap_err();
    assert!(error.contains("lacks: Gone"), "{error}");
}

#[test]
fn a_page_that_lists_the_components_fails() {
    let error = check("Demo.Row", recorded("listed", json!(true))).unwrap_err();
    assert!(error.contains("lists"), "{error}");
}

#[test]
fn a_page_that_uses_a_component_the_design_system_lacks_fails() {
    let error = check("Demo.Gone", recorded("missing", json!(["Gone"]))).unwrap_err();
    assert!(error.contains("lacks: Gone"), "{error}");
}

/// No element of the page can have the class that declares the property, so
/// the property is undefined for the page in the whole design system too.
#[test]
fn a_page_that_uses_a_property_of_a_class_it_cannot_have_passes() {
    let styles = ".card { --of-card: 1px }\n";
    let design = system(TOKENS, styles, SCRIPT);
    let texts = ["Demo.Row var(--of-card, 2px)".to_string()];
    let sources = Sources::of(&design);
    sources
        .reached(&texts)
        .check(used("--of-card"), "")
        .unwrap();
}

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

fn check(page: &str, recorded: serde_json::Value) -> Result<(), String> {
    let design = system("tokens", STYLES, SCRIPT);
    let texts = [page.to_string()];
    Sources::of(&design)
        .reached(&texts)
        .check(recorded, "the canvas gives sc-host-x")
}

#[test]
fn a_part_has_the_code_and_the_styles_its_page_reaches_and_each_token() {
    let design = system("tokens", STYLES, SCRIPT);
    let texts = ["Demo.Row".to_string()];
    let part = Sources::of(&design).reached(&texts).design();
    assert_eq!(part.tokens_css, "tokens");
    assert_eq!(part.bundle_css, ".row { top: 0 }\n");
    assert!(part.bundle_js.contains("props.label"), "{}", part.bundle_js);
    assert!(!part.bundle_js.contains("Card"), "{}", part.bundle_js);
}

fn check_that_a_page_draws_with_the_whole_of(design: DesignSystem) {
    let texts = ["Demo.Row".to_string()];
    let sources = Sources::of(&design);
    assert_eq!(sources.reached(&texts).design(), design);
    assert_eq!(sources.reached(&texts).watched(), design);
}

#[test]
fn a_script_that_does_not_parse_is_in_each_page_s_part_whole() {
    check_that_a_page_draws_with_the_whole_of(system("tokens", STYLES, "window.Demo = {};"));
}

#[test]
fn a_style_sheet_that_does_not_parse_is_in_each_page_s_part_whole() {
    check_that_a_page_draws_with_the_whole_of(system("tokens", ".row {", SCRIPT));
}

/// What a page gives that computed no name and draws no class, with <field> of
/// its names set to <value>.
fn recorded(field: &str, value: serde_json::Value) -> serde_json::Value {
    let mut names = json!({ "found": [], "absent": [], "missing": [], "listed": false });
    names[field] = value;
    json!({ "names": names, "classes": [] })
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
    let design = system("tokens", STYLES, SCRIPT);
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
    let error = check("Demo.Row", json!({ "names": null, "classes": [] })).unwrap_err();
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

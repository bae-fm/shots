use super::*;
use crate::design::tests::system;
use serde_json::json;

const SCRIPT: &str = r#"/* @ds-bundle: {"namespace":"Demo"} */
(function () {
  function Row(props) { return React.createElement('div', { className: 'row' }, props.label); }
  function Card() { return React.createElement('div', { className: 'card' }); }
  window.Demo = Object.assign({}, { Row: Row, Card: Card });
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

#[test]
fn a_design_system_that_does_not_parse_is_each_page_s_part_whole() {
    for design in [
        system("tokens", STYLES, "window.Demo = {};"),
        system("tokens", ".row {", SCRIPT),
    ] {
        let texts = ["Demo.Row".to_string()];
        let sources = Sources::of(&design);
        assert_eq!(sources.reached(&texts).design(), design);
        assert_eq!(sources.reached(&texts).watched(), design);
    }
}

/// What a page recorded that computed no name and draws no class, with <field>
/// set to <value>.
fn recorded(field: &str, value: serde_json::Value) -> serde_json::Value {
    let mut recorded = json!({
        "found": [], "absent": [], "missing": [], "listed": false, "classes": [],
    });
    recorded[field] = value;
    recorded
}

#[test]
fn a_page_that_finds_what_its_files_name_passes() {
    for (field, names) in [
        ("found", json!(["Row", "toString"])),
        ("absent", json!(["label"])),
        ("classes", json!(["row", "sc-host-x"])),
    ] {
        check("Demo.Row", recorded(field, names)).unwrap();
    }
}

#[test]
fn a_page_that_computes_a_name_its_part_may_lack_fails_with_the_name() {
    for (field, name) in [
        ("found", "Card"),
        ("absent", "gear"),
        ("missing", "Gone"),
        ("classes", "card"),
        // A word of the runtime's script that is no class of its own.
        ("classes", "canvas"),
    ] {
        let error = check("Demo.Row", recorded(field, json!([name]))).unwrap_err();
        assert!(
            error.contains(&format!("the names {name},")),
            "{field}: {error}"
        );
    }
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

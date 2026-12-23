use super::*;
use crate::part::words;

fn said(page: &str) -> Words<'_> {
    let mut said = Words::default();
    for word in words::of(page) {
        said.say(word);
    }
    said
}

fn reached(css: &str, page: &str) -> String {
    let styles = Styles {
        tokens: Style::read("").unwrap(),
        bundle: Style::read(css).unwrap(),
    };
    styles.reached(&said(page)).bundle_css
}

#[test]
fn a_rule_stays_when_a_page_can_have_the_classes_of_one_of_its_selectors() {
    let css =
        ".row { top: 0 }\n.row .cell { top: 1px }\n.cell, .row { top: 2px }\n.cell { top: 3px }\n";
    assert_eq!(
        reached(css, "row"),
        ".row { top: 0 }\n.cell, .row { top: 2px }\n"
    );
}

#[test]
fn a_rule_that_needs_no_class_stays() {
    let css =
        ":root { top: 0 }\nbutton:not(.off):hover { top: 1px }\n@keyframes a { to { top: 2px } }\n";
    assert_eq!(reached(css, ""), css);
}

#[test]
fn a_class_that_a_state_or_another_element_goes_with_is_still_needed() {
    let css = ".row:hover { top: 0 }\nli.cell > b::before { top: 1px }\n[data-a=\".row\"] b { top: 2px }\n";
    assert_eq!(
        reached(css, "row"),
        ".row:hover { top: 0 }\n[data-a=\".row\"] b { top: 2px }\n"
    );
}

#[test]
fn a_condition_stays_with_the_rules_inside_it_that_stay() {
    let css = "@media print { .row { top: 0 } .cell { top: 1px } }\n@media print { .cell { top: 2px } }\n";
    let kept = reached(css, "row");
    assert!(kept.contains("@media print"), "{kept}");
    assert!(kept.contains(".row { top: 0 }"), "{kept}");
    assert!(!kept.contains("cell"), "{kept}");
    assert_eq!(kept.matches("@media").count(), 1, "{kept}");
}

#[test]
fn a_comment_is_no_part_of_the_sheet() {
    assert_eq!(
        reached("/* a */ .row { /* b */top: 0 }\n", "row"),
        reached(".row { top: 0 }\n", "row")
    );
}

#[test]
fn a_reached_sheet_reads_as_itself() {
    let css = "/* a */ .row { top: 0 }\n@media print { .row { top: 0 } .cell { top: 1px } }\n";
    let once = reached(css, "row");
    assert_eq!(reached(&once, "row"), once);
}

#[test]
fn a_sheet_with_a_syntax_error_is_refused_with_its_line() {
    let error = Style::read(".row { top: 0 }\n.cell { top: 0 ").unwrap_err();
    assert!(error.contains("line 2"), "{error}");
}

#[test]
fn a_selector_list_keeps_the_selectors_that_a_page_can_match() {
    assert_eq!(
        matching(".row,.cell > b, svg:not(.off)", &said("row")).as_deref(),
        Some(".row,svg:not(.off)")
    );
}

#[test]
fn a_selector_list_that_a_page_can_match_whole_stays_as_it_is_written() {
    assert_eq!(
        matching(".row > .cell, b", &said("row cell")).as_deref(),
        Some(".row > .cell, b")
    );
}

#[test]
fn a_selector_list_that_a_page_can_match_none_of_is_none() {
    assert_eq!(matching(".row .cell, .card", &said("row")), None);
}

#[test]
fn a_selector_that_needs_a_class_of_the_runtime_stays() {
    assert_eq!(matching(".sc-host", &said("")).as_deref(), Some(".sc-host"));
}

use super::*;

/// The script <code> under the header of a design system whose namespace is
/// `Demo`.
fn script(code: &str) -> Script {
    let header = r#"/* @ds-bundle: {"format":4,"namespace":"Demo","components":[]} */"#;
    Script::read(&format!("{header}\n{code}")).unwrap()
}

/// What stays of <code> for a page that writes <page> and reaches no code that
/// lists keys.
fn kept(code: &str, page: &str) -> String {
    let script = script(code);
    let kept = script.reach(words::of(page));
    assert!(!kept.whole);
    kept.text()
}

/// Whether each unit of <code> stays because a page that writes <page> reaches
/// code that lists keys.
fn whole(code: &str, page: &str) -> bool {
    script(code).reach(words::of(page)).whole
}

/// Two components, one of which draws a third.
const COMPONENTS: &str = "(function () {
  var h = React.createElement;
  function Text(props) { return h('b', null, props.value); }
  function Row(props) { return h('div', null, h(Text, props)); }
  function Card(props) { return h('p', null, 'card'); }
  window.Demo = Object.assign(window.Demo || {}, { Row: Row, Card: Card });
})();";

/// The script of a page that names `Row`, before and after an edit of
/// `COMPONENTS` that puts <to> in place of <from>.
fn row_before_and_after(from: &str, to: &str) -> [String; 2] {
    let edited = COMPONENTS.replace(from, to);
    assert_ne!(edited, COMPONENTS);
    [COMPONENTS, &edited].map(|code| kept(code, "Demo.Row"))
}

#[test]
fn an_edit_of_a_component_that_a_page_does_not_reach_leaves_its_script_as_it_was() {
    let [before, after] = row_before_and_after("'card'", "'a card'");
    assert_eq!(after, before);
}

#[test]
fn a_new_name_of_a_component_that_a_page_does_not_reach_leaves_its_script_as_it_was() {
    let [before, after] = row_before_and_after("Card", "Tile");
    assert_eq!(after, before);
}

#[test]
fn a_comment_leaves_a_page_s_script_as_it_was() {
    let [before, after] =
        row_before_and_after("  function Card", "  // Draws a card.\n\n  function Card");
    assert_eq!(after, before);
}

#[test]
fn a_new_component_leaves_the_script_of_a_page_that_does_not_reach_it_as_it_was() {
    let [before, after] =
        row_before_and_after("  window", "  function New() { return null; }\n  window");
    assert_eq!(after, before);
}

#[test]
fn a_new_entry_leaves_the_script_of_a_page_that_does_not_reach_it_as_it_was() {
    let [before, after] = row_before_and_after("Card: Card", "Card: Card, New: Card");
    assert_eq!(after, before);
}

#[test]
fn an_edit_of_a_component_that_a_page_names_changes_its_script() {
    let [before, after] = row_before_and_after("'div'", "'section'");
    assert_ne!(after, before);
}

#[test]
fn an_edit_of_a_component_that_a_page_reaches_through_another_changes_its_script() {
    let [before, after] = row_before_and_after("'b'", "'i'");
    assert_ne!(after, before);
}

#[test]
fn a_component_that_stays_keeps_the_names_it_has_and_no_other_component() {
    let named = COMPONENTS.replace("Card: Card", "Card: Card, Text: Text, Words: Text");
    let row = kept(&named, "Demo.Row");
    assert!(row.contains("Row: Row, Text: Text, Words: Text}"), "{row}");
    assert!(!row.contains("Card"), "{row}");
    // `MacText` names what `P.Text` of the row finds.
    let named = PLATFORM
        .replace(
            "MacCard = MAC.Card",
            "MacCard = MAC.Card, MacText = MAC.Text",
        )
        .replace("MacCard: MacCard", "MacCard: MacCard, MacText: MacText");
    let row = kept(&named, "Demo.MacRow");
    assert!(
        row.contains("var MacRow = MAC.Row, MacText = MAC.Text;"),
        "{row}"
    );
    assert!(row.contains("{MacRow: MacRow, MacText: MacText}"), "{row}");
    assert!(!row.contains("Card"), "{row}");
    let card = kept(&named, "Demo.MacCard");
    assert!(!card.contains("Text"), "{card}");
}

/// Components that functions make for a platform, which find each other by
/// the platform's keys.
const PLATFORM: &str = "(function () {
  function parts(P, made) {
    Object.keys(made).forEach(function (name) {
      var draw = made[name];
      P[name] = P.face ? function (props) { return wrap(draw(props)); } : draw;
    });
  }
  function wrap(drawn) { return drawn; }
  function controls(P) {
    function Text(props) { return props.value; }
    function Row(props) { return h(P.Text, props); }
    function Card() { return 'card'; }
    return { Text: Text, Row: Row, Card: Card };
  }
  var MAC = { face: null };
  parts(MAC, controls(MAC));
  var MacRow = MAC.Row, MacCard = MAC.Card;
  window.Demo = Object.assign({}, { MacRow: MacRow, MacCard: MacCard });
})();";

#[test]
fn a_component_is_reached_through_the_keys_of_an_object_that_a_loop_fills() {
    let before = kept(PLATFORM, "Demo.MacRow");
    assert!(before.contains("props.value"), "{before}");
    assert!(!before.contains("Card"), "{before}");
    let of_card = PLATFORM.replace("'card'", "'a card'");
    assert_eq!(kept(&of_card, "Demo.MacRow"), before);
    let of_text = PLATFORM.replace("props.value", "props.text");
    assert_ne!(kept(&of_text, "Demo.MacRow"), before);
}

/// Checks that a page that reaches a component with <code> has the whole
/// script, and that a page that does not reach the component has a part.
fn check_that_it_lists(code: &str) {
    let edited = COMPONENTS.replace(
        "return h('p', null, 'card');",
        &format!("{code} return null;"),
    );
    assert!(whole(&edited, "Demo.Card"));
    assert!(!whole(&edited, "Demo.Row"));
}

#[test]
fn object_keys_can_list_keys() {
    check_that_it_lists("Object.keys(props).map(h);");
}

#[test]
fn object_entries_can_list_keys() {
    check_that_it_lists("Object.entries(props);");
}

#[test]
fn a_for_in_loop_can_list_keys() {
    check_that_it_lists("for (var key in props) h(key);");
}

#[test]
fn another_name_for_object_can_list_keys() {
    check_that_it_lists("var all = Object; all.keys(props);");
}

#[test]
fn reflect_can_list_keys() {
    check_that_it_lists("Reflect.ownKeys(props);");
}

#[test]
fn has_own_property_can_list_keys() {
    check_that_it_lists("props.hasOwnProperty(props.name);");
}

#[test]
fn eval_can_list_keys() {
    check_that_it_lists("eval(props.code);");
}

#[test]
fn a_loop_over_keys_that_copies_nothing_can_list_keys() {
    check_that_it_lists("Object.keys(props).forEach(function (key) { h(key); });");
}

#[test]
fn a_loop_over_keys_that_calls_a_function_can_list_keys() {
    check_that_it_lists(
        "Object.keys(props).forEach(function (key) { out[key] = h(props[key]); });",
    );
}

#[test]
fn a_loop_over_keys_that_names_its_object_again_can_list_keys() {
    check_that_it_lists(
        "Object.keys(props).forEach(function (key) { var props = other[key]; out[key] = props[key]; });",
    );
}

#[test]
fn another_name_for_has_own_can_list_keys() {
    check_that_it_lists("var has = Object.hasOwn; has(props, props.name);");
}

#[test]
fn a_call_of_has_own_through_another_function_can_list_keys() {
    check_that_it_lists("Object.hasOwn.call(null, props, props.name);");
}

#[test]
fn has_own_of_spread_arguments_can_list_keys() {
    check_that_it_lists("Object.hasOwn(props, ...props.names);");
}

/// A table that code only looks up in, and one that it passes on.
const TABLES: &str = "(function () {
  var ICONS = { gear: 'M1', 'gear:bold': 'M2', heart: 'M3' };
  var WORDS = { gear: 'Settings', heart: 'Love' };
  function Icon(props) { return h('path', { d: ICONS[props.name + props.weight] }); }
  function Words() { return h(List, WORDS); }
  window.Demo = Object.assign({}, { Icon: Icon, Words: Words });
})();";

#[test]
fn a_table_keeps_the_entries_whose_words_the_page_writes() {
    let icon = kept(TABLES, "Demo.Icon name='gear'");
    assert!(icon.contains("M1"), "{icon}");
    for other in ["M2", "M3", "bold", "heart", "WORDS"] {
        assert!(!icon.contains(other), "{other}: {icon}");
    }
    let bold = kept(TABLES, "Demo.Icon name='gear' weight=':bold'");
    assert!(bold.contains("M2"), "{bold}");
}

#[test]
fn a_table_that_code_does_more_with_than_look_up_keeps_each_entry() {
    let words = kept(TABLES, "Demo.Words");
    assert!(
        words.contains("Settings") && words.contains("Love"),
        "{words}"
    );
    let filled = TABLES.replace(
        "function Icon(props) {",
        "function Icon(props) { ICONS.x = 1;",
    );
    let icon = kept(&filled, "Demo.Icon");
    assert!(icon.contains("M3"), "{icon}");
}

#[test]
fn a_watched_script_records_each_key_that_code_computes() {
    let script = script(TABLES);
    let watched = script.reach(words::of("Demo.Icon")).watched();
    assert!(
        watched.contains(
            "__shotsPart.from(ICONS)[__shotsPart.reads(\"ICONS\", (props.name + props.weight))]"
        ),
        "{watched}"
    );
    let read = "(function () { function A(o, k) { return k in o || Object.hasOwn(o, k) || o[k] || o['b']; } A(); })();";
    let read = self::script(read);
    let watched = read.reach(words::of("")).watched();
    assert_eq!(
        watched.matches("__shotsPart.asks(null, (k))").count(),
        2,
        "{watched}"
    );
    assert!(
        watched.contains("__shotsPart.from(o)[__shotsPart.reads(null, (k))]"),
        "{watched}"
    );
    assert!(watched.contains("o['b']"), "{watched}");
}

#[test]
fn a_page_s_part_lacks_the_entries_left_out_of_the_objects_that_stay() {
    let lacks = |code: &str, page: &str, key: &str| script(code).reach(words::of(page)).lacks(key);
    assert!(lacks(TABLES, "Demo.Icon gear", "heart"));
    assert!(lacks(TABLES, "Demo.Icon gear", "gear:bold"));
    assert!(!lacks(TABLES, "Demo.Icon gear", "gear"));
    assert!(!lacks(TABLES, "Demo.Icon gear", "star"));
    // An entry that a call makes stays, as the call runs with the code around it.
    let made = PLATFORM.replace("Card: Card };", "Card: made() };");
    assert!(lacks(PLATFORM, "Demo.MacRow", "Card"));
    assert!(!lacks(&made, "Demo.MacRow", "Card"));
}

#[test]
fn a_watched_loop_that_copies_entries_records_none_of_them() {
    let script = script(PLATFORM);
    let watched = script.reach(words::of("Demo.MacRow")).watched();
    assert!(watched.contains("var draw = made[name];"), "{watched}");
    assert!(!watched.contains(RECORDER), "{watched}");
}

#[test]
fn a_watched_loop_that_copies_entries_records_the_keys_it_looks_up_in_another_object() {
    let script = script(&PLATFORM.replace("var draw = made[name];", "var draw = OTHERS[name];"));
    let watched = script.reach(words::of("Demo.MacRow")).watched();
    assert!(watched.contains("__shotsPart.from(OTHERS)["), "{watched}");
}

/// Checks that the script of a page that writes <page>, taken from the script
/// of a group whose pages write <group>, is the one taken from <code>.
fn check_a_page_of_a_group(code: &str, group: &str, page: &str) {
    assert_eq!(kept(&kept(code, group), page), kept(code, page));
}

#[test]
fn a_page_s_script_is_the_same_from_a_group_s_with_another_component() {
    check_a_page_of_a_group(COMPONENTS, "Demo.Row Demo.Card", "Demo.Card");
}

#[test]
fn a_page_s_script_is_the_same_from_a_group_s_with_another_component_of_a_platform() {
    check_a_page_of_a_group(PLATFORM, "Demo.MacRow Demo.MacCard", "Demo.MacCard");
}

#[test]
fn a_page_s_script_is_the_same_from_a_group_s_when_it_reaches_a_part_of_a_platform() {
    check_a_page_of_a_group(PLATFORM, "Demo.MacRow Demo.MacCard", "Demo.MacRow");
}

#[test]
fn a_page_s_script_is_the_same_from_a_group_s_with_another_table() {
    check_a_page_of_a_group(TABLES, "Demo.Icon Demo.Words gear", "Demo.Icon gear");
}

#[test]
fn a_page_s_script_is_the_same_from_a_group_s_with_what_calls_and_statements_set() {
    check_a_page_of_a_group(
        KEEPING,
        "Demo.Row Demo.Card Demo.SheetCode Demo.preview over",
        "Demo.Row",
    );
}

#[test]
fn a_page_s_script_is_the_same_from_a_group_s_with_an_entry_the_page_does_not_name() {
    check_a_page_of_a_group(TABLES, "Demo.Icon gear", "Demo.Icon");
}

/// A row, and a card that only statements and calls name: a property set on
/// it, an entry and a variable set to calls with it, and a property of the
/// namespace.
const KEEPING: &str = "(function () {
  var h = React.createElement;
  function Row(props) { return h('div', { over: props.type.over }); }
  function Card() { return h('p', null, 'card'); }
  function Sheet() { return h('p', null, 'sheet'); }
  function Tile() { return h('p', null, 'tile'); }
  function Pane() { return h('p', null, 'pane'); }
  function Coded(Face) { return function () { return h(Face); }; }
  Card.over = true;
  var TileSpinner = Coded(Tile);
  window.Demo = Object.assign({}, { Row: Row, Card: Card, SheetCode: Coded(Sheet), TileSpinner: TileSpinner });
  window.Demo.preview = Pane;
})();";

fn check_that_an_edit_leaves_a_row_as_it_was(from: &str) {
    let edited = KEEPING.replace(from, "'other'");
    assert_ne!(edited, KEEPING);
    assert_eq!(kept(&edited, "Demo.Row"), kept(KEEPING, "Demo.Row"));
}

#[test]
fn an_edit_of_a_component_that_a_set_property_names_leaves_a_page_s_script() {
    check_that_an_edit_leaves_a_row_as_it_was("'card'");
}

#[test]
fn an_edit_of_a_component_that_an_entry_set_to_a_call_names_leaves_a_page_s_script() {
    check_that_an_edit_leaves_a_row_as_it_was("'sheet'");
}

#[test]
fn an_edit_of_a_component_that_a_variable_set_to_a_call_names_leaves_a_page_s_script() {
    check_that_an_edit_leaves_a_row_as_it_was("'tile'");
}

#[test]
fn an_edit_of_a_component_that_a_property_of_the_namespace_names_leaves_a_page_s_script() {
    check_that_an_edit_leaves_a_row_as_it_was("'pane'");
}

#[test]
fn a_property_stays_when_its_object_stays_and_the_page_writes_its_key() {
    let row = kept(KEEPING, "Demo.Row");
    let card = kept(KEEPING, "Demo.Card over");
    assert!(card.contains("Card.over = true;"), "{card}");
    assert!(!row.contains("Card.over"), "{row}");
}

#[test]
fn an_entry_set_to_a_call_stays_when_the_page_writes_its_key() {
    let code = kept(KEEPING, "Demo.SheetCode");
    assert!(code.contains("SheetCode: Coded(Sheet)"), "{code}");
    assert!(code.contains("'sheet'"), "{code}");
}

#[test]
fn a_variable_set_to_a_call_stays_when_code_that_stays_uses_its_name() {
    let spinner = kept(KEEPING, "Demo.TileSpinner");
    assert!(
        spinner.contains("var TileSpinner = Coded(Tile);"),
        "{spinner}"
    );
}

#[test]
fn a_property_of_the_namespace_stays_when_the_page_writes_its_key() {
    let preview = kept(KEEPING, "Demo.preview");
    assert!(preview.contains("window.Demo.preview = Pane;"), "{preview}");
}

/// Checks that a variable set to a call of `Make`, whose body is <body>,
/// stays in a page that reaches neither it nor what it names.
fn check_that_the_call_stays(body: &str) {
    let code = format!(
        "(function () {{
  var made = [];
  function Card() {{ return 'card'; }}
  function Make(x) {{ {body} }}
  var CardMade = Make(Card);
}})();"
    );
    let kept = kept(&code, "");
    assert!(kept.contains("Make(Card)"), "{kept}");
}

#[test]
fn a_call_of_a_function_that_sets_a_variable_outside_it_stays() {
    check_that_the_call_stays("made = x; return x;");
}

#[test]
fn a_call_of_a_function_that_sets_a_property_stays() {
    check_that_the_call_stays("x.made = true; return x;");
}

#[test]
fn a_call_of_a_function_that_calls_a_method_that_changes_its_object_stays() {
    check_that_the_call_stays("made.push(x); return x;");
}

#[test]
fn a_call_of_a_function_that_calls_a_function_of_the_browser_stays() {
    check_that_the_call_stays("setTimeout(x); return x;");
}

#[test]
fn a_call_of_a_function_that_calls_a_hook_stays() {
    check_that_the_call_stays("React.useEffect(x); return x;");
}

#[test]
fn a_call_of_a_function_that_calls_one_that_changes_something_stays() {
    check_that_the_call_stays("function add() { made = x; } add(); return x;");
}

#[test]
fn a_call_of_a_function_that_only_makes_a_value_is_left_out() {
    let code = "(function () {
  var h = React.createElement;
  function Card() { return 'card'; }
  function name(x) { var long = String(x).toUpperCase(); long = long.slice(1); return long; }
  function Make(x) { return h(x, { name: name('card'), size: Math.max(1, 2) }); }
  var CardMade = Make(Card);
})();";
    let kept = kept(code, "");
    assert!(!kept.contains("card"), "{kept}");
}

#[test]
fn a_property_of_a_literal_that_a_call_fills_in_part_stays_when_the_literal_is_passed_on() {
    let code = "(function () {
  function size(n) { return n + 'px'; }
  var base = { width: size(2) };
  base.color = 'red';
  function Card() { return React.createElement('p', { style: base }); }
  window.Demo = Object.assign({}, { Card: Card });
})();";
    let card = kept(code, "Demo.Card");
    assert!(card.contains("base.color = 'red';"), "{card}");
}

#[test]
fn a_property_that_react_reads_by_itself_stays_with_its_object() {
    let code = KEEPING.replace("Card.over = true;", "Card.defaultProps = { over: 1 };");
    let card = kept(&code, "Demo.Card");
    assert!(card.contains("Card.defaultProps"), "{card}");
}

#[test]
fn a_property_of_an_object_that_a_call_gives_stays() {
    let code = "(function () {
  function shared() { return window; }
  var page = shared();
  page.title = 'card';
})();";
    let kept = kept(code, "");
    assert!(kept.contains("page.title = 'card';"), "{kept}");
}

#[test]
fn a_page_s_part_lacks_a_property_that_is_left_out() {
    let lacks = |page: &str, key: &str| script(KEEPING).reach(words::of(page)).lacks(key);
    assert!(lacks("Demo.Card", "over"));
    assert!(!lacks("Demo.Card over", "over"));
    assert!(lacks("Demo.Row", "preview"));
}

#[test]
fn statements_that_a_line_break_ends_stay_apart_without_what_was_between_them() {
    let code = "(function () {
  var made = 1
  setUp()
  function Unused() {}
  ;[made].forEach(draw)
  function Other() {}
  (function () { draw(2) })()
})()";
    let kept = kept(code, "");
    assert!(kept.contains("setUp();\n"), "{kept}");
    assert!(kept.contains("[made].forEach(draw);\n"), "{kept}");
}

#[test]
fn a_script_without_the_header_or_with_a_syntax_error_is_refused() {
    assert!(Script::read("window.Demo = {};").is_err());
    let error = Script::read("/* @ds-bundle: {\"namespace\":\"Demo\"} */\nvar a = ;").unwrap_err();
    assert!(error.contains("line 2"), "{error}");
}

use super::*;

/// The script <code> under the header of a design system whose namespace is
/// `Demo`.
fn script(code: &str) -> Script {
    let header = r#"/* @ds-bundle: {"format":4,"namespace":"Demo","components":[]} */"#;
    Script::read(&format!("{header}\n{code}")).unwrap()
}

/// What stays of <code> for a page that writes <page>.
fn kept(code: &str, page: &str) -> Option<String> {
    let script = script(code);
    let kept = script.reach(words::of(page))?;
    Some(kept.text())
}

/// Two components, one of which draws a third.
const COMPONENTS: &str = "(function () {
  var h = React.createElement;
  function Text(props) { return h('b', null, props.value); }
  function Row(props) { return h('div', null, h(Text, props)); }
  function Card(props) { return h('p', null, 'card'); }
  window.Demo = Object.assign(window.Demo || {}, { Row: Row, Card: Card });
})();";

#[test]
fn an_edit_of_a_component_that_a_page_does_not_reach_leaves_its_script_as_it_was() {
    let before = kept(COMPONENTS, "Demo.Row").unwrap();
    for (from, to) in [
        ("'card'", "'a card'"),
        ("Card", "Tile"),
        ("  function Card", "  // Draws a card.\n\n  function Card"),
        ("  window", "  function New() { return null; }\n  window"),
        ("Card: Card", "Card: Card, New: Card"),
    ] {
        let edited = COMPONENTS.replace(from, to);
        assert_ne!(edited, COMPONENTS, "{from}");
        assert_eq!(kept(&edited, "Demo.Row").unwrap(), before, "{from}");
    }
}

#[test]
fn an_edit_of_a_component_that_a_page_reaches_changes_its_script() {
    let before = kept(COMPONENTS, "Demo.Row").unwrap();
    for (from, to) in [("'div'", "'section'"), ("'b'", "'i'")] {
        let edited = COMPONENTS.replace(from, to);
        assert_ne!(kept(&edited, "Demo.Row").unwrap(), before, "{from}");
    }
}

#[test]
fn a_component_that_stays_keeps_the_names_it_has_and_no_other_component() {
    let named = COMPONENTS.replace("Card: Card", "Card: Card, Text: Text, Words: Text");
    let row = kept(&named, "Demo.Row").unwrap();
    assert!(row.contains("Row: Row, Text: Text, Words: Text}"), "{row}");
    assert!(!row.contains("Card"), "{row}");
    // `MacText` names what `P.Text` of the row finds.
    let named = PLATFORM
        .replace(
            "MacCard = MAC.Card",
            "MacCard = MAC.Card, MacText = MAC.Text",
        )
        .replace("MacCard: MacCard", "MacCard: MacCard, MacText: MacText");
    let row = kept(&named, "Demo.MacRow").unwrap();
    assert!(
        row.contains("var MacRow = MAC.Row, MacText = MAC.Text;"),
        "{row}"
    );
    assert!(row.contains("{MacRow: MacRow, MacText: MacText}"), "{row}");
    assert!(!row.contains("Card"), "{row}");
    let card = kept(&named, "Demo.MacCard").unwrap();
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
    let before = kept(PLATFORM, "Demo.MacRow").unwrap();
    assert!(before.contains("props.value"), "{before}");
    assert!(!before.contains("Card"), "{before}");
    let of_card = PLATFORM.replace("'card'", "'a card'");
    assert_eq!(kept(&of_card, "Demo.MacRow").unwrap(), before);
    let of_text = PLATFORM.replace("props.value", "props.text");
    assert_ne!(kept(&of_text, "Demo.MacRow").unwrap(), before);
}

#[test]
fn a_page_that_reaches_code_that_lists_keys_has_no_part() {
    let listing = |code: &str| {
        COMPONENTS.replace(
            "return h('p', null, 'card');",
            &format!("{code} return null;"),
        )
    };
    for code in [
        "Object.keys(props).map(h);",
        "Object.entries(props);",
        "for (var key in props) h(key);",
        "var all = Object; all.keys(props);",
        "Reflect.ownKeys(props);",
        "props.hasOwnProperty(props.name);",
        "eval(props.code);",
        "Object.keys(props).forEach(function (key) { h(key); });",
        "Object.keys(props).forEach(function (key) { out[key] = h(props[key]); });",
    ] {
        let edited = listing(code);
        assert!(kept(&edited, "Demo.Card").is_none(), "{code}");
        assert!(kept(&edited, "Demo.Row").is_some(), "{code}");
    }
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
    let icon = kept(TABLES, "Demo.Icon name='gear'").unwrap();
    assert!(icon.contains("M1"), "{icon}");
    for other in ["M2", "M3", "bold", "heart", "WORDS"] {
        assert!(!icon.contains(other), "{other}: {icon}");
    }
    let bold = kept(TABLES, "Demo.Icon name='gear' weight=':bold'").unwrap();
    assert!(bold.contains("M2"), "{bold}");
}

#[test]
fn a_table_that_code_does_more_with_than_look_up_keeps_each_entry() {
    let words = kept(TABLES, "Demo.Words").unwrap();
    assert!(
        words.contains("Settings") && words.contains("Love"),
        "{words}"
    );
    let filled = TABLES.replace(
        "function Icon(props) {",
        "function Icon(props) { ICONS.x = 1;",
    );
    let icon = kept(&filled, "Demo.Icon").unwrap();
    assert!(icon.contains("M3"), "{icon}");
}

#[test]
fn a_watched_script_records_each_key_that_code_computes() {
    let script = script(TABLES);
    let watched = script.reach(words::of("Demo.Icon")).unwrap().watched();
    assert!(
        watched.contains(
            "__shotsPart.from(ICONS)[__shotsPart.reads(true, (props.name + props.weight))]"
        ),
        "{watched}"
    );
    let read = "(function () { function A(o, k) { return k in o || Object.hasOwn(o, k) || o[k] || o['b']; } A(); })();";
    let read = self::script(read);
    let watched = read.reach(words::of("")).unwrap().watched();
    assert_eq!(
        watched.matches("__shotsPart.asks(false, (k))").count(),
        2,
        "{watched}"
    );
    assert!(
        watched.contains("__shotsPart.from(o)[__shotsPart.reads(false, (k))]"),
        "{watched}"
    );
    assert!(watched.contains("o['b']"), "{watched}");
}

#[test]
fn a_page_s_part_lacks_the_entries_left_out_of_the_objects_that_stay() {
    let lacks =
        |code: &str, page: &str, key: &str| script(code).reach(words::of(page)).unwrap().lacks(key);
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
    let watched = script.reach(words::of("Demo.MacRow")).unwrap().watched();
    assert!(watched.contains("var draw = made[name];"), "{watched}");
    assert!(!watched.contains(RECORDER), "{watched}");
}

/// A group's part has what each scene of the group draws with, and the
/// scene's own part taken from it is the one taken from the whole script.
#[test]
fn a_page_s_script_is_the_same_from_the_whole_script_and_from_a_group_s() {
    for (code, group, page) in [
        (COMPONENTS, "Demo.Row Demo.Card", "Demo.Card"),
        (PLATFORM, "Demo.MacRow Demo.MacCard", "Demo.MacCard"),
        (PLATFORM, "Demo.MacRow Demo.MacCard", "Demo.MacRow"),
        (TABLES, "Demo.Icon Demo.Words gear", "Demo.Icon gear"),
        (TABLES, "Demo.Icon gear", "Demo.Icon"),
    ] {
        let of_group = kept(code, group).unwrap();
        let again = Script::read(&of_group).unwrap();
        assert_eq!(
            again.reach(words::of(page)).unwrap().text(),
            kept(code, page).unwrap(),
            "{page} of {group}"
        );
    }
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
    let kept = kept(code, "").unwrap();
    assert!(kept.contains("setUp();\n"), "{kept}");
    assert!(kept.contains("[made].forEach(draw);\n"), "{kept}");
}

#[test]
fn a_script_without_the_header_or_with_a_syntax_error_is_refused() {
    assert!(Script::read("window.Demo = {};").is_err());
    let error = Script::read("/* @ds-bundle: {\"namespace\":\"Demo\"} */\nvar a = ;").unwrap_err();
    assert!(error.contains("line 2"), "{error}");
}

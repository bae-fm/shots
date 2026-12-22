use super::*;
use crate::names::Apps;

/// The components of the design system of these tests. `Pick` draws the
/// component that its `kind` and its `size` name together.
const SCRIPT: &str = r#"/* @ds-bundle: {"namespace":"Demo"} */
(function () {
  function Text(props) { return React.createElement('b', { className: 'text' }, props.value); }
  function Row(props) { return React.createElement('div', { className: 'row' }, React.createElement(Text, props)); }
  function BigRow() { return React.createElement('p', { className: 'big' }, 'big'); }
  function Pick(props) { return React.createElement(window.Demo[props.kind + props.size]); }
  var ICONS = { gear: 'M0 0h9v9z', heart: 'M0 0h5v5z' };
  function Icon(props) {
    return React.createElement('svg', null, React.createElement('path', { d: ICONS[props.name.toLowerCase()] }));
  }
  function made(drawn) { return function () { return drawn; }; }
  function parts() { return { Made: made('made'), Row: Row }; }
  var MAC = {};
  function copy(to, from) {
    Object.keys(from).forEach(function (name) { to[name] = from[name]; });
  }
  copy(MAC, parts());
  window.Demo = Object.assign({}, { Row: Row, BigRow: BigRow, Pick: Pick, Icon: Icon, Label: Text, MacMade: MAC.Made });
})();"#;

const STYLES: &str = "body { margin: 0 }\n.row { padding: 8px; background: #123 }\n.text { color: #fff }\n.big { color: red }\n";

/// Draws the board `mac.a.b`, whose content is <content>, beside the board
/// `mac.a.c`, which names `BigRow`, with the components of <script>. Returns
/// the picture and the element list of `mac.a.b`.
fn draw(content: &str, script: &str) -> Result<(Vec<u8>, String), String> {
    let boards = [("mac.a.b", content), ("mac.a.c", BIG_ROW)];
    let pages = boards.map(|(name, content)| (name, format!("<x-dc>{content}</x-dc>")));
    let root = fixture::tree(&pages.each_ref().map(|(name, page)| (*name, page.as_str())));
    fixture::write(
        root.path(),
        "design/mocks/canvas.json",
        r#"{"boards":{"mac.a.b.dc.html":{"w":200,"h":100},"mac.a.c.dc.html":{"w":200,"h":100}}}"#,
    );
    let design = DesignSystem {
        bundle_js: script.to_string(),
        bundle_css: STYLES.to_string(),
        ..fixture::design()
    };
    let names = ["mac.a.b", "mac.a.c"].map(|name| Name::parse(name, &Apps::default()).unwrap());
    let scales: Scales = names.iter().map(|name| (name.clone(), 1.0)).collect();
    let out = tempfile::tempdir().unwrap();
    Drawer {
        tree: Tree {
            root: root.path(),
            design: &design,
            runtime: boards::runtime::newest().text,
        },
        settings: &Settings::default(),
        previews: &Previews::of(root.path()).unwrap(),
        folders: &fixture::folders(),
        pages: Pages::OfHost,
    }
    .boards(&names, &scales, out.path())?;
    let list = std::fs::read_to_string(out.path().join("mac.a.b.json")).unwrap();
    Ok((std::fs::read(out.path().join("mac.a.b.png")).unwrap(), list))
}

const BIG_ROW: &str = r#"<x-import component-from-global-scope="Demo.BigRow"></x-import>"#;

const ROW: &str = r#"<x-import component-from-global-scope="Demo.Row" value="a row"></x-import>"#;

#[test]
fn a_board_draws_from_its_part_what_it_draws_from_the_whole_design_system() {
    let made = r#"<x-import component-from-global-scope="Demo.MacMade"></x-import>"#;
    let content = format!("{ROW}{made}");
    let of_part = draw(&content, SCRIPT).unwrap();
    // A script that lists the keys of an object is each board's part whole.
    let whole = SCRIPT.replace("  window.Demo", "  Object.keys({});\n  window.Demo");
    assert_eq!(draw(&content, &whole).unwrap(), of_part);
    assert!(of_part.1.contains("a row"), "{}", of_part.1);
    // `Row` draws its text with a component that no board names.
    assert!(of_part.1.contains("\"Label\""), "{}", of_part.1);
}

#[test]
fn a_board_that_computes_the_name_of_a_component_fails_with_the_name() {
    let picking =
        r#"<x-import component-from-global-scope="Demo.Pick" kind="Big" size="Row"></x-import>"#;
    let failed = draw(picking, SCRIPT).unwrap_err();
    assert!(failed.contains("mac.a.b"), "{failed}");
    assert!(failed.contains("the names BigRow"), "{failed}");
}

#[test]
fn a_board_that_computes_the_key_of_a_table_s_entry_fails_with_the_key() {
    let icon = |name: &str| {
        let icon = r#"<x-import component-from-global-scope="Demo.Icon" name="NAME"></x-import>"#;
        draw(&icon.replace("NAME", name), SCRIPT)
    };
    icon("gear").unwrap();
    let failed = icon("Gear").unwrap_err();
    assert!(failed.contains("the names gear,"), "{failed}");
}

#[test]
fn a_board_that_draws_a_component_the_design_system_lacks_fails() {
    let failed = draw(&ROW.replace("Demo.Row", "Demo.Gone"), SCRIPT).unwrap_err();
    assert!(failed.contains("lacks: Gone"), "{failed}");
}

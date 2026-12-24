use super::*;
use crate::names::Apps;
use crate::render::chrome::Pages;

/// The components of the design system of these tests. `Pick` draws the
/// component that its `kind` and its `size` name together, `Icons` reads each
/// entry of `ICONS`, and `Listing` lists the names of its props.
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
  function Icons() { return React.createElement('i', null, JSON.stringify(ICONS)); }
  function Listing(props) { return React.createElement('i', null, Object.keys(props).join()); }
  function Tinted() { return React.createElement('i', { style: { color: 'var(--' + 'TEXT-PRIMARY'.toLowerCase() + ')' } }, 'tinted'); }
  function Smoothing() { return React.createElement('i', null, 'smoothing ' + getComputedStyle(document.body).webkitFontSmoothing); }
  function Reads() { return React.createElement('i', null, getComputedStyle(document.documentElement).getPropertyValue('--' + 'TEXT-PRIMARY'.toLowerCase())); }
  function made(drawn) { return function () { return drawn; }; }
  function parts() { return { Made: made('made'), Row: Row }; }
  var MAC = {};
  function copy(to, from) {
    Object.keys(from).forEach(function (name) { to[name] = from[name]; });
  }
  copy(MAC, parts());
  window.Demo = Object.assign({}, { Row: Row, BigRow: BigRow, Pick: Pick, Icon: Icon, Icons: Icons, Listing: Listing, Tinted: Tinted, Reads: Reads, Smoothing: Smoothing, Label: Text, MacMade: MAC.Made });
})();"#;

const STYLES: &str = "body { margin: 0 }\n.row { padding: 8px; background: #123 }\n.text { color: #fff }\n.big { color: red }\n";

/// Draws the board `mac.a.b`, whose content is <content>, beside the board
/// `mac.a.c`, which draws the component <beside>, with the components of
/// <script>. Returns the picture and the element list of `mac.a.b`.
async fn draw(content: &str, beside: &str, script: &str) -> Result<(Vec<u8>, String), String> {
    draw_page(&format!("<x-dc>{content}</x-dc>"), beside, script).await
}

/// As `draw`, for a board whose whole page is <page>.
async fn draw_page(page: &str, beside: &str, script: &str) -> Result<(Vec<u8>, String), String> {
    draw_page_of("mac", page, beside, script).await
}

/// As `draw_page`, for the boards `<platform>.a.b` and `<platform>.a.c`.
async fn draw_page_of(
    platform: &str,
    page: &str,
    beside: &str,
    script: &str,
) -> Result<(Vec<u8>, String), String> {
    let beside = format!(
        r#"<x-dc><x-import component-from-global-scope="Demo.{beside}"></x-import></x-dc>"#
    );
    let boards = ["b", "c"].map(|state| format!("{platform}.a.{state}"));
    let pages = [
        (boards[0].as_str(), page),
        (boards[1].as_str(), beside.as_str()),
    ];
    let root = fixture::tree(&pages);
    let size = r#"{"w":200,"h":100}"#;
    fixture::write(
        root.path(),
        "design/mocks/canvas.json",
        &format!(
            r#"{{"boards":{{"{}.dc.html":{size},"{}.dc.html":{size}}}}}"#,
            boards[0], boards[1]
        ),
    );
    let design = DesignSystem {
        bundle_js: script.to_string(),
        bundle_css: STYLES.to_string(),
        ..fixture::design()
    };
    let names = boards
        .each_ref()
        .map(|name| Name::parse(name, &Apps::default()).unwrap());
    let out = tempfile::tempdir().unwrap();
    let folders = fixture::folders();
    let drawer = Drawer {
        tree: Tree {
            root: root.path(),
            design: &design,
            runtime: boards::runtime::newest().text,
        },
        settings: &Settings::default(),
        previews: &Previews::of(root.path()).unwrap(),
        build: ChromeBuild::Downloaded {
            folders: &folders,
            pages: Pages::OfHost,
        },
    };
    let sources = Sources::of(&design);
    let names = names.each_ref();
    let loaded = drawer.loaded(&sources, &names)?;
    fixture::with_design(root.path(), &loaded, async |server, chrome| {
        drawer
            .draw_with(&sources, &names, out.path(), server, chrome)
            .await
    })
    .await?;
    let list = std::fs::read_to_string(out.path().join(format!("{}.json", boards[0]))).unwrap();
    let picture = std::fs::read(out.path().join(format!("{}.png", boards[0]))).unwrap();
    Ok((picture, list))
}

const PICK_BIG_ROW: &str =
    r#"<x-import component-from-global-scope="Demo.Pick" kind="Big" size="Row"></x-import>"#;

const ROW: &str = r#"<x-import component-from-global-scope="Demo.Row" value="a row"></x-import>"#;

#[tokio::test]
async fn an_iphone_board_draws_its_text_at_its_outlines_weight() {
    let content =
        r#"<x-dc><x-import component-from-global-scope="Demo.Smoothing"></x-import></x-dc>"#;
    let (_, list) = draw_page_of("ios", content, "BigRow", SCRIPT)
        .await
        .unwrap();
    assert!(list.contains("smoothing antialiased"), "{list}");
}

#[tokio::test]
async fn a_board_draws_from_its_part_what_it_draws_from_the_whole_design_system() {
    let made = r#"<x-import component-from-global-scope="Demo.MacMade"></x-import>"#;
    let content = format!("{ROW}{made}");
    let of_part = draw(&content, "BigRow", SCRIPT).await.unwrap();
    // A script that lists the keys of an object is each board's part whole.
    let whole = SCRIPT.replace("  window.Demo", "  Object.keys({});\n  window.Demo");
    assert_eq!(draw(&content, "BigRow", &whole).await.unwrap(), of_part);
    assert!(of_part.1.contains("a row"), "{}", of_part.1);
    // `Row` draws its text with a component that no board names.
    assert!(of_part.1.contains("\"Label\""), "{}", of_part.1);
}

#[tokio::test]
async fn a_board_that_computes_the_name_of_a_component_fails_with_the_name() {
    let failed = draw(PICK_BIG_ROW, "BigRow", SCRIPT).await.unwrap_err();
    assert!(failed.contains("mac.a.b"), "{failed}");
    assert!(failed.contains("the names BigRow"), "{failed}");
}

/// The page of a scene that lists keys draws with the whole design system, and
/// so does each scene that the same browser draws.
#[tokio::test]
async fn a_board_that_computes_a_name_fails_beside_one_that_lists_keys() {
    let failed = draw(PICK_BIG_ROW, "Listing", SCRIPT).await.unwrap_err();
    assert!(failed.contains("mac.a.b"), "{failed}");
    assert!(failed.contains("the names BigRow"), "{failed}");
}

fn icon(name: &str) -> String {
    format!(r#"<x-import component-from-global-scope="Demo.Icon" name="{name}"></x-import>"#)
}

#[tokio::test]
async fn a_board_that_names_the_key_of_a_table_s_entry_draws() {
    draw(&icon("gear"), "BigRow", SCRIPT).await.unwrap();
}

#[tokio::test]
async fn a_board_that_computes_the_key_of_a_table_s_entry_fails_with_the_key() {
    let failed = draw(&icon("Gear"), "BigRow", SCRIPT).await.unwrap_err();
    assert!(failed.contains("the names gear,"), "{failed}");
}

#[tokio::test]
async fn a_board_that_computes_a_key_fails_beside_one_that_draws_with_the_whole_table() {
    let failed = draw(&icon("Gear"), "Icons", SCRIPT).await.unwrap_err();
    assert!(failed.contains("the names gear,"), "{failed}");
}

/// Checks that a board that draws <component>, which computes the name of a
/// token, fails with the name.
async fn check_that_a_computed_token_fails(component: &str) {
    let content = ROW.replace("Demo.Row", &format!("Demo.{component}"));
    let failed = draw(&content, "BigRow", SCRIPT).await.unwrap_err();
    assert!(
        failed.contains("custom properties --text-primary,"),
        "{failed}"
    );
}

#[tokio::test]
async fn a_board_that_styles_with_a_token_it_computes_fails_with_the_token() {
    check_that_a_computed_token_fails("Tinted").await;
}

#[tokio::test]
async fn a_board_that_reads_a_token_it_computes_fails_with_the_token() {
    check_that_a_computed_token_fails("Reads").await;
}

#[tokio::test]
async fn a_board_that_draws_a_component_the_design_system_lacks_fails() {
    let failed = draw(&ROW.replace("Demo.Row", "Demo.Gone"), "BigRow", SCRIPT)
        .await
        .unwrap_err();
    assert!(failed.contains("lacks: Gone"), "{failed}");
}

/// The board's own code is not rewritten, so the namespace records the names it
/// computes.
#[tokio::test]
async fn a_board_whose_code_computes_the_name_of_a_property_fails_with_the_name() {
    let script = SCRIPT.replace(
        "\n})();",
        "\n  window.Demo.previewWindow = 'a window';\n})();",
    );
    let page = format!(
        r#"<x-dc>{ROW}<i>{{{{ seen }}}}</i></x-dc>
<script type="text/x-dc" data-dc-script>
class Component extends DCLogic {{ renderVals() {{ return {{ seen: String(window.Demo['preview' + 'Window']) }}; }} }}
</script>"#
    );
    let failed = draw_page(&page, "BigRow", &script).await.unwrap_err();
    assert!(failed.contains("the names previewWindow,"), "{failed}");
}

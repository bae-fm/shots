use super::*;
use crate::element_list::fixture::LIST;

#[test]
fn a_list_reads_each_key_the_harness_writes() {
    let list = ElementList::parse(LIST).unwrap();
    assert_eq!(list.board, "mac.welcome.a");
    assert_eq!(list.platform, Platform::Mac);
    assert_eq!(
        (list.size.width, list.size.height, list.scale),
        (400.0, 190.0, 2.0)
    );
    let [title, field, button] = &list.elements[..] else {
        panic!("three elements");
    };
    assert_eq!(title.role, Role::Text);
    assert_eq!(title.label.as_deref(), Some("Enter code"));
    let style = title.text.as_ref().unwrap();
    assert_eq!((style.size, style.weight), (Some(13.0), Some(600)));
    assert_eq!(style.color.as_deref(), Some("#FFFFFFFF"));
    assert_eq!(field.role, Role::Field);
    assert_eq!(field.placeholder.as_deref(), Some("Restore code or invite"));
    assert_eq!(field.focused, Some(true));
    assert_eq!(button.parent, Some(1));
    assert!(!button.enabled);
    assert_eq!(button.bounds.x, 300.0);
}

/// An element list the iOS harness wrote on the simulator, cut to the
/// screen's named elements.
const IOS_LIST: &str = r#"{
  "board": "ios.harness.form",
  "elements": [
    {"bounds": {"height": 20.333333333333314, "width": 39, "x": 181.5, "y": 388.5}, "enabled": true, "focused": false, "label": "Hello", "native": "StaticText", "parent": null, "role": "text", "selected": false, "value": null},
    {"bounds": {"height": 28, "width": 370, "x": 16, "y": 453.3333435058594}, "enabled": true, "focused": false, "label": "Wi-Fi", "native": "Switch", "parent": null, "role": "toggle", "selected": false, "value": "on"},
    {"bounds": {"height": 20.333333333333314, "width": 40.666666666666664, "x": 16, "y": 456.99999999999994}, "enabled": true, "focused": false, "label": "Wi-Fi", "native": "StaticText", "parent": 1, "role": "text", "selected": false, "value": null},
    {"bounds": {"height": 20.333333333333314, "width": 370, "x": 16, "y": 493.3333333333333}, "enabled": true, "focused": false, "label": null, "native": "SecureTextField", "parent": null, "placeholder": "Password", "role": "field", "selected": false, "value": "\u2022\u2022\u2022"}
  ],
  "platform": "ios",
  "scale": 3,
  "size": {"height": 874, "width": 402}
}"#;

#[test]
fn a_list_the_ios_harness_writes_reads_with_the_same_reader() {
    let list = ElementList::parse(IOS_LIST).unwrap();
    assert_eq!(list.platform, Platform::Ios);
    assert_eq!(list.scale, 3.0);
    let [text, toggle, words, field] = &list.elements[..] else {
        panic!("four elements");
    };
    assert_eq!(text.role, Role::Text);
    assert!(text.text.is_none());
    assert_eq!(toggle.value.as_deref(), Some("on"));
    assert_eq!(words.parent, Some(1));
    assert_eq!(field.placeholder.as_deref(), Some("Password"));
    assert_eq!(field.value.as_deref(), Some("\u{2022}\u{2022}\u{2022}"));
}

#[test]
fn a_key_the_platform_left_out_stays_absent() {
    let list = ElementList::parse(LIST).unwrap();
    let [title, field, button] = &list.elements[..] else {
        panic!("three elements");
    };
    assert!(title.placeholder.is_none());
    assert!(field.text.is_none());
    assert!(button.text.is_none() && button.placeholder.is_none());
    assert_eq!((title.focused, button.focused), (None, None));
    // Android writes no `focused` key unless the node says; a style may hold one part.
    let android = LIST
        .replace("\"focused\": null,", "")
        .replace("macos", "android")
        .replace(
            r##""color": "#FFFFFFFF", "size": 13, "weight": 600"##,
            r#""size": 14"#,
        );
    let list = ElementList::parse(&android).unwrap();
    assert_eq!(list.platform, Platform::Android);
    assert_eq!(list.elements[0].focused, None);
    let style = list.elements[0].text.as_ref().unwrap();
    assert_eq!(
        (style.size, style.weight, style.color.as_deref()),
        (Some(14.0), None, None)
    );
}

#[test]
fn an_unknown_key_is_refused_at_every_level() {
    for changed in [
        LIST.replacen("\"scale\": 2,", "\"scale\": 2, \"dpi\": 320,", 1),
        LIST.replacen(
            "\"size\": { \"height\"",
            "\"size\": { \"depth\": 1, \"height\"",
            1,
        ),
        LIST.replacen(
            "\"native\": \"AXButton\",",
            "\"native\": \"AXButton\", \"hint\": \"x\",",
            1,
        ),
        LIST.replacen("\"x\": 16,", "\"x\": 16, \"z\": 1,", 1),
        LIST.replacen("\"weight\": 600", "\"weight\": 600, \"italic\": true", 1),
    ] {
        let error = ElementList::parse(&changed).unwrap_err().to_string();
        assert!(error.contains("unknown field"), "{error}");
    }
}

#[test]
fn an_unknown_role_or_platform_is_refused() {
    let role = LIST.replacen("\"role\": \"button\"", "\"role\": \"menu\"", 1);
    assert!(ElementList::parse(&role).is_err());
    let platform = LIST.replacen("\"macos\"", "\"mac\"", 1);
    let error = ElementList::parse(&platform).unwrap_err().to_string();
    assert!(error.contains("no platform"), "{error}");
}

#[test]
fn a_parent_that_does_not_come_before_its_element_is_refused() {
    let list = LIST.replacen("\"parent\": 1", "\"parent\": 7", 1);
    let error = ElementList::parse(&list).unwrap_err().to_string();
    assert!(
        error.contains("element 2 has a parent that does not come before it"),
        "{error}"
    );
}

#[test]
fn words_are_composed_collapsed_and_trimmed_and_nothing_else() {
    assert_eq!(words("  Cafe\u{301}  \n au   lait "), "Caf\u{e9} au lait");
    assert_eq!(
        words("\u{201c}Set up\u{201d}\u{2026}"),
        "\u{201c}Set up\u{201d}\u{2026}"
    );
}

fn window(radius: f64, exponent: f64) -> WindowShape {
    WindowShape {
        frame: Bounds {
            x: 10.0,
            y: 20.0,
            width: 100.0,
            height: 60.0,
        },
        radius,
        exponent,
    }
}

#[test]
fn a_window_covers_its_frame_and_leaves_out_what_its_corners_cut() {
    let round = window(20.0, 2.0);
    assert!(round.contains(60.0, 50.0));
    assert!(!round.contains(9.0, 50.0), "left of the frame");
    assert!(!round.contains(60.0, 81.0), "below the frame");
    assert!(!round.contains(10.5, 20.5), "the tip of a round corner");
    // A circle of radius 20 centred 20 in from each edge reaches 20 * (1 - 1/sqrt 2).
    assert!(round.contains(10.0 + 6.0, 20.0 + 6.0));
    assert!(!round.contains(10.0 + 5.0, 20.0 + 5.0));
    assert!(
        !round.contains(110.0 - 5.0, 80.0 - 5.0),
        "every corner is cut"
    );
}

#[test]
fn a_straight_cut_corner_drops_the_triangle_at_the_tip() {
    let cut = window(20.0, 1.0);
    assert!(cut.contains(10.0 + 11.0, 20.0 + 10.0));
    assert!(!cut.contains(10.0 + 9.0, 20.0 + 10.0));
}

#[test]
fn a_window_with_no_radius_covers_its_whole_frame() {
    assert!(window(0.0, 2.0).contains(10.0, 20.0));
}

/// mac.settings.subsonic.every-network: SwiftUI lists a selectable text as a
/// text with no style that holds a text of the same words and box with the
/// font and colour. The outer one, which stands for the pair, reads with the
/// inner one's style.
#[test]
fn a_selectable_texts_outer_half_reads_with_its_inner_halfs_style() {
    let text = |parent: &str, style: &str| {
        format!(
            r#"{{ "bounds": {{ "height": 14, "width": 133.5, "x": 246, "y": 155 }},
              "enabled": true, "focused": null, "label": "http://192.168.1.20:4533",
              "native": "AXStaticText", "parent": {parent}, "role": "text",
              "selected": null, {style} "value": null }}"#
        )
    };
    let style = r##""text": { "color": "#B7B7C0FF", "size": 11.5, "weight": 400 },"##;
    let list = format!(
        r#"{{ "board": "mac.settings.subsonic.every-network", "elements": [{}, {}],
           "platform": "macos", "scale": 2, "size": {{ "height": 190, "width": 400 }} }}"#,
        text("null", ""),
        text("0", style)
    );
    let elements = ElementList::parse(&list).unwrap().elements;
    for element in &elements {
        let text = element.text.as_ref().unwrap();
        assert_eq!(
            (text.size, text.weight, text.color.as_deref()),
            (Some(11.5), Some(400), Some("#B7B7C0FF"))
        );
    }
}

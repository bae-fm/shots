//! Element lists and elements for the tests of the list's types and of what
//! reads them: the comparison's tests are in the crate `shots`.

use super::{Bounds, Cover, Element, Role};

/// A list in the shape both harnesses write: a field with its placeholder, a
/// button that is not enabled, text with a style, and a nested group.
pub const LIST: &str = r##"{
  "board": "mac.welcome.a",
  "elements": [
    {
      "bounds": { "height": 20, "width": 61, "x": 16, "y": 16 },
      "enabled": true,
      "focused": null,
      "label": "Enter code",
      "native": "AXStaticText",
      "parent": null,
      "role": "text",
      "selected": null,
      "text": { "color": "#FFFFFFFF", "size": 13, "weight": 600 },
      "value": null
    },
    {
      "bounds": { "height": 22, "width": 348, "x": 26, "y": 60 },
      "enabled": true,
      "focused": true,
      "label": null,
      "native": "AXTextField",
      "parent": null,
      "placeholder": "Restore code or invite",
      "role": "field",
      "selected": null,
      "value": null
    },
    {
      "bounds": { "height": 22, "width": 70, "x": 300, "y": 150 },
      "enabled": false,
      "focused": null,
      "label": "Continue",
      "native": "AXButton",
      "parent": 1,
      "role": "button",
      "selected": null,
      "value": null
    }
  ],
  "platform": "macos",
  "scale": 2,
  "size": { "height": 190, "width": 400 }
}"##;

/// An element of <role> with <label> under <parent>, ten points square at the
/// top-left, and nothing else said of it.
pub fn element(role: Role, label: Option<&str>, parent: Option<usize>) -> Element {
    Element {
        role,
        native: String::new(),
        label: label.map(str::to_string),
        value: None,
        placeholder: None,
        bounds: Bounds {
            x: 0.0,
            y: 0.0,
            width: 10.0,
            height: 10.0,
        },
        enabled: true,
        selected: None,
        focused: None,
        selection: None,
        text: None,
        label_texts: None,
        parent,
        component: None,
        cover: Cover::Clear,
    }
}

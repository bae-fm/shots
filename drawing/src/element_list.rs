//! The element list a board or a shot has beside its picture,
//! `<board>@<platform>.json`: the checker writes a board's, both harnesses
//! write a shot's in the same shape, and the comparison reads both. Sizes and
//! boxes are in points (Mac) or dp (Android) from the picture's top-left, and
//! `scale` is PNG pixels per point or dp. A key the platform's tree has no
//! answer for is `null` or, for `text`, `placeholder` and Android's `focused`,
//! left out; the types keep it absent.

use crate::names::Platform;
use serde::{Deserialize, Deserializer, Serialize};
use std::path::Path;
use unicode_normalization::UnicodeNormalization;

#[cfg(any(test, feature = "fixtures"))]
pub mod fixture;

#[derive(Debug, thiserror::Error)]
pub enum ListError {
    #[error("cannot read {0}: {1}")]
    Read(String, std::io::Error),
    #[error("{0}: {1}")]
    Parse(String, serde_json::Error),
}

/// The element list a shot or a board writes beside its picture; the checker
/// writes a board's and reads both.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ElementList {
    pub board: String,
    #[serde(serialize_with = "platform_word", deserialize_with = "platform")]
    pub platform: Platform,
    pub size: Size,
    pub scale: f64,
    /// Each element's parent comes before it.
    #[serde(deserialize_with = "parents_first")]
    pub elements: Vec<Element>,
    /// Areas of the picture the other platform's picture has no counterpart
    /// for: a board's on-screen keyboard. Only boards write it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unshot: Vec<Bounds>,
    /// The board's boxes of parts that animate in the app (`shots-animated`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub animated: Vec<Bounds>,
    /// The board's boxes of pictures compared in blocks (`shots-picture`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pictures: Vec<Bounds>,
    /// The boxes of the preview slots (`shots-slot`), the dashed stand-ins a
    /// container's preview holds for its content: a board's, and in a shot
    /// those the app drew. The comparison leaves out what each side draws
    /// inside its own and warns when a pair of them differs.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub slots: Vec<Bounds>,
    /// The window the board's page draws, with the shape of its corners: its
    /// whole frame with square corners when the page has no window element.
    /// Absent where no one read it, as in a report an older checker wrote,
    /// where the comparison checks no window corners. Only boards write it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window: Option<WindowShape>,
    /// Whether the board states each field's text selection, which it does
    /// when its app's boards mark selections (`shots-selection`): a field
    /// with no selection then selects none. Only boards write it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub states_selection: bool,
    /// The box each scroll view shows its content in, past which the picture
    /// draws none of it. A scroll view's element can be smaller, since it
    /// leaves out the insets the content scrolls through. Mac and GPUI shots
    /// write it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub clips: Vec<Bounds>,
    /// The boxes the system fills with a translucent material, as an iOS
    /// system menu, whose colours come from what is behind it. The comparison
    /// reads no colour and no picture area inside them. Only iOS shots write
    /// it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub materials: Vec<Bounds>,
}

/// A window as the board's page draws it: the box of the window element and
/// the curve of its four corners, measured from the board's top-left corner.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WindowShape {
    pub frame: Bounds,
    /// How far in points a corner's curve reaches along each edge.
    pub radius: f64,
    /// The exponent n of the curve `|u|^n + |v|^n = 1` that each corner
    /// follows: 1 cuts the corner straight and 2 rounds it.
    pub exponent: f64,
}

impl WindowShape {
    /// Whether the point (`x`, `y`), measured from the board's top-left
    /// corner, lies inside the window.
    pub fn contains(&self, x: f64, y: f64) -> bool {
        let Bounds {
            x: left,
            y: top,
            width,
            height,
        } = self.frame;
        if x < left || y < top || x > left + width || y > top + height {
            return false;
        }
        // How far into the corner's curve the point reaches, as a fraction
        // of the radius, along each axis; 0 where no corner covers it.
        let depth = |near: f64, far: f64| ((self.radius - near.min(far)) / self.radius).max(0.0);
        let (u, v) = (
            depth(x - left, left + width - x),
            depth(y - top, top + height - y),
        );
        self.radius <= 0.0 || u.powf(self.exponent) + v.powf(self.exponent) <= 1.0
    }
}

/// The elements of a list, refused when one names a parent that does not come
/// before it, so that a reader can follow each parent.
fn parents_first<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<Element>, D::Error> {
    let elements = Vec::<Element>::deserialize(deserializer)?;
    for (index, element) in elements.iter().enumerate() {
        if element.parent.is_some_and(|parent| parent >= index) {
            return Err(serde::de::Error::custom(format!(
                "element {index} has a parent that does not come before it"
            )));
        }
    }
    Ok(elements)
}

pub fn platform_word<S: serde::Serializer>(
    platform: &Platform,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(crate::backend::of(*platform).file_word)
}

pub fn platform<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Platform, D::Error> {
    let word = String::deserialize(deserializer)?;
    crate::backend::from_file_word(&word).ok_or_else(|| {
        serde::de::Error::custom(format!(
            "'{word}' is no platform (macos, ios, android, gpui, web)"
        ))
    })
}

impl ElementList {
    /// Reads the element list file at `path`.
    pub fn load(path: &Path) -> Result<Self, ListError> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| ListError::Read(path.display().to_string(), e))?;
        Self::parse(&text).map_err(|e| ListError::Parse(path.display().to_string(), e))
    }

    /// The list in `json`, with the style of each selectable text's inner
    /// half on its outer half, which stands for the pair
    /// ([`is_selectable_copy`]): the Mac's tree gives the font and
    /// colour of the words only on the inner one.
    pub fn parse(json: &str) -> Result<Self, serde_json::Error> {
        let mut list: Self = serde_json::from_str(json)?;
        for index in 0..list.elements.len() {
            if let Some(parent) = list.elements[index].parent
                && list.elements[parent].text.is_none()
                && is_selectable_copy(&list.elements, index)
            {
                list.elements[parent].text = list.elements[index].text.clone();
            }
        }
        Ok(list)
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Size {
    pub width: f64,
    pub height: f64,
}

// A shot holds every key the harnesses write, whether or not a check reads it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bounds {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Bounds {
    /// The box that <across>, its left edge and width, and <down>, its top
    /// edge and height, give.
    pub fn spanning((x, width): (f64, f64), (y, height): (f64, f64)) -> Bounds {
        Bounds {
            x,
            y,
            width,
            height,
        }
    }

    /// The box <dx> to the right and <dy> down.
    pub fn moved(self, (dx, dy): (f64, f64)) -> Bounds {
        Bounds {
            x: self.x + dx,
            y: self.y + dy,
            ..self
        }
    }

    /// The box with each edge <by> farther out.
    pub fn grown(self, by: f64) -> Bounds {
        Bounds {
            x: self.x - by,
            y: self.y - by,
            width: self.width + 2.0 * by,
            height: self.height + 2.0 * by,
        }
    }

    /// Whether the point (<x>, <y>) is in the box, which holds its left and
    /// top edges and not its right and bottom ones.
    pub fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.x && x < self.x + self.width && y >= self.y && y < self.y + self.height
    }

    /// Whether the middle of the box lies within <outer>, edges included.
    pub fn middle_within(&self, outer: Bounds) -> bool {
        let (x, y) = (self.x + self.width / 2.0, self.y + self.height / 2.0);
        x >= outer.x && x <= outer.x + outer.width && y >= outer.y && y <= outer.y + outer.height
    }

    /// Whether the box has no width or no height, so nothing of it shows.
    pub fn is_empty(&self) -> bool {
        self.width <= 0.0 || self.height <= 0.0
    }

    /// The part of the box that lies inside <other>; none when they share no
    /// area.
    pub fn inside(self, other: Bounds) -> Option<Bounds> {
        let (left, top) = (self.x.max(other.x), self.y.max(other.y));
        let right = (self.x + self.width).min(other.x + other.width);
        let bottom = (self.y + self.height).min(other.y + other.height);
        (right > left && bottom > top).then_some(Bounds {
            x: left,
            y: top,
            width: right - left,
            height: bottom - top,
        })
    }

    /// The smallest box that holds <first> and every box of <rest>.
    pub fn union(first: Bounds, rest: impl IntoIterator<Item = Bounds>) -> Bounds {
        rest.into_iter().fold(first, |a, b| {
            let (left, top) = (a.x.min(b.x), a.y.min(b.y));
            let right = (a.x + a.width).max(b.x + b.width);
            let bottom = (a.y + a.height).max(b.y + b.height);
            Bounds {
                x: left,
                y: top,
                width: right - left,
                height: bottom - top,
            }
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Text,
    Button,
    Toggle,
    Radio,
    Field,
    Popup,
    Tab,
    Link,
    Image,
    Slider,
    Progress,
    /// A number's increment and decrement control: its arrow buttons belong
    /// to the platform's control and are not elements of their own.
    Stepper,
    Other,
}

impl Role {
    /// Roles whose name is their words, which the text inside them repeats.
    pub fn is_control(self) -> bool {
        !matches!(self, Self::Text | Self::Image | Self::Other)
    }

    pub(crate) fn has_visible_labels(self) -> bool {
        matches!(
            self,
            Self::Button | Self::Link | Self::Tab | Self::Toggle | Self::Radio | Self::Popup
        )
    }

    /// Roles whose value the board reader keeps (render/read.rs): a toggle's
    /// `on` or `off`, a field's text, a pop-up's choice, a slider's and a
    /// progress bar's number. The comparison reads no value of another role,
    /// on either side, since the board never states one.
    pub fn has_value(self) -> bool {
        matches!(
            self,
            Self::Toggle | Self::Field | Self::Popup | Self::Slider | Self::Progress
        )
    }

    /// The word a sentence uses for the role.
    pub fn word(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Button => "button",
            Self::Toggle => "toggle",
            Self::Radio => "radio button",
            Self::Field => "field",
            Self::Popup => "pop-up",
            Self::Tab => "tab",
            Self::Link => "link",
            Self::Image => "image",
            Self::Slider => "slider",
            Self::Progress => "progress bar",
            Self::Stepper => "stepper",
            Self::Other => "element",
        }
    }
}

/// The look of a text element's words, each part only where the platform gave
/// it; `color` is sRGB `#RRGGBBAA`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TextStyle {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<f64>,
    /// 100 to 900.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub weight: Option<u32>,
    /// The family of the face the words are drawn in, as the platform names
    /// it: the face Chrome drew most glyphs in on a board, the family of the
    /// font a Mac reports, and on Android the family of the typeface Compose
    /// resolved.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub family: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
}

/// A visible label inside a named board control. Its area and line boxes
/// lie in the control's coordinate space, in points.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LabelText {
    pub words: String,
    pub size: f64,
    pub area: Bounds,
    pub lines: Vec<Bounds>,
}

/// One element of a shot's accessibility tree, in the tree's order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Element {
    pub role: Role,
    /// The platform's own role string, as read.
    pub native: String,
    pub label: Option<String>,
    /// A field's text, `on` or `off` for a toggle, a pop-up's choice.
    pub value: Option<String>,
    /// The words a field shows while empty; absent when the platform gives none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub placeholder: Option<String>,
    pub bounds: Bounds,
    pub enabled: bool,
    pub selected: Option<bool>,
    /// Whether the element has the keyboard focus. A board states it for a
    /// field when its app's boards mark the focus (`shots-focus`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub focused: Option<bool>,
    /// The words of a field's text selection; absent when the field selects
    /// none, or its list states no selection (`ElementList::states_selection`,
    /// `Reading::shot_reads_text_selection` in shots/src/backend.rs).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selection: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<TextStyle>,
    /// The board's visible labels when it can compare a multiline label.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label_texts: Option<Vec<LabelText>>,
    /// The index in the list of the element that holds this one.
    pub parent: Option<usize>,
    /// On a board, the design-system component that draws the element: the
    /// nearest component above it in React's tree, by its name in the design
    /// system's global (`MacIconButton` of `Bae.MacIconButton`). Absent for
    /// an element no component draws, and in every shot.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub component: Option<String>,
    /// On a board, what the page draws over the element. Absent when nothing
    /// does, and in every shot.
    #[serde(default = "Cover::clear", skip_serializing_if = "Cover::is_clear")]
    pub cover: Cover,
}

/// What a board's page draws over an element's box.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Cover {
    /// Nothing, at the points asked.
    Clear,
    /// Something is on top of part of the box (a modal's scrim, another
    /// element): its pixels are not all the element's own.
    Covered,
    /// Nothing is on top, and a clipping ancestor (a sheet's edge, a scroll
    /// view) or the frame cuts part of the box: its pixels are the element's
    /// own, and a glyph in them may be cut.
    Clipped,
    /// The page could not say what is on top at some point of the box, and no
    /// point it could ask about is covered.
    Untested,
}

impl Cover {
    /// What a list that omits an element's cover says of it.
    fn clear() -> Self {
        Self::Clear
    }

    fn is_clear(&self) -> bool {
        *self == Self::Clear
    }
}

/// Words: composed Unicode, whitespace runs collapsed to one space, trimmed.
/// Both sides of every comparison read an element's label through this.
pub(crate) fn words(text: &str) -> String {
    text.nfc()
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// The characters that draw as a hyphen-minus (U+002D): the hyphen (U+2010)
/// and the non-breaking hyphen (U+2011), which an app writes so that a line
/// never breaks inside a word such as "16‑bit".
const HYPHENS: [char; 2] = ['\u{2010}', '\u{2011}'];

/// `text` as [`words`] makes it, with each of [`HYPHENS`] read as a
/// hyphen-minus.
pub fn keyed(text: &str) -> String {
    words(text).replace(HYPHENS, "-")
}

/// The words an element is known by: its label, or for a field with none the
/// placeholder it shows. SwiftUI joins the texts of a combined control with
/// ", " where a board joins them with a space, so a control's label reads
/// each ", " as a space, on both sides. A text and a field keep their own
/// commas: no platform joins their words.
pub fn name(element: &Element) -> String {
    let label = element.label.as_deref().map(keyed).unwrap_or_default();
    let label = if matches!(element.role, Role::Text | Role::Field) {
        label
    } else {
        words(&label.replace(", ", " "))
    };
    match (&element.placeholder, label.is_empty(), element.role) {
        (Some(placeholder), true, Role::Field) => keyed(placeholder),
        _ => label,
    }
}

/// Whether the text at `index` is the inner half of a selectable text. SwiftUI
/// shows `.textSelection(.enabled)` text to accessibility as a static text
/// that holds one static text with the same label at the same frame. The pair
/// is one text, which the outer element stands for.
pub fn is_selectable_copy(list: &[Element], index: usize) -> bool {
    let element = &list[index];
    let Some(parent) = element.parent else {
        return false;
    };
    let holder = &list[parent];
    element.role == Role::Text
        && holder.role == Role::Text
        && element.bounds == holder.bounds
        && name(element) == name(holder)
        && list.iter().filter(|e| e.parent == Some(parent)).count() == 1
}

#[cfg(test)]
#[path = "element_list_tests.rs"]
mod tests;

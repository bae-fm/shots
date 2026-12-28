//! Reading a rendered board the way the shots' platforms read theirs: Chrome's
//! accessibility tree becomes an element list in reading order, in the shape
//! the shot harnesses write (`role`, `native`, `label`, `value`, `bounds`,
//! `enabled`, `selected`, `text`, `parent`, `focused`, `placeholder`).
//!
//! The tree is read in two parts. [`build`] turns raw nodes into elements and
//! needs no browser: roles, words, folding a control's text into its name,
//! skipping ignored nodes. [`elements`] gathers the raw nodes from a page:
//! the accessibility tree, and for each node its box, from its DOM node (a text
//! node's box is the range of its words, not its parent's), whether any part
//! of the box is visible, and for text its computed font.

use crate::backend::{self, WindowOrder};
use crate::element_list::{Bounds, Cover, Element, LabelText, Role, TextStyle, WindowShape, words};
use crate::names::Platform;
use crate::render::chrome::DrawPage;
use chromiumoxide::cdp::browser_protocol::accessibility::{
    AxNode, AxNodeId, AxPropertyName, AxValue, AxValueSourceType, EnableParams, GetFullAxTreeParams,
};
use chromiumoxide::cdp::browser_protocol::css::{
    EnableParams as CssEnableParams, GetPlatformFontsForNodeParams,
};
use chromiumoxide::cdp::browser_protocol::dom::{
    BackendNodeId, GetDocumentParams, PushNodesByBackendIdsToFrontendParams, ResolveNodeParams,
};
use chromiumoxide::cdp::js_protocol::runtime::CallArgument;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet, VecDeque};

#[derive(Debug, thiserror::Error)]
pub(crate) enum ReadError {
    #[error("Chrome failed: {0}")]
    Protocol(String),
    #[error("the accessibility tree has no node {0}")]
    NoNode(String),
    #[error(
        "Chrome sent the accessibility node {id} of unknown role with the name {name:?} and no sources for it"
    )]
    NoNameSources { id: String, name: String },
    #[error("the board's {role} node {name:?} has no box: {why}")]
    NoBox {
        role: String,
        name: String,
        why: &'static str,
    },
    #[error("the board's window has the corner shape {0:?}, which the checker does not know")]
    CornerShape(String),
}

fn protocol(error: impl std::fmt::Display) -> ReadError {
    ReadError::Protocol(error.to_string())
}

impl Role {
    /// The shots' word for a Chrome role.
    fn of(chrome: &str) -> Self {
        match chrome {
            "button" => Self::Button,
            "switch" | "checkbox" => Self::Toggle,
            "radio" => Self::Radio,
            "textbox" | "searchbox" => Self::Field,
            "combobox" | "PopUpButton" | "listbox" => Self::Popup,
            "tab" => Self::Tab,
            "link" => Self::Link,
            "img" | "image" => Self::Image,
            "slider" => Self::Slider,
            "progressbar" => Self::Progress,
            "spinbutton" => Self::Stepper,
            "StaticText" => Self::Text,
            _ => Self::Other,
        }
    }

    /// The role of a node: its Chrome role, except that on a Mac board a
    /// button that opens a menu or list is a pop-up (SwiftUI's `Menu` is an
    /// `AXPopUpButton`). Compose cannot say "opens a menu" of a button, so an
    /// Android board's stays a button.
    fn for_node(node: &Raw, platform: Platform) -> Self {
        match Self::of(&node.chrome_role) {
            Self::Button if node.has_popup && backend::of(platform).menu_button_is_popup => {
                Self::Popup
            }
            role => role,
        }
    }
}

/// Chrome roles that only hold other nodes and say nothing of their own. A
/// list item's marker (`ListMarker`, "\u{2022} ") is one: it has no DOM node
/// to measure, so the list item stands for it.
const STRUCTURE: [&str; 7] = [
    "ListMarker",
    "generic",
    "none",
    "presentation",
    "RootWebArea",
    "InlineTextBox",
    "LineBreak",
];

/// A node's accessible name and where it comes from.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Name {
    pub(crate) text: String,
    pub(crate) origin: Origin,
}

/// Where Chrome took a node's name from.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Origin {
    /// The board gave it (an `aria-label` or `aria-labelledby`).
    Given,
    /// Chrome computed it from the node's content or another default.
    Computed,
    /// Chrome sent the name without its sources, as it does for the text nodes
    /// it makes up, which have no DOM node.
    Unsent,
}

/// What the browser holds about one node of the accessibility tree.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Raw {
    pub(crate) id: String,
    /// The DOM node the accessibility node describes.
    pub(crate) backend: Option<i64>,
    pub(crate) children: Vec<String>,
    pub(crate) ignored: bool,
    pub(crate) chrome_role: String,
    pub(crate) name: Option<Name>,
    pub(crate) value: Option<String>,
    /// `true`, `false` or `mixed`.
    pub(crate) checked: Option<String>,
    pub(crate) selected: Option<bool>,
    pub(crate) disabled: bool,
    pub(crate) focused: bool,
    /// The control opens a menu or list (`aria-haspopup`).
    pub(crate) has_popup: bool,
    /// What the page reports of the node's box, relative to the frame, once
    /// measured.
    pub(crate) geometry: Option<Geometry>,
    /// Why the node has no bounds, when it is one the board's elements read.
    pub(crate) no_box: Option<&'static str>,
    /// A password field: what is typed shows masked, never as itself.
    pub(crate) secret: bool,
    /// The family of the face Chrome drew most of a text's glyphs in, once
    /// read ([`families`]).
    pub(crate) family: Option<String>,
}

fn nonempty(text: Option<&str>) -> Option<String> {
    text.map(words).filter(|w| !w.is_empty())
}

/// A node the walk has yet to read: the node, the index of the nearest kept
/// ancestor, whether a named control is above it, and whether its parent is
/// an element of its own, which says its own name.
type Pending<'a> = (&'a Raw, Option<usize>, bool, bool);

/// Whether a node is a window of its own over the screen under it: an open
/// menu (`role=menu`) on mac and android, and on android also a dialog
/// (`role=dialog`), which TalkBack moves into before the screen. An ignored
/// node is no window: its visible children stay in the page.
fn is_window(node: &Raw, platform: Platform) -> bool {
    !node.ignored && is_window_role(platform, &node.chrome_role)
}

/// Whether a node of Chrome role <role> is a window on <platform>, the role
/// an element keeps as its `native` (`element`).
pub(crate) fn is_window_role(platform: Platform, role: &str) -> bool {
    (backend::of(platform).window_role)(role)
}

/// The elements of `raw`, in reading order (the tree's order from its first
/// node). Ignored nodes (hidden, clipped, `aria-hidden`, presentational) are left out,
/// their visible children kept; a text inside a named control is the
/// control's name, and a text inside a field is its value, not an element of
/// its own.
///
/// An open window reads apart from the page it opens over. On a mac the shots
/// read an open menu after the page, in the order the page opens its menus. On
/// android the shots read each window (a menu or a dialog) before the page,
/// as TalkBack moves its focus into a window that opens: the windows come in
/// the tree's order, an outer window before the windows inside it, each
/// without them, and an android window hangs from no node of the page.
pub(crate) fn build(raw: &[Raw], platform: Platform) -> Result<Vec<Element>, ReadError> {
    let by_id: HashMap<&str, &Raw> = raw.iter().map(|n| (n.id.as_str(), n)).collect();
    let Some(first) = raw.first() else {
        return Ok(Vec::new());
    };
    let mut elements = Vec::new();
    let mut windows = VecDeque::new();
    let page = (first, None, false, false);
    let order = backend::of(platform).window_order;
    if order == WindowOrder::WithParent {
        windows.push_back(page);
        while let Some(window) = windows.pop_front() {
            read(&mut elements, &by_id, platform, window, &mut windows)?;
        }
    } else {
        // Independent window roots, in the order they overlay one another.
        let mut roots = windows_in_tree_order(first, &by_id, platform)?;
        if order == WindowOrder::BeforePage {
            roots.push(first);
        } else {
            roots.insert(0, first);
        }
        for root in roots {
            read(
                &mut elements,
                &by_id,
                platform,
                (root, None, false, false),
                &mut windows,
            )?;
        }
    }
    Ok(elements)
}

/// The windows under `root`, each before the windows inside it.
fn windows_in_tree_order<'a>(
    root: &'a Raw,
    by_id: &HashMap<&str, &'a Raw>,
    platform: Platform,
) -> Result<Vec<&'a Raw>, ReadError> {
    let mut nodes = pre_order(root, by_id)?;
    nodes.retain(|node| node.id != root.id && is_window(node, platform));
    Ok(nodes)
}

/// `root` and every node under it, each node before its children, the
/// children in order.
fn pre_order<'a>(root: &'a Raw, by_id: &HashMap<&str, &'a Raw>) -> Result<Vec<&'a Raw>, ReadError> {
    let mut found = Vec::new();
    let mut pending = vec![root];
    while let Some(node) = pending.pop() {
        found.push(node);
        for child in node.children.iter().rev() {
            pending.push(
                by_id
                    .get(child.as_str())
                    .ok_or_else(|| ReadError::NoNode(child.clone()))?,
            );
        }
    }
    Ok(found)
}

/// Reads `start` and what is under it into `elements`. A window under `start`
/// is left for `windows` to hold, to be read apart from `start`.
fn read<'a>(
    elements: &mut Vec<Element>,
    by_id: &HashMap<&str, &'a Raw>,
    platform: Platform,
    start: Pending<'a>,
    windows: &mut VecDeque<Pending<'a>>,
) -> Result<(), ReadError> {
    let start_id = start.0.id.as_str();
    let mut pending = vec![start];
    // The texts of inline runs that a run's one text stands for, and each
    // run's text, to be listed before the run's first node.
    let mut run_texts: HashSet<&str> = HashSet::new();
    let mut run_starts: HashMap<&str, (Raw, Geometry)> = HashMap::new();
    while let Some((node, parent, folded, in_element)) = pending.pop() {
        if node.id != start_id && is_window(node, platform) {
            windows.push_back((node, parent, folded, in_element));
            continue;
        }
        if let Some((text, geometry)) = run_starts.remove(node.id.as_str()) {
            elements.push(element(
                &text,
                &geometry,
                Role::Text,
                text.name.as_ref().map(|n| n.text.clone()),
                parent,
                platform,
            ));
        }
        if run_texts.contains(node.id.as_str()) {
            continue;
        }
        let role = Role::for_node(node, platform);
        // A node of no known role is named only by what the board gives it: the
        // shot reports no label for a name Chrome computes from content.
        let kept = !node.ignored && !STRUCTURE.contains(&node.chrome_role.as_str());
        let label = match &node.name {
            Some(name) if kept && role == Role::Other && name.origin == Origin::Unsent => {
                return Err(ReadError::NoNameSources {
                    id: node.id.clone(),
                    name: name.text.clone(),
                });
            }
            Some(name) if role == Role::Other && name.origin != Origin::Given => None,
            Some(name) => nonempty(Some(&name.text)),
            None => None,
        };
        let label = match node.geometry.as_ref().map(|g| &g.node) {
            Some(DomNode::Text {
                spoken: Some(spoken),
            }) if role == Role::Text && !in_element => nonempty(Some(spoken)).or(label),
            _ => label,
        };
        let inside_control = folded;
        let mut next_parent = parent;
        let mut next_folded = folded;
        if kept && !(role == Role::Text && inside_control) {
            let Some(geometry) = node.geometry.as_ref() else {
                return Err(ReadError::NoBox {
                    role: node.chrome_role.clone(),
                    name: node
                        .name
                        .as_ref()
                        .map(|n| n.text.clone())
                        .unwrap_or_default(),
                    why: node.no_box.unwrap_or("Chrome gave it none"),
                });
            };
            next_parent = Some(elements.len());
            elements.push(element(
                node,
                geometry,
                role,
                label.clone(),
                parent,
                platform,
            ));
        }
        if kept && role.is_control() && (label.is_some() || role == Role::Field) {
            next_folded = true;
        }
        if !next_folded {
            for run in inline_runs(node, by_id) {
                run_texts.extend(run.texts.iter().map(|t| t.id.as_str()));
                run_starts.insert(run.first, (run.text, run.geometry));
            }
        }
        for child in node.children.iter().rev() {
            let child = by_id
                .get(child.as_str())
                .ok_or_else(|| ReadError::NoNode(child.clone()))?;
            pending.push((child, next_parent, next_folded, kept));
        }
    }
    Ok(())
}

/// An inline run of text with links in it, such as `by <a>A</a> and <a>B</a>`,
/// or of texts that split a word, such as the two halves of a link that a
/// `<wbr>` breaks: the children of one node that are texts and links, with a
/// link and some words among them, or with texts that each join the next with
/// no space between. The shots read the run as one text of the whole
/// sentence, then an element of role link for each link, as the Android
/// harness reads a Compose text with link spans, and as the Mac and iOS
/// harnesses do. Chrome lists each DOM text node as a text of its own, and
/// no platform reads part of a word as a text.
struct Run<'a> {
    /// The run's first node, before which the run's text is listed.
    first: &'a str,
    /// The run's text, whose name is the sentence's words.
    text: Raw,
    /// The run's text's box, which holds every part of the run.
    geometry: Geometry,
    /// The texts the sentence stands for, which the list leaves out.
    texts: Vec<&'a Raw>,
}

/// The inline runs among the children of `node`. A text or link without a
/// box, or a child that is neither text nor link, ends a run; a text that no
/// word is in stays in the run.
fn inline_runs<'a>(node: &'a Raw, by_id: &HashMap<&str, &'a Raw>) -> Vec<Run<'a>> {
    let mut runs = Vec::new();
    let mut members: Vec<(&'a Raw, &'a Geometry)> = Vec::new();
    let children = node
        .children
        .iter()
        .filter_map(|c| by_id.get(c.as_str()).copied());
    for child in children.map(Some).chain([None]) {
        let member = child
            .filter(|c| !c.ignored && matches!(c.chrome_role.as_str(), "StaticText" | "link"))
            .and_then(|c| Some((c, c.geometry.as_ref()?)));
        match member {
            Some(member) => members.push(member),
            None => {
                if let Some((first, rest)) = members.split_first() {
                    runs.extend(run_of(first, rest));
                }
                members.clear();
            }
        }
    }
    runs
}

type Member<'a> = (&'a Raw, &'a Geometry);

/// The run of <first> and <rest>, the children of one node that are texts and
/// links in order; none unless it has a text with words and a link with
/// words, or two or more texts with words, each joined to the next with no
/// space between.
fn run_of<'a>(first: &Member<'a>, rest: &[Member<'a>]) -> Option<Run<'a>> {
    let members: Vec<Member<'a>> = std::iter::once(*first)
        .chain(rest.iter().copied())
        .collect();
    let is_text = |m: &&Member| m.0.chrome_role == "StaticText";
    let spoken = |m: &&Member| nonempty(m.0.name.as_ref().map(|n| n.text.as_str())).is_some();
    let (template, template_geometry) = *members.iter().find(|m| is_text(m) && spoken(m))?;
    let links = members.iter().any(|m| !is_text(&m) && spoken(&m));
    let texts: Vec<&str> = members
        .iter()
        .filter(|m| is_text(m) && spoken(m))
        .filter_map(|(m, _)| m.name.as_ref().map(|n| n.text.as_str()))
        .collect();
    let split_words = texts.len() > 1
        && texts.windows(2).all(|pair| {
            !pair[0].ends_with(char::is_whitespace) && !pair[1].starts_with(char::is_whitespace)
        });
    if !links && !split_words {
        return None;
    }
    let sentence = words(
        &members
            .iter()
            .filter_map(|(m, _)| m.name.as_ref().map(|n| n.text.as_str()))
            .collect::<String>(),
    );
    let mut geometry = template_geometry.clone();
    geometry.bounds = Bounds::union(first.1.bounds, rest.iter().map(|(_, g)| g.bounds));
    let mut text = template.clone();
    text.name = Some(Name {
        text: sentence,
        origin: Origin::Computed,
    });
    Some(Run {
        first: first.0.id.as_str(),
        text,
        geometry,
        texts: members.iter().filter(is_text).map(|m| m.0).collect(),
    })
}

fn element(
    node: &Raw,
    geometry: &Geometry,
    role: Role,
    label: Option<String>,
    parent: Option<usize>,
    platform: Platform,
) -> Element {
    let value = match role {
        _ if !role.has_value() => None,
        Role::Toggle => node.checked.as_deref().map(|c| match c {
            "true" => "on".to_string(),
            "false" => "off".to_string(),
            other => other.to_string(),
        }),
        Role::Field => {
            let typed = node.value.clone().unwrap_or_default();
            Some(if node.secret {
                masked(&typed, platform)
            } else {
                typed
            })
        }
        _ => node.value.clone(),
    };
    let selected = match role {
        Role::Radio => node.checked.as_deref().map(|c| c == "true"),
        _ => node.selected,
    };
    let text = if role == Role::Text {
        text_style(geometry, label.as_deref(), node.family.clone())
    } else {
        None
    };
    Element {
        role,
        native: node.chrome_role.clone(),
        label,
        value,
        bounds: geometry.bounds,
        enabled: !node.disabled,
        selected,
        text,
        label_texts: match &geometry.node {
            DomNode::Element(element) => element
                .labels
                .as_ref()
                .filter(|labels| labels.texts.iter().any(|text| text.lines.len() > 1))
                .map(|labels| labels.texts.clone()),
            DomNode::Text { .. } => None,
        },
        parent,
        focused: node.focused.then_some(true),
        selection: None,
        component: geometry.component.clone(),
        cover: geometry.cover,
        placeholder: match &geometry.node {
            DomNode::Element(element) if role == Role::Field => {
                nonempty(element.placeholder.as_deref())
            }
            _ => None,
        },
    }
}

/// The style of a visible text: its size and weight, when the page gave both,
/// the <family> of the face it is drawn in, and its colour where [`srgb`] reads
/// the form Chrome gives it in. The log names a colour of another form, with the
/// <words> it colours.
fn text_style(
    geometry: &Geometry,
    words: Option<&str>,
    family: Option<String>,
) -> Option<TextStyle> {
    Some(TextStyle {
        size: Some(geometry.size?),
        weight: Some(geometry.weight?),
        color: geometry.color.as_deref().and_then(|css| {
            let colour = srgb(css);
            if colour.is_none() {
                crate::log::note(format_args!("colour {css} of the text {words:?} not read"));
            }
            colour
        }),
        family,
    })
}

/// The masked value a board writes for a password field. Mac comparisons
/// keep whether the field is filled because native secure controls report
/// different numbers of bullets. Compose and Chrome use one per character.
fn masked(typed: &str, platform: Platform) -> String {
    (backend::of(platform).secure_value)(typed)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Clipping {
    frame: Bounds,
    /// Whether an element that shows under half its height is a sliver (the
    /// iOS element list drops such an element with all it holds).
    half_rule: bool,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "visibility", rename_all = "snake_case")]
enum Measurement {
    Clipped,
    /// An element of which under half its height shows, where the platform
    /// leaves out such an element and all it holds.
    Sliver,
    Visible(Box<Geometry>),
}

/// What a visible DOM node reports about its box and its font.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub(crate) struct Geometry {
    bounds: Bounds,
    size: Option<f64>,
    weight: Option<u32>,
    color: Option<String>,
    /// What only a text or only an element reports.
    #[serde(flatten)]
    node: DomNode,
    /// The node's own element, or its nearest DOM ancestor with
    /// `aria-selected`, says `true`. Chrome's accessibility tree has no
    /// selected state for a text or an image, where the Mac marks every
    /// element of a selected row selected.
    in_selected: bool,
    /// The design-system component that draws the node: the nearest one
    /// above it in React's tree.
    component: Option<String>,
    cover: Cover,
}

/// What a DOM node reports by whether it is a text or an element.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "node", rename_all = "snake_case")]
pub(crate) enum DomNode {
    Text {
        /// The `aria-label` of the element that has the text as its only
        /// content. A screen reader speaks it in place of the drawn words when
        /// the accessibility tree has no element of its own there; an element
        /// of its own, such as a heading, says the label itself.
        spoken: Option<String>,
    },
    Element(Box<DomElement>),
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub(crate) struct DomElement {
    labels: Option<LabelMeasurement>,
    placeholder: Option<String>,
    /// What a text field holds, from the DOM: an input's value, or a
    /// `role=textbox` element's text without its `aria-hidden` descendants.
    field_value: Option<String>,
    /// The element's `aria-valuetext`, which a screen reader speaks in place
    /// of the number of a slider or progress bar. Chrome's accessibility tree
    /// gives only the number.
    value_text: Option<String>,
    /// The element says it is the current one (`aria-current`, any value but
    /// `false`). Chrome's accessibility tree has no selected state for a
    /// button, where the Mac marks the open row of a sidebar selected.
    current: bool,
    /// The element is a password input.
    secret: bool,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
struct LabelMeasurement {
    texts: Vec<LabelText>,
    skipped: Vec<(String, String)>,
}

/// JavaScript that defines `flatParent`, the element above a node in the
/// flat tree; `clippingParent`, the element whose overflow can clip an
/// element; and `clip`, the part of the box `sides` ({left, top, right,
/// bottom}, in the viewport) that the clipping ancestors from `ancestor` up
/// leave showing, or null when they cut it all off. The root's overflow
/// applies to the viewport, as does the body's when the root lets overflow
/// through, so neither clips. A scroll container clips like any other
/// ancestor, so the board lists no row scrolled out of its box,
/// as the iOS element list does.
macro_rules! clipping_js {
    () => {
        r#"
  // The element above a node in the flat tree: a node at the top of a shadow
  // tree (the text of an input) sits under its host.
  const flatParent = (node) =>
    node.parentElement || (node.parentNode instanceof ShadowRoot ? node.parentNode.host : null);
  const clippingParent = (element, style) => {
    // Overflow between a positioned box and its containing block does not clip it.
    if (element instanceof HTMLElement && (style.position === 'absolute' || style.position === 'fixed')) {
      return element.offsetParent;
    }
    return flatParent(element);
  };
  const clip = (sides, ancestor) => {
    let {left, top, right, bottom} = sides;
    const root = document.documentElement;
    const rootStyle = getComputedStyle(root);
    const viewportBody = rootStyle.overflowX === 'visible' && rootStyle.overflowY === 'visible'
      ? document.body : null;
    while (ancestor && ancestor !== root && left < right && top < bottom) {
      const style = getComputedStyle(ancestor);
      const clips = ancestor !== viewportBody && style.display !== 'inline' && style.display !== 'contents';
      const clipsX = clips && style.overflowX !== 'visible';
      const clipsY = clips && style.overflowY !== 'visible';
      if (clipsX || clipsY) {
        const box = ancestor.getBoundingClientRect();
        const clientLeft = box.left + ancestor.clientLeft;
        const clientTop = box.top + ancestor.clientTop;
        if (clipsX) {
          left = Math.max(left, clientLeft);
          right = Math.min(right, clientLeft + ancestor.clientWidth);
        }
        if (clipsY) {
          top = Math.max(top, clientTop);
          bottom = Math.min(bottom, clientTop + ancestor.clientHeight);
        }
      }
      ancestor = clippingParent(ancestor, style);
    }
    return left < right && top < bottom ? {left, top, right, bottom} : null;
  };
"#
    };
}
pub(crate) use clipping_js;

macro_rules! geometry_js {
    ($labels:expr, $measure_labels:literal) => {
concat!(
    r#"function({frame, halfRule}, boxingGlyphs, boxedByLine) {
  // The nearest component above a DOM node in React's tree: the first fiber
  // up from the node's own (or its nearest ancestor's) whose type is one.
  const componentOf = (node) => {
    for (let dom = node; dom; dom = dom.parentNode) {
      const key = Object.keys(dom).find((k) => k.startsWith('__reactFiber$'));
      if (!key) continue;
      const known = window.__buildsShots.components();
      for (let fiber = dom[key]; fiber; fiber = fiber.return) {
        const name = known.get(fiber.elementType) || known.get(fiber.type);
        if (name) return name;
      }
      return null;
    }
    return null;
  };
  // What a role=textbox element holds: its text without the descendants
  // hidden from the accessibility tree (a placeholder drawn inside it).
  const typed = (field) => {
    const copy = field.cloneNode(true);
    copy.querySelectorAll('[aria-hidden="true"]').forEach((n) => n.remove());
    return copy.textContent;
  };
"#,
    clipping_js!(),
    r#"  const visible = (rect, ancestor) => clip({
    left: Math.max(rect.left, frame.x),
    top: Math.max(rect.top, frame.y),
    right: Math.min(rect.right, frame.x + frame.width),
    bottom: Math.min(rect.bottom, frame.y + frame.height),
  }, ancestor);
  // Chrome hit-tests viewport coordinates. Scroll to a point outside the
  // viewport and restore the scroll position after the hit test.
  const inViewport = (x, y) => x >= 0 && y >= 0 && x < innerWidth && y < innerHeight;
  const hitAt = (x, y, hit) => {
    if (inViewport(x, y)) return hit(x, y);
    const [sx, sy] = [window.scrollX, window.scrollY];
    try {
      window.scrollTo({left: sx + x - innerWidth / 2, top: sy + y - innerHeight / 2, behavior: 'instant'});
      const viewX = x - (window.scrollX - sx);
      const viewY = y - (window.scrollY - sy);
      return inViewport(viewX, viewY) ? hit(viewX, viewY) : null;
    } finally {
      window.scrollTo({left: sx, top: sy, behavior: 'instant'});
    }
  };
  const withPointerEvents = (element, hit) => {
    const prior = element.style.getPropertyValue('pointer-events');
    const priority = element.style.getPropertyPriority('pointer-events');
    element.style.setProperty('pointer-events', 'auto', 'important');
    try {
      return hit();
    } finally {
      if (prior) element.style.setProperty('pointer-events', prior, priority);
      else element.style.removeProperty('pointer-events');
    }
  };
  // Whether the page draws another element over a point of the box's visible
  // part ('covered'): the topmost element there is none inside the node's own
  // element and none that holds it. 'untested' when a point could not be
  // asked. An element that turns pointer events off is asked with them on.
  const coverOf = (element, seen) => {
    if (!element) return 'untested';
    return withPointerEvents(element, () => {
      const width = seen.right - seen.left;
      const height = seen.bottom - seen.top;
      let untested = false;
      for (const [fx, fy] of [[0.1, 0.5], [0.5, 0.5], [0.9, 0.5], [0.5, 0.15], [0.5, 0.85]]) {
        const top = hitAt(seen.left + width * fx, seen.top + height * fy,
          (x, y) => document.elementFromPoint(x, y));
        if (!top) {
          untested = true;
        } else if (!element.contains(top) && !top.contains(element)) {
          return 'covered';
        }
      }
      return untested ? 'untested' : 'clear';
    });
  };
"#,
    $labels,
    r#"  const isText = this.nodeType === 3;
  let rect;
  if (isText) {
    const range = document.createRange();
    range.selectNodeContents(this);
    rect = range.getBoundingClientRect();
    // The Mac boxes a text by its lines: each line is as high as its style's
    // line height, with the glyphs centred in it. The range measures the
    // glyphs' own room, which a line height left to the font boxes as it is.
    const lineHeight = parseFloat(getComputedStyle(this.parentElement).lineHeight);
    const first = range.getClientRects()[0];
    if (boxedByLine && first && !Number.isNaN(lineHeight)) {
      const half = (lineHeight - first.height) / 2;
      rect = new DOMRect(rect.x, rect.y - half, rect.width, rect.height + 2 * half);
    }
  } else if (this.getBoundingClientRect) {
    rect = this.getBoundingClientRect();
  } else {
    return null;
  }
  // A button or link (by the node's role on its platform, which sets
  // `boxingGlyphs`, the glyph selector) that holds a glyph is boxed as the
  // Mac boxes it: by the glyph's ink, not its room. A glyph's element is its
  // ink and its margins are the rest of its room, so each side of the
  // control's box that its room reaches moves in to the ink.
  let bounds = {x: rect.x, y: rect.y, width: rect.width, height: rect.height};
  if (boxingGlyphs !== null) {
    const sides = {left: rect.left, top: rect.top, right: rect.right, bottom: rect.bottom};
    for (const glyph of this.querySelectorAll(boxingGlyphs)) {
      const ink = glyph.getBoundingClientRect();
      const margin = getComputedStyle(glyph);
      const room = {
        left: ink.left - parseFloat(margin.marginLeft),
        top: ink.top - parseFloat(margin.marginTop),
        right: ink.right + parseFloat(margin.marginRight),
        bottom: ink.bottom + parseFloat(margin.marginBottom),
      };
      // Layout rounds a margin to 1/64 pt, so the room's edge may miss the
      // control's by a few hundredths of a point.
      const reaches = (side) => Math.abs(room[side] - sides[side]) <= 0.1;
      for (const side of ['left', 'top']) {
        if (reaches(side)) sides[side] = Math.max(sides[side], ink[side]);
      }
      for (const side of ['right', 'bottom']) {
        if (reaches(side)) sides[side] = Math.min(sides[side], ink[side]);
      }
    }
    bounds = {
      x: sides.left,
      y: sides.top,
      width: sides.right - sides.left,
      height: sides.bottom - sides.top,
    };
  }
  const element = isText ? flatParent(this) : this;
  const style = element ? getComputedStyle(element) : null;
  const seen = visible(rect, isText ? element : clippingParent(element, style));
  if (!seen) {
    return {visibility: 'clipped'};
  }
  // An element (a row, say) that fits in the room its clipping ancestors
  // leave counts as shown only when at least half of its height shows, as
  // the iOS element list counts it, so a sliver of a row at a bar's edge is
  // no row on either side. An element taller than that room can never show
  // whole, so any part of it shows. A text's lines clip one by one, so any
  // part of a text shows.
  const room = isText || !halfRule ? null
    : visible({left: rect.left, right: rect.right, top: -1e9, bottom: 1e9}, clippingParent(element, style));
  if (rect.height > 0 && room && rect.height <= room.bottom - room.top
      && seen.bottom - seen.top < rect.height / 2) {
    return {visibility: 'sliver'};
  }
  const clippedPartly = rect.width - (seen.right - seen.left) > 0.5
    || rect.height - (seen.bottom - seen.top) > 0.5;
  // Something drawn over the box decides first: a cut box with nothing over
  // it still shows its own pixels.
  const over = coverOf(element, seen);
  const cover = over !== 'covered' && clippedPartly ? 'clipped' : over;
  return {
    ...(isText ? {
      node: 'text',
      spoken: element && element.childNodes.length === 1
        ? element.getAttribute('aria-label') || null : null,
    } : {
      node: 'element',
      labels: "#, $measure_labels, r#",
      placeholder: typeof this.placeholder === 'string' && this.placeholder
        ? this.placeholder : null,
      field_value: (this.tagName === 'INPUT' || this.tagName === 'TEXTAREA') ? this.value
        : this.getAttribute('role') === 'textbox' ? typed(this) : null,
      value_text: this.getAttribute('aria-valuetext') || null,
      current: this.hasAttribute('aria-current')
        && this.getAttribute('aria-current') !== 'false',
      secret: this.tagName === 'INPUT' && this.type === 'password',
    }),
    visibility: 'visible',
    bounds,
    size: style ? parseFloat(style.fontSize) : null,
    weight: style ? parseInt(style.fontWeight, 10) : null,
    color: style ? style.color : null,
    in_selected: element !== null
      && element.closest('[aria-selected]')?.getAttribute('aria-selected') === 'true',
    component: componentOf(this),
    cover,
  };
}"#
)
    };
}
const GEOMETRY: &str = geometry_js!("", "null");
const GEOMETRY_WITH_LABELS: &str = geometry_js!(
    include_str!("control_labels.js"),
    "controlLabels(this, bounds)"
);

/// `rgb(r, g, b)` or `rgba(r, g, b, a)` with channels up to 255, or
/// `color(srgb r g b)` or `color(srgb r g b / a)` with channels up to 1, as
/// `#RRGGBBAA`; anything else is not guessed.
fn srgb(css: &str) -> Option<String> {
    let (channels, alpha, full): (Vec<&str>, _, _) = match css.strip_prefix("color(srgb ") {
        Some(inner) => {
            let inner = inner.strip_suffix(')')?;
            let (channels, alpha) = match inner.split_once('/') {
                Some((channels, alpha)) => (channels, Some(alpha)),
                None => (inner, None),
            };
            (channels.split_whitespace().collect(), alpha, 1.0)
        }
        None => {
            let inner = css
                .strip_prefix("rgba(")
                .or_else(|| css.strip_prefix("rgb("))?
                .strip_suffix(')')?;
            let mut parts: Vec<&str> = inner.split(',').collect();
            let alpha = if parts.len() == 4 { parts.pop() } else { None };
            (parts, alpha, 255.0)
        }
    };
    let [r, g, b] = channels[..] else {
        return None;
    };
    // The byte of a part that is whole at <full>.
    let byte = |part: &str, full: f64| {
        let value = part.trim().parse::<f64>().ok()?;
        Some((value / full * 255.0).round().clamp(0.0, 255.0) as u8)
    };
    let a = match alpha {
        Some(alpha) => byte(alpha, 1.0)?,
        None => 255,
    };
    let (r, g, b) = (byte(r, full)?, byte(g, full)?, byte(b, full)?);
    Some(format!("#{r:02X}{g:02X}{b:02X}{a:02X}"))
}

fn string(value: &Option<AxValue>) -> Option<String> {
    match value.as_ref()?.value.as_ref()? {
        serde_json::Value::String(s) => Some(s.clone()),
        serde_json::Value::Number(n) => Some(n.to_string()),
        serde_json::Value::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

/// The node's name and where Chrome took it from: an attribute or a related
/// element it used is the board's, anything else is computed.
fn name(node: &AxNode) -> Option<Name> {
    let text = string(&node.name)?;
    let origin = match node.name.as_ref().and_then(|n| n.sources.as_ref()) {
        None => Origin::Unsent,
        Some(sources)
            if sources.iter().any(|source| {
                matches!(
                    source.r#type,
                    AxValueSourceType::Attribute | AxValueSourceType::RelatedElement
                ) && source.superseded != Some(true)
                    && source.value.is_some()
            }) =>
        {
            Origin::Given
        }
        Some(_) => Origin::Computed,
    };
    Some(Name { text, origin })
}

fn raw(node: &AxNode) -> Raw {
    let property = |name: AxPropertyName| {
        node.properties
            .iter()
            .flatten()
            .find(|p| p.name == name)
            .map(|p| string(&Some(p.value.clone())))
    };
    Raw {
        id: node.node_id.inner().clone(),
        backend: node.backend_dom_node_id.map(|b| *b.inner()),
        children: node
            .child_ids
            .iter()
            .flatten()
            .map(|c: &AxNodeId| c.inner().clone())
            .collect(),
        ignored: node.ignored,
        chrome_role: string(&node.role).unwrap_or_default(),
        name: name(node),
        value: string(&node.value),
        checked: property(AxPropertyName::Checked).flatten(),
        selected: property(AxPropertyName::Selected)
            .flatten()
            .map(|s| s == "true"),
        disabled: property(AxPropertyName::Disabled)
            .flatten()
            .is_some_and(|d| d == "true"),
        focused: property(AxPropertyName::Focused)
            .flatten()
            .is_some_and(|f| f == "true"),
        has_popup: property(AxPropertyName::HasPopup)
            .flatten()
            .is_some_and(|p| p != "false"),
        ..Raw::default()
    }
}

/// The elements visible in `frame`, in reading order. <glyph> selects the
/// glyphs whose ink boxes a button or link (`shots-glyph`).
pub(crate) async fn elements(
    page: &DrawPage,
    frame: Bounds,
    glyph: Option<&str>,
    platform: Platform,
) -> Result<Vec<Element>, ReadError> {
    build(&gather(page, frame, glyph, platform).await?, platform)
}

fn relative_to(mut bounds: Bounds, origin: (f64, f64)) -> Bounds {
    bounds.x -= origin.0;
    bounds.y -= origin.1;
    bounds
}

/// The boxes of the elements <selector> matches inside <scope> (a JavaScript
/// expression for the node to search under), measured from `origin`.
async fn boxes(
    page: &DrawPage,
    scope: &str,
    selector: &str,
    origin: (f64, f64),
) -> Result<Vec<Bounds>, ReadError> {
    Ok(marks(page, scope, selector, origin)
        .await?
        .into_iter()
        .map(|mark| mark.bounds)
        .collect())
}

/// The boxes of elements that <selectors> match inside <scope>, measured
/// from <origin>. A scope is a JavaScript expression for a node.
pub(crate) async fn selected_boxes(
    page: &DrawPage,
    selectors: &[String],
    scope: &str,
    origin: (f64, f64),
) -> Result<Vec<Bounds>, ReadError> {
    if selectors.is_empty() {
        return Ok(Vec::new());
    }
    boxes(page, scope, &selectors.join(", "), origin).await
}

/// The boxes of the preview slots, the elements <slot> selects
/// (`shots-slot`), inside <scope> (a JavaScript expression for a node, such
/// as `document`), measured from `origin`; none with no selector. The
/// comparison leaves out what either side draws inside them (shots/src/compare.rs).
pub(crate) async fn slots(
    page: &DrawPage,
    slot: Option<&str>,
    scope: &str,
    origin: (f64, f64),
) -> Result<Vec<Bounds>, ReadError> {
    match slot {
        Some(slot) => boxes(page, scope, slot, origin).await,
        None => Ok(Vec::new()),
    }
}

/// An element a marker selects: its box, measured from the frame's origin,
/// and its text.
#[derive(Debug, Clone, Deserialize)]
pub(crate) struct Mark {
    pub(crate) bounds: Bounds,
    pub(crate) text: String,
}

impl Mark {
    /// The one field of <elements> that the mark is drawn on, by its index:
    /// the field whose box has the mark's middle. Where a picker's field lies
    /// over a field of the page, both boxes can have it, and the mark is on
    /// the one that nothing covers.
    fn field(&self, elements: &[Element]) -> Option<usize> {
        elements
            .iter()
            .enumerate()
            .filter(|(_, e)| e.role == Role::Field && self.bounds.middle_within(e.bounds))
            .max_by_key(|(_, field)| field.cover != Cover::Covered)
            .map(|(index, _)| index)
    }
}

/// What a board draws of its fields' focus and text selection: the elements
/// its app's `shots-focus` and `shots-selection` select.
#[derive(Debug, Default)]
pub(crate) struct FieldMarks {
    /// None when the app's boards mark no focus, and so state none.
    pub(crate) focus: Option<Vec<Mark>>,
    pub(crate) selection: Vec<Mark>,
}

impl FieldMarks {
    /// Gives each field of <elements> the focus and the text selection that
    /// its marks draw ([`Mark::field`]): when the boards mark the focus, a
    /// field has it or not, and a field holds the words of its selection mark.
    pub(crate) fn apply(&self, elements: &mut [Element]) {
        let focused: Option<Vec<usize>> = self
            .focus
            .as_ref()
            .map(|marks| marks.iter().filter_map(|m| m.field(elements)).collect());
        let selected: Vec<(usize, &Mark)> = self
            .selection
            .iter()
            .filter_map(|mark| Some((mark.field(elements)?, mark)))
            .collect();
        for (index, field) in elements.iter_mut().enumerate() {
            if field.role != Role::Field {
                continue;
            }
            if let Some(focused) = &focused {
                field.focused = Some(focused.contains(&index));
            }
            field.selection = selected
                .iter()
                .find(|(at, _)| *at == index)
                .map(|(_, mark)| words(&mark.text))
                .filter(|selected| !selected.is_empty());
        }
    }
}

/// The marks <selector> selects inside <scope> (a JavaScript expression for
/// the node to search under), measured from `origin`.
async fn marks(
    page: &DrawPage,
    scope: &str,
    selector: &str,
    origin: (f64, f64),
) -> Result<Vec<Mark>, ReadError> {
    let selector = serde_json::to_string(selector).expect("a string serializes");
    let marks: Vec<Mark> = page
        .evaluate(format!(
            "[...{scope}.querySelectorAll({selector})].map(e => {{ \
             const r = e.getBoundingClientRect(); \
             return {{bounds: {{x: r.x, y: r.y, width: r.width, height: r.height}}, \
             text: e.textContent}}; }})"
        ))
        .await
        .map_err(protocol)?
        .into_value()
        .map_err(protocol)?;
    Ok(marks
        .into_iter()
        .map(|mark| Mark {
            bounds: relative_to(mark.bounds, origin),
            ..mark
        })
        .collect())
}

/// The focus and text selection marks inside <scope> (a JavaScript
/// expression for a node, such as `document`), measured from `origin`, that
/// <focus> and <selection> select (`shots-focus`, `shots-selection`).
pub(crate) async fn field_marks(
    page: &DrawPage,
    focus: Option<&str>,
    selection: Option<&str>,
    scope: &str,
    origin: (f64, f64),
) -> Result<FieldMarks, ReadError> {
    let focus = match focus {
        Some(selector) => Some(marks(page, scope, selector, origin).await?),
        None => None,
    };
    let selection = match selection {
        Some(selector) => marks(page, scope, selector, origin).await?,
        None => Vec::new(),
    };
    Ok(FieldMarks { focus, selection })
}

/// What Chrome reports of a window element.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WindowStyle {
    frame: Bounds,
    /// The radius of the top-left corner, in points.
    radius: f64,
    /// The computed `corner-shape`, such as `superellipse(1.585)`.
    corner_shape: String,
}

/// The window drawn inside <scope> (a JavaScript expression for a node, such
/// as `document`), measured from the top-left corner of `frame`: the frame and
/// corner curve of the first window element, one that <window> selects
/// (`shots-window`). A scope with no window element, or no selector, draws its
/// whole `frame` with square corners. The comparison reads the corners of a
/// native window against this shape.
pub(crate) async fn window(
    page: &DrawPage,
    window: Option<&str>,
    scope: &str,
    frame: Bounds,
) -> Result<WindowShape, ReadError> {
    let styles: Vec<WindowStyle> = match window {
        None => Vec::new(),
        Some(selector) => {
            let selector = serde_json::to_string(selector).expect("a string serializes");
            page.evaluate(format!(
                "[...{scope}.querySelectorAll({selector})].slice(0, 1).map(e => {{ \
             const r = e.getBoundingClientRect(); const s = getComputedStyle(e); \
             return {{frame: {{x: r.x, y: r.y, width: r.width, height: r.height}}, \
             radius: parseFloat(s.borderTopLeftRadius), cornerShape: s.cornerShape}}; }})"
            ))
            .await
            .map_err(protocol)?
            .into_value()
            .map_err(protocol)?
        }
    };
    let Some(style) = styles.into_iter().next() else {
        return Ok(WindowShape {
            frame: Bounds {
                x: 0.0,
                y: 0.0,
                ..frame
            },
            radius: 0.0,
            exponent: 2.0,
        });
    };
    Ok(WindowShape {
        frame: relative_to(style.frame, (frame.x, frame.y)),
        radius: style.radius,
        exponent: curve_exponent(&style.corner_shape)?,
    })
}

/// The exponent of the curve a computed `corner-shape` draws: `round` is
/// `superellipse(1)`, `bevel` is `superellipse(0)`, and `superellipse(k)`
/// has the exponent 2^k.
fn curve_exponent(shape: &str) -> Result<f64, ReadError> {
    let k = match shape {
        "round" => Some(1.0),
        "bevel" => Some(0.0),
        _ => shape
            .strip_prefix("superellipse(")
            .and_then(|rest| rest.strip_suffix(')'))
            .and_then(|k| k.parse::<f64>().ok()),
    };
    k.map(f64::exp2)
        .ok_or_else(|| ReadError::CornerShape(shape.to_string()))
}

/// The elements under the DOM node `backend`, in reading order, with boxes
/// measured from the top-left corner of its screenshot `frame`.
pub(crate) async fn elements_in(
    page: &DrawPage,
    backend: i64,
    frame: Bounds,
    glyph: Option<&str>,
    platform: Platform,
) -> Result<Vec<Element>, ReadError> {
    let raw = gather(page, frame, glyph, platform).await?;
    build(&subtree(&raw, backend)?, platform)
}

/// The node describing DOM node `backend` and everything under it, the node
/// first.
fn subtree(raw: &[Raw], backend: i64) -> Result<Vec<Raw>, ReadError> {
    let by_id: HashMap<&str, &Raw> = raw.iter().map(|n| (n.id.as_str(), n)).collect();
    let root = raw
        .iter()
        .find(|n| n.backend == Some(backend))
        .ok_or_else(|| ReadError::NoNode(format!("DOM node {backend}")))?;
    Ok(pre_order(root, &by_id)?.into_iter().cloned().collect())
}

async fn gather(
    page: &DrawPage,
    frame: Bounds,
    glyph: Option<&str>,
    platform: Platform,
) -> Result<Vec<Raw>, ReadError> {
    let clipping = Clipping {
        frame,
        half_rule: platform == Platform::Ios,
    };
    let clipping_argument = CallArgument::builder()
        .value(serde_json::to_value(clipping).map_err(protocol)?)
        .build();
    page.run(EnableParams::default()).await.map_err(protocol)?;
    let tree = page
        .run(GetFullAxTreeParams::default())
        .await
        .map_err(protocol)?;
    // Each box is measured as the board draws it, after any transform that
    // places it, as the picture shows it.
    let mut nodes = Vec::new();
    let mut slivers = Vec::new();
    for node in &tree.result.nodes {
        let mut raw = raw(node);
        if !raw.ignored && !STRUCTURE.contains(&raw.chrome_role.as_str()) {
            let role = Role::for_node(&raw, platform);
            let boxing = glyph.filter(|_| ink_boxed(role));
            match measure(
                page,
                node,
                &clipping_argument,
                boxing,
                backend::of(platform).spanning_title_box,
                role.has_visible_labels()
                    && raw.name.as_ref().is_some_and(|n| !n.text.trim().is_empty()),
            )
            .await?
            {
                Ok(Measurement::Clipped) => raw.ignored = true,
                Ok(Measurement::Sliver) => {
                    raw.ignored = true;
                    slivers.push(raw.id.clone());
                }
                Ok(Measurement::Visible(mut geometry)) => {
                    geometry.bounds = relative_to(geometry.bounds, (frame.x, frame.y));
                    let current = match &geometry.node {
                        DomNode::Element(element) => element.current,
                        DomNode::Text { .. } => false,
                    };
                    if (current || geometry.in_selected) && raw.selected.is_none() {
                        raw.selected = Some(true);
                    }
                    if let DomNode::Element(element) = &geometry.node {
                        if let Some(labels) = &element.labels {
                            for (words, why) in &labels.skipped {
                                crate::log::note(format_args!(
                                    "line breaks of “{words}” not compared: {why}"
                                ));
                            }
                        }
                        // Chrome gives an empty field its placeholder as its
                        // accessibility value; the DOM holds what is typed.
                        if matches!(raw.chrome_role.as_str(), "textbox" | "searchbox") {
                            if let Some(value) = element.field_value.clone() {
                                raw.value = Some(value);
                            }
                            raw.secret = element.secret;
                        }
                        if backend::of(platform).range_value_is_spoken
                            && raw.chrome_role == "slider"
                            && let Some(text) = element.value_text.clone()
                        {
                            raw.value = Some(text);
                        }
                    }
                    raw.geometry = Some(*geometry);
                }
                Err(why) => raw.no_box = Some(why),
            }
        }
        nodes.push(raw);
    }
    // Each measured text, by its place in <nodes> and its DOM node.
    let texts: Vec<(usize, i64)> = nodes
        .iter()
        .enumerate()
        .filter(|(_, node)| node.geometry.is_some() && Role::for_node(node, platform) == Role::Text)
        .filter_map(|(at, node)| node.backend.map(|backend| (at, backend)))
        .collect();
    let backends: Vec<i64> = texts.iter().map(|&(_, backend)| backend).collect();
    for ((at, _), family) in texts.into_iter().zip(families(page, &backends).await?) {
        nodes[at].family = family;
    }
    // A sliver goes with all it holds, as the iOS element list leaves it.
    let mut index: HashMap<String, usize> = HashMap::new();
    for (at, node) in nodes.iter().enumerate() {
        index.insert(node.id.clone(), at);
    }
    while let Some(id) = slivers.pop() {
        for child in nodes[index[&id]].children.clone() {
            if let Some(&at) = index.get(&child) {
                nodes[at].ignored = true;
                slivers.push(child);
            }
        }
    }
    Ok(nodes)
}

/// The family of the face Chrome drew most glyphs of each DOM node of
/// <backends> in, as the face names itself; none for a node Chrome drew no
/// glyph of, and for one the DOM domain gives no node id, which the log names.
async fn families(page: &DrawPage, backends: &[i64]) -> Result<Vec<Option<String>>, ReadError> {
    if backends.is_empty() {
        return Ok(Vec::new());
    }
    // The CSS domain reads fonts by node id, which a node gets once the DOM
    // domain has sent the document.
    page.run(GetDocumentParams::default())
        .await
        .map_err(protocol)?;
    page.run(CssEnableParams::default())
        .await
        .map_err(protocol)?;
    let pushed = page
        .run(PushNodesByBackendIdsToFrontendParams::new(
            backends.iter().map(|&b| BackendNodeId::new(b)).collect(),
        ))
        .await
        .map_err(protocol)?;
    let mut families = Vec::with_capacity(backends.len());
    for (node, backend) in pushed.result.node_ids.into_iter().zip(backends) {
        // The DOM domain answers 0 for a backend node it cannot push to
        // the front end, which CSS can read no font of.
        if *node.inner() == 0 {
            crate::log::note(format_args!(
                "font family of the text of DOM node {backend} not read: the DOM domain pushes no node for it"
            ));
            families.push(None);
            continue;
        }
        let fonts = page
            .run(GetPlatformFontsForNodeParams::new(node))
            .await
            .map_err(protocol)?
            .result
            .fonts;
        families.push(
            fonts
                .into_iter()
                .max_by(|a, b| a.glyph_count.total_cmp(&b.glyph_count))
                .map(|font| font.family_name),
        );
    }
    Ok(families)
}

/// Whether a node of <role>, its role on its platform (`Role::for_node`), is
/// boxed by the ink of the glyphs it holds, as the Mac boxes a button or link.
/// The Mac boxes any other role, a pop-up among them, by its whole frame.
fn ink_boxed(role: Role) -> bool {
    matches!(role, Role::Button | Role::Link)
}

/// Whether the DOM node <node> describes is clipped, its box and style if it
/// is visible, or why Chrome gave it no box.
async fn measure(
    page: &DrawPage,
    node: &AxNode,
    clipping: &CallArgument,
    boxing_glyphs: Option<&str>,
    boxed_by_line: bool,
    reads_labels: bool,
) -> Result<Result<Measurement, &'static str>, ReadError> {
    let Some(backend) = node.backend_dom_node_id else {
        return Ok(Err("the accessibility node describes no DOM node"));
    };
    let node = ResolveNodeParams::builder()
        .backend_node_id(backend)
        .build();
    let function = if reads_labels {
        GEOMETRY_WITH_LABELS
    } else {
        GEOMETRY
    };
    let arguments = vec![
        clipping.clone(),
        CallArgument::builder()
            .value(boxing_glyphs.map_or(serde_json::Value::Null, serde_json::Value::from))
            .build(),
        CallArgument::builder()
            .value(serde_json::Value::Bool(boxed_by_line))
            .build(),
    ];
    let returned = page
        .call_on(node, function, arguments)
        .await
        .map_err(|e| ReadError::Protocol(format!("measuring a board node: {e}")))?;
    let Some(returned) = returned else {
        return Ok(Err("Chrome resolved no object for its DOM node"));
    };
    match returned.value {
        Some(value) if !value.is_null() => Ok(Ok(serde_json::from_value(value).map_err(protocol)?)),
        _ => Ok(Err("its DOM node has no box to measure")),
    }
}

#[cfg(test)]
#[path = "read_tests.rs"]
mod tests;

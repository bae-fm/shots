//! `findings.json`, written beside the report's `index.html`: each finding and
//! warning of the pairs a run checked, as a record with its kind and its
//! numbers and names in fields, so that a reader groups them without reading
//! the sentences. builds keeps the file with the report and groups it by cause
//! (`builds shots findings --by-cause`).
//!
//! The file is one object: `version`, the comparison version of the checker
//! that wrote it, and `capture_version`, the capture version of the checker
//! that made the pictures it compares (`builds shots version`); `commit`, the commit the run checked;
//! `scenes`, every pair the run checked; `boards`, the hash of each pair's board
//! (drawing/src/design.rs's hash of everything its picture depends on), by scene; `seen`, the elements of each pair's
//! board and shot that the comparison read; `failed`, each selected scene the
//! capture wrote no usable shot of, with its `error`; `sizes`, each pair's board and shot
//! sizes in points, by scene, at which a reader shows the report's pictures
//! side by side; `components`, each design-system
//! component with a preview, once for each app that draws it, with the
//! shots of its preview's rows in the preview's order, whether or not the run
//! checked them, so that a reader shows a component's rows and which of them
//! the run has a pair for (the dashboard's component page); and `findings`,
//! the records pair by pair, each pair's findings before its warnings; and
//! `failing`, the scenes that fail the run; and `added`, the checked scenes
//! that the branch adds, absent when it adds none. A later
//! run compares its pairs with the file (before.rs).
//!
//! A record holds the pair's name (`scene`), its `level` (`finding` or
//! `warning`), its `kind`, the sentence the run printed,
//! the design-system `component` that draws the board element it names
//! (absent when it names none, or no component draws it), and its kind's
//! fields: the `element` it names (its role and words), and lengths in points
//! rounded to a tenth as the sentence writes them. A positive `dx` is right and a positive `dy` is down, in the shot
//! against the board. A warning that fails the run, since the before run
//! lacks it, also holds `new`. A warning of a kind that `shots-failing` names
//! for its app (failing.rs) is recorded as a finding.

use crate::before::Against;
use crate::capture::Failed;
use crate::compare::colour::{Rgb, hex};
use crate::compare::normalize::Entry;
use crate::compare::regions::Region;
use crate::compare::spaces::Gap;
use crate::compare::{Aspect, Finding, Part, PictureSide, Warning};
use crate::component_files::Listing;
use crate::verify::{Analysis, Checked, Outcome};
use boards::app_build::Harnesses;
use boards::component_key::ComponentKey;
use boards::segment::is_segment;
use drawing::element_list::{Bounds, ElementList, Role, Size};
use drawing::failing::WarningKind;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// The file's name in the report's folder.
pub(crate) const FILE: &str = "findings.json";

#[derive(Serialize)]
struct File<'a> {
    /// The version, commit, scenes and findings.
    #[serde(flatten)]
    compared: Compared<'a>,
    failed: Vec<FailedScene>,
    /// How many problems the run found (a declared shot with no board, for
    /// one), each of which fails it.
    problems: usize,
    /// The scenes that fail the run, sorted: a pair whose findings fail it, a
    /// scene the capture wrote no usable shot of, and a shot with a problem.
    /// The run passes when none fails, and builds reads the verdict of one
    /// prefix of a run that took several from the scenes under it.
    failing: Vec<String>,
    sizes: BTreeMap<String, Sizes>,
    components: Vec<Component>,
}

/// A selected scene the capture wrote no usable shot of, and why. It is in no
/// pair, so a later run compares it as a scene the run did not check.
#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct FailedScene {
    pub(crate) scene: String,
    /// The file word of the platform of the scene's app, which a recheck
    /// reads because a failed scene has no element list to give it.
    #[serde(
        serialize_with = "drawing::element_list::platform_word",
        deserialize_with = "drawing::element_list::platform"
    )]
    pub(crate) platform: drawing::names::Platform,
    pub(crate) error: String,
}

/// A pair's board and shot sizes, in points.
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Sizes {
    board: Size,
    shot: Size,
}

impl Sizes {
    pub(crate) fn problem(&self, scene: &str) -> Option<String> {
        for (side, size) in [("board", self.board), ("shot", self.shot)] {
            for (axis, length) in [("width", size.width), ("height", size.height)] {
                if length <= 0.0 {
                    return Some(format!(
                        "the checker recorded {side} {axis} {length} for {scene}, expected a positive length"
                    ));
                }
            }
        }
        None
    }
}

/// A component of one app, and the shot of each row of its preview.
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Component {
    name: String,
    /// The app's name, which builds reads as the name of the lane that took
    /// the shots (daemon/component_shots.rs).
    platform: String,
    pub(crate) rows: Vec<String>,
}

impl Component {
    /// A preview may list other states than the ones the run compared.
    pub(crate) fn problem(&self, declared: &Harnesses) -> Option<String> {
        let Some(key) = ComponentKey::of(&self.name) else {
            return Some(format!(
                "the checker listed an invalid component name {:?}",
                self.name
            ));
        };
        let app = &self.platform;
        let Some(target) = declared.app(app) else {
            return Some(format!(
                "the checker listed an unknown app {app:?} for {}",
                self.name
            ));
        };
        if !key.applies_to(target.platform) {
            return Some(format!(
                "the checker listed {} for {app}, which runs on {}",
                self.name,
                target.platform.word()
            ));
        }
        let prefix = key.prefix(app);
        self.rows.iter().find(|row| !row.strip_prefix(&prefix).is_some_and(is_segment))
            .map(|row| format!("the checker listed {row:?} for {}. Its rows use {prefix} followed by a state name.", self.name))
    }
}

/// Whether a record is a finding or a warning, written as its `level` field.
/// A run with no before run fails on findings only.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "level", rename_all = "lowercase")]
pub(crate) enum Level {
    Finding,
    Warning {
        /// Whether the warning fails the run, since the before run lacks it.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        new: bool,
    },
}

#[derive(Serialize)]
struct Record {
    scene: String,
    #[serde(flatten)]
    level: Level,
    /// The design-system component that draws the board's element the record
    /// names (shots.rs); none when the record names no board element or no
    /// component draws it.
    #[serde(skip_serializing_if = "Option::is_none")]
    component: Option<String>,
    #[serde(flatten)]
    what: What,
    sentence: String,
}

/// A colour as a record writes it, `#RRGGBB`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Hex(pub(crate) Rgb);

impl Serialize for Hex {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&hex(self.0))
    }
}

impl<'de> Deserialize<'de> for Hex {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        let channel = |at: usize| {
            text.get(at..at + 2)
                .and_then(|digits| u8::from_str_radix(digits, 16).ok())
        };
        match (
            text.len() == 7 && text.starts_with('#'),
            channel(1),
            channel(3),
            channel(5),
        ) {
            (true, Some(r), Some(g), Some(b)) => Ok(Self([r, g, b])),
            _ => Err(serde::de::Error::custom(format!(
                "{text:?} is no #RRGGBB colour"
            ))),
        }
    }
}

/// A move right by `dx` and down by `dy`, as a record gives it.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Shift {
    dx: f64,
    dy: f64,
}

/// An element as a record names it.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Element {
    pub(crate) role: Role,
    words: String,
}

impl From<&Entry> for Element {
    fn from(entry: &Entry) -> Self {
        Self {
            role: entry.kind,
            words: entry.words.clone(),
        }
    }
}

/// A record's kind and the fields of its kind. A later run reads the
/// findings of a before run back as these (before.rs).
#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub(crate) enum What {
    Missing {
        element: Element,
    },
    Extra {
        element: Element,
    },
    OutOfOrder {
        element: Element,
    },
    /// `element` holds the board's role.
    RoleDiffers {
        element: Element,
        shot_role: Role,
    },
    StateDiffers {
        element: Element,
        aspect: Aspect,
        board: String,
        shot: String,
    },
    Moved {
        element: Element,
        dx: f64,
        dy: f64,
    },
    Resized {
        element: Element,
        dw: f64,
        dh: f64,
    },
    FontSize {
        element: Element,
        board: f64,
        shot: f64,
    },
    FontWeight {
        element: Element,
        board: u32,
        shot: u32,
    },
    FontFamily {
        element: Element,
        board: String,
        shot: String,
    },
    Colour {
        element: Element,
        part: Part,
        board: Hex,
        shot: Hex,
        delta: f64,
    },
    /// `side` is the side that draws `colour`.
    ForegroundColour {
        element: Element,
        side: PictureSide,
        colour: Hex,
    },
    TextColourUnavailable {
        element: Element,
    },
    FontUnavailable {
        element: Element,
    },
    /// `ratio` is the board's ink over the shot's in the text's box, at the
    /// board's weight `board`.
    InkWeight {
        element: Element,
        board: u32,
        ratio: f64,
    },
    /// `gap` gives `after`, the word before the run of spaces, and `board`
    /// and `shot`, the run's length in spaces on each side.
    Spaces {
        element: Element,
        #[serde(flatten)]
        gap: Gap,
    },
    /// The shot's picture is `dw` wider and `dh` taller than the board's.
    Size {
        dw: f64,
        dh: f64,
    },
    /// `board` and `shot` are the widths of the text's lines on each side,
    /// top to bottom, in points.
    LineBreaks {
        element: Element,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        label: Option<String>,
        board: Vec<f64>,
        shot: Vec<f64>,
    },
    /// `moved` is the move by which alone the area differs, when it does
    /// (regions.rs `Region`).
    Region {
        x: f64,
        y: f64,
        width: f64,
        height: f64,
        delta: f64,
        #[serde(flatten)]
        moved: Option<Shift>,
    },
    /// The board's box of a stand-in, and how far right of or below it each
    /// edge of the shot's is, zero for an edge that agrees.
    Slot {
        #[serde(flatten)]
        bounds: Bounds,
        left: f64,
        top: f64,
        right: f64,
        bottom: f64,
    },
    WindowCorners,
    /// The fills of the window buttons from left to right.
    WindowButtons {
        board: Vec<Hex>,
        shot: Vec<Hex>,
        delta: f64,
    },
}

impl What {
    /// The kind of warning the record is of; none for a finding's kind.
    pub(crate) fn warning_kind(&self) -> Option<WarningKind> {
        // No wildcard arm, so the compiler makes a new record kind say
        // whether it is a warning.
        match self {
            Self::Missing { .. }
            | Self::Extra { .. }
            | Self::OutOfOrder { .. }
            | Self::RoleDiffers { .. }
            | Self::StateDiffers { .. } => None,
            Self::Moved { .. } => Some(WarningKind::Moved),
            Self::Resized { .. } => Some(WarningKind::Resized),
            Self::FontSize { .. } => Some(WarningKind::FontSize),
            Self::FontWeight { .. } => Some(WarningKind::FontWeight),
            Self::FontFamily { .. } => Some(WarningKind::FontFamily),
            Self::Colour { .. } => Some(WarningKind::Colour),
            Self::ForegroundColour { .. } => Some(WarningKind::ForegroundColour),
            Self::TextColourUnavailable { .. } => Some(WarningKind::TextColourUnavailable),
            Self::FontUnavailable { .. } => Some(WarningKind::FontUnavailable),
            Self::Spaces { .. } => Some(WarningKind::Spaces),
            Self::LineBreaks { .. } => Some(WarningKind::LineBreaks),
            Self::InkWeight { .. } => Some(WarningKind::InkWeight),
            Self::Size { .. } => Some(WarningKind::Size),
            Self::Region { .. } => Some(WarningKind::Region),
            Self::Slot { .. } => Some(WarningKind::Slot),
            Self::WindowCorners => Some(WarningKind::WindowCorners),
            Self::WindowButtons { .. } => Some(WarningKind::WindowButtons),
        }
    }

    /// The kind's word, as a record's `kind` field names it.
    pub(crate) fn kind(&self) -> String {
        let record = serde_json::to_value(self).expect("the records are plain data");
        record["kind"]
            .as_str()
            .expect("a record names its kind")
            .to_string()
    }
}

/// A length rounded to a tenth of a point, as a sentence writes it.
fn tenth(length: f64) -> f64 {
    let rounded = (length * 10.0).round() / 10.0;
    if rounded == 0.0 { 0.0 } else { rounded }
}

impl From<&Finding> for What {
    fn from(finding: &Finding) -> Self {
        match finding {
            Finding::Missing(entry) => Self::Missing {
                element: entry.into(),
            },
            Finding::Extra(entry) => Self::Extra {
                element: entry.into(),
            },
            Finding::OutOfOrder { board, .. } => Self::OutOfOrder {
                element: board.into(),
            },
            Finding::RoleDiffers { board, shot } => Self::RoleDiffers {
                element: board.into(),
                shot_role: shot.kind,
            },
            Finding::StateDiffers {
                board,
                shot,
                aspect,
            } => Self::StateDiffers {
                element: board.into(),
                aspect: *aspect,
                board: aspect.of(board),
                shot: aspect.of(shot),
            },
        }
    }
}

impl From<&Warning> for What {
    fn from(warning: &Warning) -> Self {
        match warning {
            Warning::Moved { entry, dx, dy } => Self::Moved {
                element: entry.into(),
                dx: tenth(*dx),
                dy: tenth(*dy),
            },
            Warning::Resized { entry, dw, dh } => Self::Resized {
                element: entry.into(),
                dw: tenth(*dw),
                dh: tenth(*dh),
            },
            Warning::FontSize { entry, board, shot } => Self::FontSize {
                element: entry.into(),
                board: tenth(*board),
                shot: tenth(*shot),
            },
            Warning::FontWeight { entry, board, shot } => Self::FontWeight {
                element: entry.into(),
                board: *board,
                shot: *shot,
            },
            Warning::FontFamily { entry, board, shot } => Self::FontFamily {
                element: entry.into(),
                board: board.clone(),
                shot: shot.clone(),
            },
            Warning::Colour {
                entry,
                part,
                board,
                shot,
                delta,
            } => Self::Colour {
                element: entry.into(),
                part: *part,
                board: Hex(*board),
                shot: Hex(*shot),
                delta: *delta,
            },
            Warning::ForegroundColour {
                entry,
                side,
                colour,
            } => Self::ForegroundColour {
                element: entry.into(),
                side: *side,
                colour: Hex(*colour),
            },
            Warning::TextColourUnavailable { entry, .. } => Self::TextColourUnavailable {
                element: entry.into(),
            },
            Warning::FontUnavailable { entry } => Self::FontUnavailable {
                element: entry.into(),
            },
            Warning::InkWeight {
                entry,
                board,
                ratio,
            } => Self::InkWeight {
                element: entry.into(),
                board: *board,
                ratio: (ratio * 100.0).round() / 100.0,
            },
            Warning::Spaces { entry, gap } => Self::Spaces {
                element: entry.into(),
                gap: gap.clone(),
            },
            Warning::Size { dw, dh } => Self::Size {
                dw: tenth(*dw),
                dh: tenth(*dh),
            },
            Warning::LineBreaks {
                entry,
                label,
                breaks,
            } => Self::LineBreaks {
                element: entry.into(),
                label: label.clone(),
                board: breaks.board.iter().map(|w| w.round()).collect(),
                shot: breaks.shot.iter().map(|w| w.round()).collect(),
            },
            Warning::Region(Region {
                bounds,
                moved,
                delta,
                ..
            }) => Self::Region {
                x: bounds.x,
                y: bounds.y,
                width: tenth(bounds.width),
                height: tenth(bounds.height),
                delta: *delta,
                moved: moved.map(|(dx, dy)| Shift {
                    dx: tenth(dx),
                    dy: tenth(dy),
                }),
            },
            &Warning::Slot {
                bounds,
                left,
                top,
                right,
                bottom,
            } => Self::Slot {
                bounds: Bounds {
                    x: tenth(bounds.x),
                    y: tenth(bounds.y),
                    width: tenth(bounds.width),
                    height: tenth(bounds.height),
                },
                left: tenth(left),
                top: tenth(top),
                right: tenth(right),
                bottom: tenth(bottom),
            },
            Warning::WindowCorners => Self::WindowCorners,
            Warning::WindowButtons(fills) => Self::WindowButtons {
                board: fills.board.iter().copied().map(Hex).collect(),
                shot: fills.shot.iter().copied().map(Hex).collect(),
                delta: fills.delta,
            },
        }
    }
}

/// The records of the findings and warnings of <checked>, pair by pair, each
/// pair's findings before its warnings.
fn records(checked: &[Checked]) -> Vec<Record> {
    checked
        .iter()
        .flat_map(|pair| {
            records_of(
                &pair.name.to_string(),
                &pair.analysis,
                &pair.board.list,
                &pair.failing,
                |at| pair.warning_is_new(at),
            )
        })
        .collect()
}

/// The records of <analysis>, the comparison of the scene <scene> with its
/// board <board>: its findings before its warnings. <failing> are the warning
/// kinds that count as findings, and <new> says whether the warning at an
/// index fails a run that compares with a before run.
fn records_of(
    scene: &str,
    analysis: &Analysis,
    board: &ElementList,
    failing: &BTreeSet<WarningKind>,
    new: impl Fn(usize) -> bool,
) -> Vec<Record> {
    let component = |entry: Option<&Entry>| {
        entry.and_then(|entry| board.elements[entry.index].component.clone())
    };
    let mut records = Vec::new();
    for finding in &analysis.findings {
        records.push(Record {
            scene: scene.to_string(),
            level: Level::Finding,
            component: component(finding.entries().0),
            what: finding.into(),
            sentence: finding.sentence(),
        });
    }
    // The warnings that count as findings come before the others.
    let mut warnings: Vec<_> = analysis.warnings.iter().enumerate().collect();
    warnings.sort_by_key(|(at, _)| !analysis.is_finding(*at, failing));
    for (at, warning) in warnings {
        records.push(Record {
            scene: scene.to_string(),
            level: if analysis.is_finding(at, failing) {
                Level::Finding
            } else {
                Level::Warning { new: new(at) }
            },
            component: component(warning.entry()),
            what: warning.into(),
            sentence: warning.sentence(),
        });
    }
    records
}

/// Whether a difference fails a scene, as findings.json's `level` says.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Weight {
    Finding,
    Warning,
}

/// One finding or warning of a scene as a test's shots.json writes it
/// (shots_test.rs): a findings.json record without its scene and its
/// measurements.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Difference {
    pub(crate) level: Weight,
    pub(crate) kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) component: Option<String>,
    pub(crate) sentence: String,
}

/// The differences of <analysis>, the comparison of the scene <scene> with its
/// board <board>, in the order of findings.json.
pub(crate) fn differences(
    scene: &str,
    analysis: &Analysis,
    board: &ElementList,
    failing: &BTreeSet<WarningKind>,
) -> Vec<Difference> {
    records_of(scene, analysis, board, failing, |_| false)
        .into_iter()
        .map(|record| Difference {
            level: match record.level {
                Level::Finding => Weight::Finding,
                Level::Warning { .. } => Weight::Warning,
            },
            kind: serde_json::to_value(&record.what)
                .ok()
                .and_then(|what| what["kind"].as_str().map(str::to_string))
                .expect("a record's kind is the tag it serializes"),
            component: record.component,
            sentence: record.sentence,
        })
        .collect()
}

/// The scenes a run compared and the records it made of them.
#[derive(Serialize)]
struct Compared<'a> {
    version: &'a str,
    capture_version: &'a str,
    commit: &'a str,
    scenes: Vec<String>,
    /// The hash of each pair's board, by scene (`Board::hash`): runs
    /// of one scene with the same hash drew the same board.
    boards: BTreeMap<String, String>,
    /// The elements each pair compared, by scene.
    seen: BTreeMap<String, &'a Seen>,
    /// The scenes of the pairs that the branch adds.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    added: Vec<String>,
    findings: Vec<Record>,
}

/// The elements of a pair's board and of its shot that the comparison read,
/// each role and words once. A later run's finding on an element that is in
/// neither list is that element's first observation (before.rs).
#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct Seen {
    pub(crate) board: Vec<Element>,
    pub(crate) shot: Vec<Element>,
}

impl Seen {
    /// The elements of the entries <board> and <shot> that a pair's
    /// comparison read.
    pub(crate) fn of(board: &[Entry], shot: &[Entry]) -> Self {
        let elements = |entries: &[Entry]| {
            let mut found: Vec<Element> = Vec::new();
            for entry in entries {
                let element = Element::from(entry);
                if !found.contains(&element) {
                    found.push(element);
                }
            }
            found
        };
        Self {
            board: elements(board),
            shot: elements(shot),
        }
    }
}

/// The members of a findings.json that comparing its pairs again replaces,
/// each with its new value: the comparison version <version>, the records and
/// elements read of the pairs <checked> and the scenes <failing> that fail the
/// run.
pub(crate) fn rechecked(
    version: &str,
    checked: &[Checked],
    failing: Vec<String>,
) -> [(&'static str, serde_json::Value); 4] {
    let json =
        |value: serde_json::Result<serde_json::Value>| value.expect("the records are plain data");
    [
        ("version", version.into()),
        ("findings", json(serde_json::to_value(records(checked)))),
        ("seen", json(serde_json::to_value(seen(checked)))),
        ("failing", failing.into()),
    ]
}

/// The elements each pair of <checked> compared, by scene.
fn seen(checked: &[Checked]) -> BTreeMap<String, &Seen> {
    checked
        .iter()
        .map(|pair| (pair.name.to_string(), &pair.analysis.seen))
        .collect()
}

/// The scenes <checked> names and the records of their findings.
fn compared<'a>(
    version: &'a str,
    capture_version: &'a str,
    commit: &'a str,
    checked: &'a [Checked],
) -> Compared<'a> {
    Compared {
        version,
        capture_version,
        commit,
        scenes: checked.iter().map(|pair| pair.name.to_string()).collect(),
        boards: checked
            .iter()
            .map(|pair| (pair.name.to_string(), pair.board.hash.clone()))
            .collect(),
        seen: seen(checked),
        added: checked
            .iter()
            .filter(|pair| pair.against == Some(Against::Added))
            .map(|pair| pair.name.to_string())
            .collect(),
        findings: records(checked),
    }
}

/// What fails a run besides its pairs' findings, as the file records it.
#[cfg_attr(test, derive(Default))]
pub(crate) struct Verdict {
    /// How many problems the run found (`File::problems`).
    pub(crate) problems: usize,
    /// The scenes that fail the run (`File::failing`).
    pub(crate) failing: Vec<String>,
}

/// The file's text for the pairs a run of <commit> by the checker of
/// comparison version <version> and capture version <capture_version> checked,
/// the scenes <failed>, the components' preview rows that <listing> holds, and
/// what fails the run besides its pairs (<verdict>).
pub(crate) fn text(
    version: &str,
    capture_version: &str,
    commit: &str,
    checked: &[Checked],
    failed: &[Failed],
    listing: &Listing,
    verdict: Verdict,
) -> String {
    let file = File {
        compared: compared(version, capture_version, commit, checked),
        problems: verdict.problems,
        failing: verdict.failing,
        failed: failed
            .iter()
            .map(|f| FailedScene {
                scene: f.name.to_string(),
                platform: f.name.platform(),
                error: f.why.clone(),
            })
            .collect(),
        sizes: checked
            .iter()
            .map(|pair| {
                let sizes = Sizes {
                    board: pair.board.list.size,
                    shot: pair.shot.size,
                };
                (pair.name.to_string(), sizes)
            })
            .collect(),
        components: listing
            .components
            .iter()
            .map(|component| Component {
                name: component.name.clone(),
                platform: component.app.name.clone(),
                rows: component
                    .rows
                    .iter()
                    .map(|row| row.shot.to_string())
                    .collect(),
            })
            .collect(),
    };
    serde_json::to_string(&file).expect("the records are plain data")
}

/// Writes the file for <outcome>, a run of <commit> by the checker of
/// comparison version <version> and capture version <capture_version>, into
/// the report's folder `dir`.
pub(crate) fn write(
    dir: &Path,
    version: &str,
    capture_version: &str,
    commit: &str,
    outcome: &Outcome,
) -> Result<(), String> {
    let path = dir.join(FILE);
    std::fs::write(
        &path,
        text(
            version,
            capture_version,
            commit,
            &outcome.checked,
            &outcome.failed,
            &outcome.components,
            Verdict {
                problems: outcome.problems.len(),
                failing: outcome.failing_scenes(),
            },
        ),
    )
    .map_err(|e| format!("cannot write {}: {e}", path.display()))
}

#[cfg(test)]
#[path = "findings_file_tests.rs"]
mod tests;

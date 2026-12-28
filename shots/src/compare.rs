//! Comparing a board's element list with a shot's. The hard checks live here:
//! what the shot lacks, what it adds, what it reads in another place, as
//! another kind, or in another state.

pub(crate) mod align;
mod buttons;
mod caret;
pub(crate) mod colour;
mod components;
mod corners;
mod cover;
mod families;
pub(crate) mod geometry;
mod glass;
mod ink;
#[cfg(test)]
pub(crate) use ink::tests::{at, painted};
mod labels;
mod lines;
pub(crate) mod normalize;
pub(crate) mod regions;
pub(crate) mod spaces;
mod weight;
mod window;

use crate::backend;
use crate::shots::Picture;
use align::Step;
use colour::{Rgb, hex};
use drawing::element_list::{Bounds, Element, Role, Size, WindowShape};
use drawing::names::Platform;
pub(crate) use glass::UnreadGlass;
use normalize::{Entry, entries_in, fold_merged};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// A box edge may differ by this many points before it warns.
pub(crate) const EDGE_TOLERANCE: f64 = 2.0;
/// An edge of what an element draws may differ by this many points before it
/// warns. Drawings that agree by eye agree within 0.7 pt, and every
/// difference past 1.5 pt that the reviews of iPhone shots measured was real.
pub(crate) const INK_TOLERANCE: f64 = 1.5;
/// A font size may differ by this many points before it warns.
pub(crate) const FONT_SIZE_TOLERANCE: f64 = 0.5;
/// A CIEDE2000 difference past this warns.
pub(crate) const DELTA_E_TOLERANCE: f64 = 3.0;
/// An edge of a stand-in may differ by this many points before it warns. In
/// CI's runs of bae, drawn stand-ins' edges agree or are 0.33 to 0.67 pt
/// apart, where two renderers round them, and the other differences start at
/// 1 pt.
pub(crate) const SLOT_TOLERANCE: f64 = 0.75;
/// The side of a cell of the region grid, in points.
pub(crate) const REGION_CELL: f64 = 16.0;

/// <length>, or none when it is within [`INK_TOLERANCE`]: a drawn edge's move
/// or a drawing's growth as a warning gives it.
pub(crate) fn past_tolerance(length: f64) -> f64 {
    if length.abs() > INK_TOLERANCE {
        length
    } else {
        0.0
    }
}

/// The tolerances, named, for the report to print.
pub(crate) fn tolerances() -> Vec<String> {
    vec![
        format!("box edges {EDGE_TOLERANCE} pt"),
        format!("drawn edges {INK_TOLERANCE} pt"),
        format!("font size {FONT_SIZE_TOLERANCE} pt"),
        format!("stand-in edges {SLOT_TOLERANCE} pt"),
        format!("colour ΔE {DELTA_E_TOLERANCE}"),
        format!(
            "foreground at least ΔE {} from the background",
            colour::FAR_FROM_BACKGROUND
        ),
        format!("region cells {REGION_CELL} pt"),
        "words read a hyphen (U+2010) and a non-breaking hyphen (U+2011) as a hyphen-minus"
            .to_string(),
        format!(
            "a region is alike when ink up to one pixel apart differs by no more than {} levels in a pixel and {} levels on average, and no line of a cell stands out",
            regions::EDGE_LEVELS,
            regions::RESIDUAL_LEVELS
        ),
    ]
}

/// What differs between a matched board element and shot element.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Aspect {
    Value,
    Enabled,
    Selected,
    /// A field's keyboard focus.
    Focused,
    /// The words a field's text selection holds.
    Selection,
}

impl Aspect {
    /// The state of <entry> in this aspect: its value, `enabled` or
    /// `disabled`, `selected` or `not selected`, `focused` or `not focused`,
    /// the words it selects or none.
    pub(crate) fn of(self, entry: &Entry) -> String {
        let word = match self {
            Self::Value => return entry.value.clone(),
            Self::Selection => return entry.selection.clone().unwrap_or_default(),
            Self::Focused => match entry.focused {
                Some(true) => "focused",
                Some(false) => "not focused",
                None => unreachable!("a focus finding holds two focus states"),
            },
            Self::Enabled => match entry.enabled {
                Some(true) => "enabled",
                Some(false) => "disabled",
                None => unreachable!("an enabled-state finding holds two enabled states"),
            },
            Self::Selected if entry.selected => "selected",
            Self::Selected => "not selected",
        };
        word.to_string()
    }
}

/// A reason the run fails.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Finding {
    /// The board has it, the shot does not.
    Missing(Entry),
    /// The shot has it, the board does not.
    Extra(Entry),
    /// Both have it, in another place of the reading order.
    OutOfOrder { board: Entry, shot: Entry },
    /// The same words at the same place, read as another kind.
    RoleDiffers { board: Entry, shot: Entry },
    StateDiffers {
        board: Entry,
        shot: Entry,
        aspect: Aspect,
    },
}

impl Finding {
    /// The board and shot entries this finding names.
    pub(crate) fn entries(&self) -> (Option<&Entry>, Option<&Entry>) {
        match self {
            Self::Missing(board) => (Some(board), None),
            Self::Extra(shot) => (None, Some(shot)),
            Self::OutOfOrder { board, shot }
            | Self::RoleDiffers { board, shot }
            | Self::StateDiffers { board, shot, .. } => (Some(board), Some(shot)),
        }
    }
}

/// The outcome of comparing two lists.
#[derive(Debug)]
pub(crate) struct Comparison {
    /// The elements both lists hold at the same place: (board, shot).
    pub(crate) pairs: Vec<(Entry, Entry)>,
    /// In the order the elements come in the reading order.
    pub(crate) findings: Vec<Finding>,
    /// The board's and the shot's elements as they were compared.
    pub(crate) board: Vec<Entry>,
    pub(crate) shot: Vec<Entry>,
    /// The texts the region comparison leaves out, before the element
    /// comparison filters preview slots or folds neighbouring labels.
    text_indices: [Vec<usize>; 2],
}

/// One side's preview slots, the boxes of its stand-ins (`shots-slot`), where
/// the app draws its real content, and that side's frame. The real view can
/// run past the frame (a pane that scrolls) and the shot lists what runs past,
/// so a slot that reaches the frame's right or bottom edge goes on past it.
/// This is the one place that decides what a slot covers.
#[derive(Clone, Copy)]
pub(crate) struct Slots<'a> {
    boxes: &'a [Bounds],
    frame: Size,
}

impl<'a> Slots<'a> {
    /// A board with no slots, for tests.
    #[cfg(test)]
    pub(crate) const NONE: Slots<'static> = Slots {
        boxes: &[],
        frame: Size {
            width: f64::INFINITY,
            height: f64::INFINITY,
        },
    };

    pub(crate) fn new(boxes: &'a [Bounds], frame: Size) -> Self {
        Self { boxes, frame }
    }

    /// The areas the slots cover in their frame.
    pub(crate) fn covered(&self) -> Vec<Bounds> {
        self.boxes.iter().map(|&b| self.cover(b)).collect()
    }

    /// The area the slot <b> covers in the frame.
    fn cover(&self, b: Bounds) -> Bounds {
        let past = |start: f64, len: f64, edge: f64| {
            if start + len >= edge - EDGE_TOLERANCE {
                f64::from(f32::MAX)
            } else {
                len
            }
        };
        Bounds {
            width: past(b.x, b.width, self.frame.width),
            height: past(b.y, b.height, self.frame.height),
            ..b
        }
    }

    /// The part of the slot <b> inside the frame; none when the frame shows
    /// none of it.
    fn shown(&self, b: Bounds) -> Option<Bounds> {
        b.inside(Bounds {
            x: 0.0,
            y: 0.0,
            width: self.frame.width,
            height: self.frame.height,
        })
    }

    /// These slots, the board's, paired with the <shot>'s one to one: of the
    /// two not yet paired that share the most area first.
    pub(crate) fn paired_with(self, shot: Slots<'a>) -> SlotPairs<'a> {
        let mut shared: Vec<(f64, usize, usize)> = self
            .boxes
            .iter()
            .enumerate()
            .flat_map(|(at, board)| {
                shot.boxes
                    .iter()
                    .enumerate()
                    .map(move |(of, shot)| (regions::shared_area(board, shot), at, of))
            })
            .filter(|&(area, ..)| area > 0.0)
            .collect();
        shared.sort_by(|(a, ..), (b, ..)| b.total_cmp(a));
        let mut paired: Vec<Option<Bounds>> = vec![None; self.boxes.len()];
        let mut taken = vec![false; shot.boxes.len()];
        for (_, at, of) in shared {
            if paired[at].is_none() && !taken[of] {
                paired[at] = Some(shot.boxes[of]);
                taken[of] = true;
            }
        }
        SlotPairs {
            board: self,
            shot,
            paired,
        }
    }
}

/// A board's slots and a shot's, paired.
pub(crate) struct SlotPairs<'a> {
    board: Slots<'a>,
    shot: Slots<'a>,
    /// For each of the board's slots, the shot's that it pairs with.
    paired: Vec<Option<Bounds>>,
}

impl SlotPairs<'_> {
    /// The areas the comparison leaves out of the shot's side, in its frame:
    /// for each of the board's slots, the box of the shot's that pairs with
    /// it, and the board's own box where the shot states none, as a shot that
    /// draws real content there does. A slot of the shot that pairs with none
    /// is compared.
    pub(crate) fn shot_covered(&self) -> Vec<Bounds> {
        self.board
            .boxes
            .iter()
            .zip(&self.paired)
            .map(|(&board, shot)| match shot {
                Some(shot) => self.shot.cover(*shot),
                None => self.board.cover(board),
            })
            .collect()
    }

    /// A warning for each pair with an edge that differs by more than
    /// [`SLOT_TOLERANCE`], of the pairs whose two slots both show in their
    /// frames.
    pub(crate) fn warnings(&self) -> impl Iterator<Item = Warning> {
        self.board
            .boxes
            .iter()
            .zip(&self.paired)
            .filter_map(|(&board, shot)| {
                let shot = self.shot.shown((*shot)?)?;
                let board = self.board.shown(board)?;
                let edges = |b: Bounds| [b.x, b.y, b.x + b.width, b.y + b.height];
                let [shot, at] = [shot, board].map(edges);
                let [left, top, right, bottom] = std::array::from_fn(|edge| {
                    let by = shot[edge] - at[edge];
                    if by.abs() > SLOT_TOLERANCE { by } else { 0.0 }
                });
                ([left, top, right, bottom] != [0.0; 4]).then_some(Warning::Slot {
                    bounds: board,
                    left,
                    top,
                    right,
                    bottom,
                })
            })
    }
}

/// Compare both lists in their own picture, leaving out of each what its
/// side's slots cover.
pub(crate) fn compare_sides(
    platform: Platform,
    board: &Side,
    shot: &Side,
    board_states_selection: bool,
) -> Comparison {
    compare_in_frames(
        platform,
        board.elements,
        shot.elements,
        [board.slots, shot.slots],
        [board.size(), shot.size()],
        board_states_selection,
    )
}

/// Tests with a common frame and common slots for both lists.
#[cfg(test)]
pub(crate) fn compare(
    platform: Platform,
    boards: &[Element],
    shot: &[Element],
    slots: Slots,
    board_states_selection: bool,
) -> Comparison {
    let covered = slots.covered();
    compare_in_frames(
        platform,
        boards,
        shot,
        [&covered, &covered],
        [slots.frame, slots.frame],
        board_states_selection,
    )
}

/// Compares the board's list with the shot's, leaving out what each draws
/// inside its side's preview slots, <covered> (the board's and the shot's).
/// An element is inside a slot when the middle of its box lies in the slot's;
/// that drops the slot's own element too. Each side's frame, of <frames>, is
/// its picture. This is the one place slots filter the element comparison.
/// The shot's `platform` says how its tree reads several texts as one
/// ([`fold_merged`]). A field's text selection is compared where the board
/// states it (`board_states_selection`, `ElementList::states_selection`) and
/// the platform's shots give it.
fn compare_in_frames(
    platform: Platform,
    boards: &[Element],
    shot: &[Element],
    [board_covered, shot_covered]: [&[Bounds]; 2],
    [board_size, shot_size]: [Size; 2],
    board_states_selection: bool,
) -> Comparison {
    let allowances = backend::of(platform).allowances();
    let joints = allowances.text_joints;
    let reads_selection =
        board_states_selection && backend::of(platform).reading().shot_reads_text_selection;
    // A confirmation dialog the system draws as a sheet has no Cancel button
    // (a tap outside it cancels), though the board draws one under it.
    let omits_cancel = allowances.sheet_omits_cancel && shot_is_cancelless_sheet(shot);
    let without_cancel = |entry: &Entry| {
        !(omits_cancel
            && entry.kind == Role::Button
            && entry.words == "Cancel"
            && cover::dialog_layer(boards, entry.index).is_some())
    };
    let outside = |list: &[Element], mut entries: Vec<Entry>, covered: &[Bounds]| {
        entries.retain(|entry| {
            let at = entry.bounds(list);
            !covered.iter().any(|s| at.middle_within(*s))
        });
        entries
    };
    let board = entries_in(boards, board_size);
    let shot_entries = entries_in(shot, shot_size);
    let text_indices = [
        normalize::text_indices(&board),
        normalize::text_indices(&shot_entries),
    ];
    let mut board = outside(boards, board, board_covered);
    board.retain(without_cancel);
    compare_kept(
        platform,
        joints,
        reads_selection,
        boards,
        shot,
        [board, outside(shot, shot_entries, shot_covered)],
        text_indices,
    )
}

/// Whether the shot shows a sheet (a confirmation dialog the system draws)
/// and lists no Cancel button.
fn shot_is_cancelless_sheet(shot: &[Element]) -> bool {
    shot.iter().any(|e| e.native == "Sheet")
        && !shot
            .iter()
            .any(|e| e.role == Role::Button && e.label.as_deref() == Some("Cancel"))
}

/// Compares the entries left in the two lists, folding a run of the board's
/// texts joined with one of `joints`. With `reads_selection`, both lists
/// state their fields' text selections. An
/// element that a window hides on its side
/// ([`cover::under_window`]) is neither missing nor extra: its picture does
/// not show it.
fn compare_kept(
    platform: Platform,
    joints: &[&str],
    reads_selection: bool,
    boards: &[Element],
    shots: &[Element],
    [board, shot]: [Vec<Entry>; 2],
    text_indices: [Vec<usize>; 2],
) -> Comparison {
    let board = fold_merged(board, &shot, (boards, shots), joints);
    let in_dialog: Vec<bool> = board
        .iter()
        .map(|e| cover::dialog_layer(boards, e.index).is_some())
        .collect();
    let steps = align_by_window(&board, &in_dialog, &shot);

    // Findings with their step number, which orders them.
    let mut pairs = Vec::new();
    let mut found: Vec<(usize, Finding)> = Vec::new();
    // Leftovers: (step, gap, entry). A gap is a run of steps between matches.
    let mut missing: Vec<(usize, usize, &Entry)> = Vec::new();
    let mut extra: Vec<(usize, usize, &Entry)> = Vec::new();
    let mut gap = 0;
    for (at, step) in steps.iter().enumerate() {
        match *step {
            Step::Match(b, s) => {
                gap += 1;
                pairs.push((board[b].clone(), shot[s].clone()));
                for aspect in differences(&board[b], &shot[s], reads_selection) {
                    found.push((
                        at,
                        Finding::StateDiffers {
                            board: board[b].clone(),
                            shot: shot[s].clone(),
                            aspect,
                        },
                    ));
                }
            }
            Step::Board(b) => missing.push((at, gap, &board[b])),
            Step::Shot(s) => extra.push((at, gap, &shot[s])),
        }
    }
    let shown = |side, list, entry: &Entry| {
        let Some(window) = cover::under_window(platform, boards, side, list, &pairs, entry) else {
            return true;
        };
        drawing::log::note(format_args!(
            "{:?} “{}” of the {side:?} side is not reported: the window at element \
             {window} hides it",
            entry.kind, entry.words
        ));
        false
    };
    missing.retain(|(_, _, entry)| shown(PictureSide::Board, boards, entry));
    extra.retain(|(_, _, entry)| shown(PictureSide::Shot, shots, entry));

    // The same kind and words left on both sides: one element out of order.
    let mut taken = vec![false; extra.len()];
    let mut missing_left = Vec::new();
    for &(at, gap, entry) in &missing {
        let same = extra
            .iter()
            .enumerate()
            .find(|(i, e)| !taken[*i] && e.2.key() == entry.key());
        match same {
            Some((i, other)) => {
                taken[i] = true;
                found.push((
                    at.min(other.0),
                    Finding::OutOfOrder {
                        board: entry.clone(),
                        shot: other.2.clone(),
                    },
                ));
            }
            None => missing_left.push((at, gap, entry)),
        }
    }
    // The same words in the same gap, another kind: one role difference.
    let mut extra_left: Vec<_> = extra
        .iter()
        .enumerate()
        .filter(|(i, _)| !taken[*i])
        .map(|(_, e)| *e)
        .collect();
    for (at, gap, entry) in missing_left {
        let same = extra_left
            .iter()
            .position(|e| e.1 == gap && !entry.words.is_empty() && e.2.words == entry.words);
        match same {
            Some(i) => {
                let other = extra_left.remove(i);
                found.push((
                    at.min(other.0),
                    Finding::RoleDiffers {
                        board: entry.clone(),
                        shot: other.2.clone(),
                    },
                ));
            }
            None => found.push((at, Finding::Missing(entry.clone()))),
        }
    }
    for (at, _, entry) in extra_left {
        found.push((at, Finding::Extra(entry.clone())));
    }
    found.sort_by_key(|(at, _)| *at);
    Comparison {
        board,
        shot,
        pairs,
        findings: found.into_iter().map(|(_, f)| f).collect(),
        text_indices,
    }
}

/// The alignment of the board's entries with the shot's, comparing reading
/// order inside the window and inside the dialog, never between them: the
/// platform lists the front dialog before the window behind it, and the board
/// lists it last. The window's entries are aligned with the whole shot, then
/// the dialog's with the shot elements the window did not take.
fn align_by_window(board: &[Entry], in_dialog: &[bool], shot: &[Entry]) -> Vec<Step> {
    let window: Vec<usize> = (0..board.len()).filter(|i| !in_dialog[*i]).collect();
    let dialog: Vec<usize> = (0..board.len()).filter(|i| in_dialog[*i]).collect();
    let keys = |entries: &[Entry], at: &[usize]| -> Vec<_> {
        at.iter().map(|i| entries[*i].key()).collect()
    };
    let all_shot: Vec<usize> = (0..shot.len()).collect();
    let steps = align::align(&keys(board, &window), &keys(shot, &all_shot));
    let steps: Vec<Step> = steps
        .into_iter()
        .map(|step| match step {
            Step::Match(b, s) => Step::Match(window[b], s),
            Step::Board(b) => Step::Board(window[b]),
            Step::Shot(s) => Step::Shot(s),
        })
        .collect();
    if dialog.is_empty() {
        return steps;
    }
    // The shot elements the window left over, and the dialog aligned to them.
    let left: Vec<usize> = steps
        .iter()
        .filter_map(|step| {
            if let Step::Shot(s) = step {
                Some(*s)
            } else {
                None
            }
        })
        .collect();
    let inner: Vec<Step> = align::align(&keys(board, &dialog), &keys(shot, &left))
        .into_iter()
        .map(|step| match step {
            Step::Match(b, s) => Step::Match(dialog[b], left[s]),
            Step::Board(b) => Step::Board(dialog[b]),
            Step::Shot(s) => Step::Shot(left[s]),
        })
        .collect();
    // A dialog entry the shot lacks goes before the next shot element of the
    // dialog's alignment, or last.
    let mut matched = std::collections::HashMap::new();
    let mut before: std::collections::HashMap<usize, Vec<usize>> = Default::default();
    let mut last = Vec::new();
    let mut pending = Vec::new();
    for step in &inner {
        match *step {
            Step::Board(b) => pending.push(b),
            Step::Match(b, s) => {
                matched.insert(s, b);
                before.entry(s).or_default().append(&mut pending);
            }
            Step::Shot(s) => before.entry(s).or_default().append(&mut pending),
        }
    }
    last.append(&mut pending);
    let mut out = Vec::with_capacity(steps.len() + dialog.len());
    for step in steps {
        match step {
            Step::Shot(s) => {
                out.extend(before.remove(&s).into_iter().flatten().map(Step::Board));
                out.push(match matched.get(&s) {
                    Some(b) => Step::Match(*b, s),
                    None => Step::Shot(s),
                });
            }
            other => out.push(other),
        }
    }
    out.extend(last.into_iter().map(Step::Board));
    out
}

/// One side of a comparison: its elements and its picture, which is `scale`
/// pixels to the point.
pub(crate) struct Side<'a> {
    pub(crate) elements: &'a [Element],
    pub(crate) picture: &'a Picture,
    pub(crate) scale: f64,
    /// Areas this side's picture draws that the other side's does not, in
    /// the side's own frame (the board's on-screen keyboard); the picture
    /// check leaves them out.
    pub(crate) unshot: &'a [Bounds],
    /// The boxes of parts that animate in the app, which a board gives, and a
    /// web shot, as its page has the same marks.
    pub(crate) animated: &'a [Bounds],
    /// The board's picture boxes.
    pub(crate) pictures: &'a [Bounds],
    /// The areas of this side's picture that its stand-ins cover
    /// ([`Slots::covered`]), in the side's own frame.
    pub(crate) slots: &'a [Bounds],
}

impl Side<'_> {
    /// Where either picture can draw the parts whose boxes this side gives: the
    /// other side may draw one [`INK_TOLERANCE`] from its box.
    fn animated_areas(&self) -> impl Iterator<Item = Bounds> {
        self.animated.iter().map(|part| part.grown(INK_TOLERANCE))
    }

    /// The colour of the picture's pixel at (`x`, `y`), when the comparison of
    /// pictures reads it: the picture has it, and no stand-in covers its
    /// middle, so that it is neither compared nor another pixel's neighbour.
    fn pixel(&self, x: i64, y: i64) -> Option<colour::Rgb> {
        let middle = |at: i64| (at as f64 + 0.5) / self.scale;
        if self
            .slots
            .iter()
            .any(|slot| slot.contains(middle(x), middle(y)))
        {
            return None;
        }
        colour::pixel(self.picture, x, y)
    }

    fn size(&self) -> Size {
        Size {
            width: f64::from(self.picture.width) / self.scale,
            height: f64::from(self.picture.height) / self.scale,
        }
    }
}

/// The pixel at (`x`, `y`), when the picture has it.
fn rgba(picture: &Picture, x: i64, y: i64) -> Option<[u8; 4]> {
    if x < 0 || y < 0 || x >= i64::from(picture.width) || y >= i64::from(picture.height) {
        return None;
    }
    let at = (y as usize * picture.width as usize + x as usize) * 4;
    Some(
        picture.pixels[at..at + 4]
            .try_into()
            .expect("a pixel has four channels"),
    )
}

/// Which colour of an element differs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Part {
    Background,
    Text,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum PictureSide {
    Board,
    Shot,
}

/// A difference that fails a run only when the before run lacks it (before.rs).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) enum Warning {
    /// In the shot the element sits this far right and down of the board's.
    Moved {
        entry: Entry,
        dx: f64,
        dy: f64,
    },
    /// In the shot the element is this much wider and taller.
    Resized {
        entry: Entry,
        dw: f64,
        dh: f64,
    },
    FontSize {
        entry: Entry,
        board: f64,
        shot: f64,
    },
    FontWeight {
        entry: Entry,
        board: u32,
        shot: u32,
    },
    /// The text is drawn in a face of another design than the board's: the
    /// family each side names ([`families::design`]).
    FontFamily {
        entry: Entry,
        board: String,
        shot: String,
    },
    /// The board gives the text's font and the shot does not, so the checker
    /// could not compare it.
    FontUnavailable {
        entry: Entry,
    },
    /// The shot gives no weight for the text, and the board's glyphs, at
    /// weight <board>, carry <ratio> times the shot's ink, outside the band
    /// of one weight ([`backend::InkBand`]).
    InkWeight {
        entry: Entry,
        board: u32,
        ratio: f64,
    },
    /// A run of spaces between two of the text's words is longer or shorter
    /// in the shot.
    Spaces {
        entry: Entry,
        gap: spaces::Gap,
    },
    /// The text breaks its lines at other words in the shot, as each line's
    /// width on each side shows.
    LineBreaks {
        entry: Entry,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        label: Option<String>,
        breaks: lines::Breaks,
    },
    Colour {
        entry: Entry,
        part: Part,
        board: Rgb,
        shot: Rgb,
        delta: f64,
    },
    /// A foreground colour that the element draws on one side and no colour
    /// within [`DELTA_E_TOLERANCE`] of it on the other.
    ForegroundColour {
        entry: Entry,
        /// The side that draws the colour.
        side: PictureSide,
        colour: Rgb,
    },
    TextColourUnavailable {
        entry: Entry,
        side: PictureSide,
        recorded: Option<String>,
    },
    /// The shot's picture is this much wider and taller than the board's, in
    /// points, past [`EDGE_TOLERANCE`] on at least one axis: the region grid
    /// covers the board's picture alone, so what lies past it is compared by
    /// no other check.
    Size {
        dw: f64,
        dh: f64,
    },
    /// A region of the board's frame where the pictures differ.
    Region(regions::Region),
    /// The app draws a stand-in elsewhere than the board does: the board's
    /// box, and how far right of or below it each edge of the shot's is, zero
    /// for an edge within [`SLOT_TOLERANCE`].
    Slot {
        bounds: Bounds,
        left: f64,
        top: f64,
        right: f64,
        bottom: f64,
    },
    WindowCorners,
    /// The window buttons, in the same places on both sides, fill with
    /// other colours.
    WindowButtons(buttons::Fills),
}

/// What the checker measures separately from the picture grid.
#[derive(Default)]
struct Mask {
    window: Option<window::Window>,
    glass: Vec<glass::Menu>,
}

fn mask_for(
    platform: Platform,
    board: &Side,
    shot: &Side,
    window: Option<&WindowShape>,
    pairs: &[(Entry, Entry)],
    materials: &[Bounds],
    unread_glass: &mut Vec<UnreadGlass>,
) -> Mask {
    let allowances = backend::of(platform).allowances();
    let window = allowances
        .window_frame
        .and_then(|frame| window::Window::of(board, shot, window, frame));
    let glass = allowances.glass.map_or_else(Vec::new, |glass| {
        glass::Menu::matching(glass, board, shot, pairs, materials, unread_glass)
    });
    Mask { window, glass }
}

/// Each pair's move and the geometry warnings of the pairs, from what each
/// draws ([`geometry::drawn_places`]), with the slack the platform's text
/// layout takes.
fn geometry_of(
    platform: Platform,
    board: &Side,
    shot: &Side,
    materials: &[Bounds],
    pairs: &[(Entry, Entry)],
) -> (Vec<geometry::Move>, Vec<Warning>) {
    let allowances = backend::of(platform).allowances();
    let glyph_slack = allowances
        .glyph_advance_pixels
        .map_or(0.0, |pixels| pixels / shot.scale)
        + allowances.board_font_advance_points.unwrap_or(0.0);
    geometry::drawn_places(
        platform,
        board,
        shot,
        materials,
        pairs,
        glyph_slack,
        allowances.board_font_advance_points.is_some(),
    )
}

/// A shot with its elements matched to the board's.
pub(crate) struct Matched<'a> {
    /// The boxes the system fills with its material in the shot.
    pub(crate) materials: &'a [Bounds],
    pub(crate) side: Side<'a>,
    pub(crate) pairs: Vec<(Entry, Entry)>,
    /// The boxes the shot's scroll views show their content in.
    pub(crate) clips: &'a [Bounds],
}

/// What the before run's shot says of the warnings of a shot of the same
/// board, as positions in those warnings.
#[derive(Debug, Default)]
pub(crate) struct SinceBase {
    /// The regions where the shot differs from the board and the before shot
    /// did not (`regions::differs_more`), which are the new regions.
    pub(crate) new_regions: BTreeSet<usize>,
    /// The moved and resized warnings of elements that draw as they did
    /// (`unchanged`), none of which is new.
    pub(crate) unchanged: BTreeSet<usize>,
}

impl Warning {
    /// Whether `since_base` says something of the warning.
    pub(crate) fn reads_the_base_shot(&self) -> bool {
        matches!(
            self,
            Self::Region(_) | Self::Moved { .. } | Self::Resized { .. }
        )
    }
}

/// Whether the element that matches the board's element <board> looks the same
/// in the shots <now> and <base>: what it draws ([`ink::Inked::ink`]) inside
/// its boxes of both shots is in one place of the window, each edge that the
/// two shots read ([`ink::edges`]) within one pixel, or both shots draw the
/// same pixels wherever either has it, as under a sheet that hides it. Its
/// boxes take no part, since they may move around a drawing that stays.
fn unchanged(platform: Platform, board: &Entry, now: &Matched, base: &Matched) -> bool {
    fn boxed<'a>(board: &Entry, matched: &'a Matched) -> Option<(&'a Entry, Bounds)> {
        let (_, shot) = matched.pairs.iter().find(|(b, _)| b.index == board.index)?;
        Some((shot, shot.bounds(matched.side.elements)))
    }
    let (Some((here_entry, here)), Some((there_entry, there))) =
        (boxed(board, now), boxed(board, base))
    else {
        return false;
    };
    let area = Bounds::union(here, [there]);
    let rims: Vec<Bounds> = now
        .materials
        .iter()
        .chain(base.materials)
        .copied()
        .collect();
    let (now_ink, base_ink) = ink::inked(&now.side, &base.side);
    let (now_ink, base_ink) = (now_ink.hiding_rims(&rims), base_ink.hiding_rims(&rims));
    let edges = |at: Bounds| [at.x, at.y, at.x + at.width, at.y + at.height];
    let pixel = 1.0 / now.side.scale;
    let in_place = match (
        now_ink.ink(area, ink::Background::for_role(here_entry, platform)),
        base_ink.ink(area, ink::Background::for_role(there_entry, platform)),
    ) {
        (Ok(Some(here)), Ok(Some(there))) => {
            let (here, there) = ink::edges(&here, &there);
            (0..4).all(|edge| (edges(here)[edge] - edges(there)[edge]).abs() <= pixel)
        }
        _ => false,
    };
    in_place || regions::drawn_alike(&now.side, &base.side, area)
}

/// What the shot <base> says of <warnings>, the warnings of the shot <now>.
pub(crate) fn since_base(
    platform: Platform,
    board: &Side,
    window: Option<&WindowShape>,
    now: &Matched,
    base: &Matched,
    warnings: &[Warning],
) -> SinceBase {
    let mut since = SinceBase::default();
    let place = |matched: &Matched| {
        let (moves, _) = geometry_of(
            platform,
            board,
            &matched.side,
            matched.materials,
            &matched.pairs,
        );
        let placement = regions::Measured::of(board, &moves);
        // The scene report describes the current comparison. This pass
        // measures masks to attribute its existing warnings to the base.
        let mask = mask_for(
            platform,
            board,
            &matched.side,
            window,
            &matched.pairs,
            matched.materials,
            &mut Vec::new(),
        );
        (placement, mask)
    };
    let (now_at, base_at) = (place(now), place(base));
    fn placed<'a>(
        matched: &'a Matched<'a>,
        (placement, mask): &'a (regions::Measured, Mask),
    ) -> regions::Placed<'a> {
        regions::Placed::new(&matched.side, regions::Placement::Measured(placement), mask)
    }
    let (now_placed, base_placed) = (placed(now, &now_at), placed(base, &base_at));
    let scroll_views = regions::scroll_views(now.clips, base.clips);
    for (at, warning) in warnings.iter().enumerate() {
        match warning {
            Warning::Region(region)
                if regions::differs_more(
                    board,
                    &now_placed,
                    &base_placed,
                    &scroll_views,
                    base.materials,
                    &region.cells,
                ) =>
            {
                since.new_regions.insert(at);
            }
            Warning::Moved { entry, .. } | Warning::Resized { entry, .. }
                if unchanged(platform, entry, now, base) =>
            {
                since.unchanged.insert(at);
            }
            _ => {}
        }
    }
    since
}

pub(crate) struct Warnings {
    pub(crate) differences: Vec<Warning>,
    pub(crate) unread_glass: Vec<UnreadGlass>,
}

/// The warnings for the matched elements of two sides.
pub(crate) fn warnings(
    platform: Platform,
    board: &Side,
    shot: &Side,
    window: Option<&WindowShape>,
    materials: &[Bounds],
    compared: &Comparison,
) -> Warnings {
    let pairs = &compared.pairs;
    let (moves, mut found) = geometry_of(platform, board, shot, materials, pairs);
    found.extend(geometry::fonts(
        platform,
        board.elements,
        shot.elements,
        pairs,
    ));
    found.extend(spaces::warnings(board.elements, shot.elements, pairs));
    // The system's material takes its colours from what is behind it, which a
    // board does not draw, so nothing inside it is compared by colour, ink or
    // picture. <materials> are boxes of the shot.
    let outside: Vec<(Entry, Entry)> = pairs
        .iter()
        .filter(|(_, s)| {
            !materials
                .iter()
                .any(|material| s.bounds(shot.elements).middle_within(*material))
        })
        .cloned()
        .collect();
    let mut unread_glass = Vec::new();
    let mask = mask_for(
        platform,
        board,
        shot,
        window,
        pairs,
        materials,
        &mut unread_glass,
    );
    found.extend(colour::pairs(
        platform,
        board,
        shot,
        &outside,
        &moves,
        &mask.glass,
    ));
    found.extend(weight::warnings(platform, board, shot, &outside));
    found.extend(picture_size(board, shot));
    if let Some(window) = &mask.window {
        if window.corners_differ() {
            found.push(Warning::WindowCorners);
        }
        if let Some(fills) = window.button_fills_differ() {
            found.push(Warning::WindowButtons(fills));
        }
    }
    let unshot: Vec<Bounds> = shot.unshot.iter().chain(materials).copied().collect();
    let shot = &Side {
        unshot: &unshot,
        ..*shot
    };
    let placement = regions::Measured::of(board, &moves);
    found.extend(
        regions::regions(board, shot, &compared.text_indices, &placement, &mask)
            .into_iter()
            .map(Warning::Region),
    );
    Warnings {
        differences: found,
        unread_glass,
    }
}

/// The aspects in which a matched pair differs. A field's focus differs where
/// both lists state it, and its text selection where `reads_selection` says
/// both lists state their selections.
fn differences(board: &Entry, shot: &Entry, reads_selection: bool) -> Vec<Aspect> {
    let mut differing = Vec::new();
    if board.value != shot.value {
        differing.push(Aspect::Value);
    }
    if board.enabled != shot.enabled {
        differing.push(Aspect::Enabled);
    }
    if board.selected != shot.selected {
        differing.push(Aspect::Selected);
    }
    if let (Some(on_board), Some(in_shot)) = (board.focused, shot.focused)
        && on_board != in_shot
    {
        differing.push(Aspect::Focused);
    }
    if reads_selection && board.selection != shot.selection {
        differing.push(Aspect::Selection);
    }
    differing
}

/// "the button “Set up”", or "the unlabelled button".
fn the(entry: &Entry) -> String {
    if entry.words.is_empty() {
        format!("the unlabelled {}", entry.kind.word())
    } else {
        format!("the {} “{}”", entry.kind.word(), entry.words)
    }
}

fn article(word: &str) -> &'static str {
    if word.starts_with(['a', 'e', 'i', 'o', 'u']) {
        "an"
    } else {
        "a"
    }
}

fn quoted(value: &str) -> String {
    if value.is_empty() {
        "no value".to_string()
    } else {
        format!("“{value}”")
    }
}

impl Finding {
    /// The finding as a sentence for the report.
    pub(crate) fn sentence(&self) -> String {
        match self {
            Self::Missing(entry) => format!("Shot is missing {}", the(entry)),
            Self::Extra(entry) => {
                format!("Shot has {}, which the board does not", the(entry))
            }
            Self::OutOfOrder { board, .. } => {
                let mut sentence = the(board);
                sentence.replace_range(..1, "T");
                format!("{sentence} is in another place in the shot's reading order")
            }
            Self::RoleDiffers { board, shot } => format!(
                "“{}” is {} {} on the board and {} {} in the shot",
                board.words,
                article(board.kind.word()),
                board.kind.word(),
                article(shot.kind.word()),
                shot.kind.word()
            ),
            Self::StateDiffers {
                board,
                shot,
                aspect,
            } => {
                let mut subject = the(board);
                subject.replace_range(..1, "T");
                match aspect {
                    Aspect::Value => format!(
                        "{subject} has the value {} on the board and {} in the shot",
                        quoted(&aspect.of(board)),
                        quoted(&aspect.of(shot))
                    ),
                    Aspect::Enabled | Aspect::Selected | Aspect::Focused => format!(
                        "{subject} is {} on the board and {} in the shot",
                        aspect.of(board),
                        aspect.of(shot)
                    ),
                    Aspect::Selection => {
                        let selected = |entry: &Entry| match &entry.selection {
                            Some(words) => format!("“{words}”"),
                            None => "no text".to_string(),
                        };
                        format!(
                            "{subject} has {} selected on the board and {} in the shot",
                            selected(board),
                            selected(shot)
                        )
                    }
                }
            }
        }
    }
}

/// How much wider and taller something is, past zero on each axis named:
/// `4 pt wider and 2 pt shorter`.
fn size_words(dw: f64, dh: f64) -> String {
    let mut sizes = Vec::new();
    if dw != 0.0 {
        sizes.push(format!(
            "{} {}",
            pt(dw),
            if dw > 0.0 { "wider" } else { "narrower" }
        ));
    }
    if dh != 0.0 {
        sizes.push(format!(
            "{} {}",
            pt(dh),
            if dh > 0.0 { "taller" } else { "shorter" }
        ));
    }
    sizes.join(" and ")
}

/// The [`Warning::Size`] of the pictures of <board> and <shot>, when the
/// shot's is wider or taller or narrower or shorter than the board's by more
/// than [`EDGE_TOLERANCE`]; an axis within it reads as no difference.
pub(crate) fn picture_size(board: &Side, shot: &Side) -> Option<Warning> {
    let (board, shot) = (board.size(), shot.size());
    let past = |length: f64| {
        if length.abs() > EDGE_TOLERANCE {
            length
        } else {
            0.0
        }
    };
    let (dw, dh) = (
        past(shot.width - board.width),
        past(shot.height - board.height),
    );
    (dw != 0.0 || dh != 0.0).then_some(Warning::Size { dw, dh })
}

/// A length in points as a sentence writes it: `4`, `2.5`.
fn pt(length: f64) -> String {
    let text = format!("{:.1}", length.abs());
    format!("{} pt", text.strip_suffix(".0").unwrap_or(&text))
}

impl Warning {
    /// The board's element the warning is about; none for a warning about the
    /// whole frame or an area of the picture.
    pub(crate) fn entry(&self) -> Option<&Entry> {
        match self {
            Self::Moved { entry, .. }
            | Self::Resized { entry, .. }
            | Self::FontSize { entry, .. }
            | Self::FontWeight { entry, .. }
            | Self::FontFamily { entry, .. }
            | Self::FontUnavailable { entry }
            | Self::Spaces { entry, .. }
            | Self::LineBreaks { entry, .. }
            | Self::InkWeight { entry, .. }
            | Self::Colour { entry, .. }
            | Self::ForegroundColour { entry, .. }
            | Self::TextColourUnavailable { entry, .. } => Some(entry),
            Self::Size { .. }
            | Self::Region(_)
            | Self::Slot { .. }
            | Self::WindowCorners
            | Self::WindowButtons(_) => None,
        }
    }

    /// The warning as a sentence for the report.
    pub(crate) fn sentence(&self) -> String {
        match self {
            Self::Moved { entry, dx, dy } => {
                format!(
                    "{} moved {} in the shot",
                    quoted_words(entry),
                    move_words(*dx, *dy)
                )
            }
            Self::Resized { entry, dw, dh } => {
                format!(
                    "{} is {} in the shot",
                    quoted_words(entry),
                    size_words(*dw, *dh)
                )
            }
            Self::Size { dw, dh } => format!(
                "The shot's picture is {} than the board's",
                size_words(*dw, *dh)
            ),
            Self::FontSize { entry, board, shot } => format!(
                "{} is set at {} in the shot and {} on the board",
                quoted_words(entry),
                pt(*shot),
                pt(*board)
            ),
            Self::FontWeight { entry, board, shot } => format!(
                "{} is set at weight {shot} in the shot and {board} on the board",
                quoted_words(entry)
            ),
            Self::FontFamily { entry, board, shot } => format!(
                "{} is set in {shot} in the shot and {board} on the board",
                quoted_words(entry)
            ),
            Self::FontUnavailable { entry } => format!(
                "The checker could not read the font of {} in the shot",
                the(entry)
            ),
            Self::InkWeight {
                entry,
                board,
                ratio,
            } => format!(
                "{} draws {} in the shot than at weight {board} on the board: the board's glyphs carry {ratio:.2} times its ink",
                quoted_words(entry),
                if *ratio > 1.0 { "lighter" } else { "heavier" }
            ),
            Self::LineBreaks {
                entry,
                label,
                breaks,
            } => {
                let widths = |widths: &[f64]| {
                    let points: Vec<String> =
                        widths.iter().map(|w| format!("{}", w.round())).collect();
                    joined(&points)
                };
                let words = label
                    .as_ref()
                    .map_or_else(|| quoted_words(entry), |label| format!("“{label}”"));
                format!(
                    "{} breaks its lines at other words in the shot: they are {} pt wide on the board and {} pt in the shot",
                    words,
                    widths(&breaks.board),
                    widths(&breaks.shot)
                )
            }
            Self::Spaces { entry, gap } => {
                let spaces = |count: usize| {
                    if count == 1 {
                        "1 space".to_string()
                    } else {
                        format!("{count} spaces")
                    }
                };
                format!(
                    "{} has {} after “{}” in the shot and {} on the board",
                    quoted_words(entry),
                    spaces(gap.shot),
                    gap.after,
                    gap.board
                )
            }
            Self::Colour {
                entry,
                part,
                board,
                shot,
                ..
            } => {
                let what = match part {
                    Part::Background => "background",
                    Part::Text => "colour",
                };
                format!(
                    "The {what} of {} is {} on the board and {} in the shot",
                    the(entry),
                    hex(*board),
                    hex(*shot)
                )
            }
            Self::ForegroundColour {
                entry,
                side,
                colour,
            } => {
                let (has, lacks) = match side {
                    PictureSide::Board => ("on the board", "in the shot"),
                    PictureSide::Shot => ("in the shot", "on the board"),
                };
                format!(
                    "The foreground of {} has {} {has} and no colour near it {lacks}",
                    the(entry),
                    hex(*colour)
                )
            }
            Self::TextColourUnavailable {
                entry,
                side,
                recorded,
            } => {
                let place = match side {
                    PictureSide::Board => "on the board",
                    PictureSide::Shot => "in the shot",
                };
                let mut sentence = format!(
                    "The checker found no measurable glyph colour for {} {place}.",
                    the(entry)
                );
                if let Some(colour) = recorded {
                    sentence.push_str(&format!(" The text style records {colour}."));
                }
                sentence
            }
            Self::Region(regions::Region {
                bounds,
                moved: None,
                ..
            }) => format!(
                "The pictures differ in the area {} wide and {} high at ({}, {})",
                pt(bounds.width),
                pt(bounds.height),
                bounds.x,
                bounds.y
            ),
            Self::Region(regions::Region {
                bounds,
                moved: Some((dx, dy)),
                ..
            }) => format!(
                "The picture in the area {} wide and {} high at ({}, {}) moved {} in the shot",
                pt(bounds.width),
                pt(bounds.height),
                bounds.x,
                bounds.y,
                move_words(*dx, *dy)
            ),
            Self::Slot {
                bounds,
                left,
                top,
                right,
                bottom,
            } => {
                let edges: Vec<String> = [
                    ("left", *left, ["left of", "right of"]),
                    ("top", *top, ["above", "below"]),
                    ("right", *right, ["left of", "right of"]),
                    ("bottom", *bottom, ["above", "below"]),
                ]
                .into_iter()
                .filter(|&(_, by, _)| by != 0.0)
                .map(|(edge, by, [before, past])| {
                    let way = if by < 0.0 { before } else { past };
                    format!("its {edge} edge {} {way} the board's", pt(by))
                })
                .collect();
                format!(
                    "The shot's stand-in at ({}, {}) has {}",
                    bounds.x,
                    bounds.y,
                    joined(&edges)
                )
            }
            Self::WindowCorners => {
                "The board and shot show different window corner shapes".to_string()
            }
            Self::WindowButtons(fills) => format!(
                "The window buttons are {} on the board and {} in the shot",
                listed(&fills.board),
                listed(&fills.shot)
            ),
        }
    }
}

/// "#FF5F57, #FEBC2E and #28C840": <colours> as hex, in a list.
fn listed(colours: &[Rgb]) -> String {
    let hexes: Vec<String> = colours.iter().map(|c| hex(*c)).collect();
    joined(&hexes)
}

/// "a, b and c": <items> in a list.
fn joined(items: &[String]) -> String {
    match items.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        _ => items.concat(),
    }
}

/// "4 pt right and 2 pt up": a move right by <dx> and down by <dy>, each
/// named when it is not none.
fn move_words(dx: f64, dy: f64) -> String {
    let mut moves = Vec::new();
    if dx != 0.0 {
        moves.push(format!(
            "{} {}",
            pt(dx),
            if dx > 0.0 { "right" } else { "left" }
        ));
    }
    if dy != 0.0 {
        moves.push(format!(
            "{} {}",
            pt(dy),
            if dy > 0.0 { "down" } else { "up" }
        ));
    }
    moves.join(" and ")
}

/// "“Set up”", the words of an entry that has some.
fn quoted_words(entry: &Entry) -> String {
    if entry.words.is_empty() {
        format!("The unlabelled {}", entry.kind.word())
    } else {
        format!("“{}”", entry.words)
    }
}

#[cfg(test)]
mod label_wrap_tests;

#[cfg(test)]
#[path = "compare_tests.rs"]
mod tests;

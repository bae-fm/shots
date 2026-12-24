//! The warning kinds that fail an app's scenes, which `.shots` names
//! (settings.rs). A warning of such a kind on such an app counts as a finding
//! when the checker judges a run and in its findings.json, and keeps its kind
//! and sentence. The comparison itself reads the warning as before
//! (shots/src/before.rs).

use serde::Deserialize;
use serde::de::IntoDeserializer;
use serde::de::value::{Error, StrDeserializer};
use std::collections::BTreeSet;

/// A kind of warning, named by the word its record's `kind` field holds
/// (shots/src/findings_file.rs `What`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum WarningKind {
    Moved,
    Resized,
    FontSize,
    FontWeight,
    FontFamily,
    FontUnavailable,
    Spaces,
    LineBreaks,
    InkWeight,
    Colour,
    ForegroundColour,
    TextColourUnavailable,
    Size,
    Region,
    Slot,
    WindowCorners,
    WindowButtons,
}

impl WarningKind {
    /// The kind the word <word> names, when it names one.
    pub fn named(word: &str) -> Option<Self> {
        let word: StrDeserializer<'_, Error> = word.into_deserializer();
        Self::deserialize(word).ok()
    }
}

/// The warning kinds that fail each app's scenes, by the app's name.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Failing(BTreeSet<(String, WarningKind)>);

impl Failing {
    pub fn insert(&mut self, app: &str, kind: WarningKind) {
        self.0.insert((app.to_string(), kind));
    }

    /// The warning kinds that fail the scenes of the app called <app>.
    pub fn of(&self, app: &str) -> BTreeSet<WarningKind> {
        self.0
            .iter()
            .filter(|(a, _)| a == app)
            .map(|(_, kind)| *kind)
            .collect()
    }
}

impl FromIterator<(String, WarningKind)> for Failing {
    fn from_iter<I: IntoIterator<Item = (String, WarningKind)>>(choices: I) -> Self {
        Self(choices.into_iter().collect())
    }
}

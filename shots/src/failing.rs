//! The warning kinds that fail an app's scenes. A warning of such a kind on
//! such an app counts as a finding when the run is judged and in its
//! findings.json, and keeps its kind and sentence. The comparison itself
//! reads the warning as before (before.rs).

use serde::Deserialize;
use serde::de::IntoDeserializer;
use serde::de::value::{Error, StrDeserializer};
use std::collections::BTreeSet;

/// A kind of warning, named by the word its record's `kind` field holds
/// (findings_file.rs `What`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum WarningKind {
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
    WindowCorners,
    WindowButtons,
}

impl WarningKind {
    /// The kind the word <word> names, when it names one.
    pub(crate) fn named(word: &str) -> Option<Self> {
        let word: StrDeserializer<'_, Error> = word.into_deserializer();
        Self::deserialize(word).ok()
    }
}

/// The warning kinds that fail each app's scenes, by the app's name.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct Failing(BTreeSet<(String, WarningKind)>);

impl Failing {
    pub(crate) fn insert(&mut self, app: &str, kind: WarningKind) {
        self.0.insert((app.to_string(), kind));
    }

    /// The warning kinds that fail the scenes of the app called <app>.
    pub(crate) fn of(&self, app: &str) -> BTreeSet<WarningKind> {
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

/// The app and the warning kind that the argument <choice>, `<app>:<kind>`,
/// names. The app is any name a scene can start with, since `recheck`, which
/// takes the argument, reads no repo to learn the apps.
pub(crate) fn choice(choice: &str) -> Result<(String, WarningKind), String> {
    let (app, kind) = choice
        .split_once(':')
        .ok_or_else(|| format!("{choice:?} is not <app>:<kind>"))?;
    if !boards::segment::is_segment(app) {
        return Err(format!("{app:?} is no app's name"));
    }
    let kind = WarningKind::named(kind).ok_or_else(|| format!("{kind:?} is no warning kind"))?;
    Ok((app.to_string(), kind))
}

#[cfg(test)]
#[path = "failing_tests.rs"]
mod tests;

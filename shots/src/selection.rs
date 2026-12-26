//! The scenes that `shots-test select` picks from a repo, written as the
//! selection that the repository rule `shots_selection` (selection.bzl)
//! declares the drawings from, and that `shots-test run` (shots_test.rs) reads
//! its app's part of.

use crate::declared::Declared;
use crate::{backend, declared, lint};
use drawing::names::{App, Prefix, Previews};
use drawing::settings::{self, Settings};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::{Path, PathBuf};

/// The version of the selection's format.
const VERSION: u32 = 1;

/// The most scenes that the error for a prefix that selects none names.
const NAMED_NEIGHBOURS: usize = 5;

/// What one app's test draws and compares.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct AppSelection {
    /// The test that draws and compares the scenes, as the app's `app-shots`
    /// line names it.
    pub(crate) test: String,
    /// The pixels per point of the app's shots, at which its boards are drawn.
    pub(crate) scale: String,
    /// The selected scenes, in name order.
    pub(crate) scenes: Vec<String>,
    /// The selected scenes that have no board.
    pub(crate) without_board: Vec<String>,
    /// The drawings that cover the selected scenes, by name, each with the
    /// scenes of its screen that have a board.
    pub(crate) screens: BTreeMap<String, Vec<String>>,
}

/// An app's part of the selection, as the repository rule writes it for the
/// app's test: it has no app when the selection leaves the app out.
#[derive(Debug, Deserialize)]
pub(crate) struct Part {
    pub(crate) apps: BTreeMap<String, AppSelection>,
}

/// The whole selection.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Selected {
    version: u32,
    /// The build volume, whose caches hold the Chrome that draws Mac and
    /// iPhone boards.
    volume: PathBuf,
    pub(crate) apps: BTreeMap<String, AppSelection>,
}

/// The scenes of the repo at <root> that <prefixes> select, or each scene of
/// each app that has a test when <all>.
pub(crate) fn select(
    root: &Path,
    volume: &Path,
    all: bool,
    prefixes: &[Prefix],
) -> Result<Selected, String> {
    let settings = crate::load_settings(root)?;
    let declared = declared::read(root, &settings.declared).map_err(|e| e.to_string())?;
    if let Some(prefix) = prefixes
        .iter()
        .find(|prefix| !declared.iter().any(|d| prefix.matches(&d.name)))
    {
        return Err(selects_nothing(prefix, &declared));
    }
    let apps: BTreeSet<App> = if all {
        settings.tests.iter().map(|(app, _)| app.clone()).collect()
    } else {
        declared
            .iter()
            .filter(|d| prefixes.iter().any(|prefix| prefix.matches(&d.name)))
            .map(|d| d.name.app().clone())
            .collect()
    };
    if apps.is_empty() {
        return Err(format!(
            "{} has no app-shots line, which names the test of an app.",
            settings::FILE
        ));
    }
    let previews = Previews::of(root)?;
    let apps = apps
        .into_iter()
        .map(|app| {
            let selection =
                app_selection(root, &settings, &previews, &declared, &app, all, prefixes)?;
            Ok((app.name, selection))
        })
        .collect::<Result<_, String>>()?;
    Ok(Selected {
        version: VERSION,
        volume: volume.to_path_buf(),
        apps,
    })
}

fn app_selection(
    root: &Path,
    settings: &Settings,
    previews: &Previews,
    declared: &[Declared],
    app: &App,
    all: bool,
    prefixes: &[Prefix],
) -> Result<AppSelection, String> {
    let test = settings::of_app(&settings.tests, app).ok_or_else(|| {
        format!(
            "{} has no app-shots line for the app {}, which names the test that compares its shots.",
            settings::FILE,
            app.name
        )
    })?;
    let names: Vec<_> = declared
        .iter()
        .map(|d| &d.name)
        .filter(|name| name.app() == app)
        .collect();
    let mut selected: Vec<_> = names
        .iter()
        .filter(|name| all || prefixes.iter().any(|prefix| prefix.matches(name)))
        .map(|name| (name.to_string(), *name))
        .collect();
    if selected.is_empty() {
        return Err(format!("The app {} declares no shot.", app.name));
    }
    selected.sort_by(|a, b| a.0.cmp(&b.0));
    let has_board = |name| lint::has_board(root, &settings.preview_calls, previews, name);
    let mut without_board = Vec::new();
    let mut drawn_screens = BTreeSet::new();
    for (text, name) in &selected {
        if has_board(name) {
            drawn_screens.insert(screen_of(text).to_string());
        } else {
            without_board.push(text.clone());
        }
    }
    let mut screens: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for name in names {
        let text = name.to_string();
        let screen = screen_of(&text);
        if drawn_screens.contains(screen) && has_board(name) {
            // A scene's name has no `_`, so two screens never make one name.
            screens
                .entry(screen.replace('.', "_"))
                .or_default()
                .push(text);
        }
    }
    for scenes in screens.values_mut() {
        scenes.sort();
    }
    Ok(AppSelection {
        test: test.clone(),
        scale: backend::of(app.platform).shot_scale().to_string(),
        scenes: selected.into_iter().map(|(text, _)| text).collect(),
        without_board,
        screens,
    })
}

/// The screen whose boards one drawing draws: the name of a scene without its
/// last part.
fn screen_of(scene: &str) -> &str {
    scene.rsplit_once('.').map_or(scene, |(screen, _)| screen)
}

/// Why <prefix> is refused: it selects none of <declared>. Names the scenes
/// whose names start most like it.
fn selects_nothing(prefix: &Prefix, declared: &[Declared]) -> String {
    let wanted = prefix.as_str().trim_start_matches('=');
    let shared = |name: &str| {
        name.bytes()
            .zip(wanted.bytes())
            .take_while(|(a, b)| a == b)
            .count()
    };
    let mut names: Vec<String> = declared.iter().map(|d| d.name.to_string()).collect();
    names.sort();
    let longest = names.iter().map(|name| shared(name)).max().unwrap_or(0);
    let neighbours: Vec<&str> = names
        .iter()
        .filter(|name| shared(name) == longest)
        .take(NAMED_NEIGHBOURS)
        .map(String::as_str)
        .collect();
    format!(
        "'{}' selects no declared shot. The names that start most like it: {}.",
        prefix.as_str(),
        neighbours.join(", ")
    )
}

/// Writes <selected> into the file <into> through a rename, so that a reader
/// finds it whole or not at all.
pub(crate) fn write(selected: &Selected, into: &Path) -> Result<(), String> {
    let failed = |e: &dyn std::fmt::Display| format!("cannot write {}: {e}", into.display());
    let folder = into.parent().ok_or_else(|| failed(&"it names no folder"))?;
    std::fs::create_dir_all(folder).map_err(|e| failed(&e))?;
    let text = serde_json::to_vec_pretty(selected).map_err(|e| failed(&e))?;
    let mut file = tempfile::NamedTempFile::new_in(folder).map_err(|e| failed(&e))?;
    file.write_all(&text).map_err(|e| failed(&e))?;
    file.persist(into).map_err(|e| failed(&e))?;
    Ok(())
}

#[cfg(test)]
#[path = "selection_tests.rs"]
mod tests;

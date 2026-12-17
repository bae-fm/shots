//! One Bazel action checks a screen's shots against their drawings at one
//! scale. The report reads those results and the files they describe, without
//! decoding the pictures again unless it needs to compare with a reference.

use crate::capture;
use crate::names::Name;
use crate::shots::{ElementList, Picture};
use crate::verify::{self, Analysis};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// A capture error belongs to its scene. The other scenes still get a verdict.
type Results = BTreeMap<String, Result<Analysis, Vec<String>>>;

pub(crate) fn check(
    names: &[Name],
    taken: &Path,
    boards: &Path,
    into: &Path,
) -> Result<(), String> {
    let mut results = Results::new();
    for name in names {
        let result = match capture::read_scene(taken, name) {
            Err(problems) => Err(problems),
            Ok(shot) => {
                let board = ElementList::load(&boards.join(format!("{name}.json")))
                    .map_err(|e| e.to_string())?;
                if board.scale != shot.list.scale {
                    return Err(format!(
                        "The board of {name} uses {} pixels per point and its shot uses {}.",
                        board.scale, shot.list.scale
                    ));
                }
                let picture = Picture::load(&boards.join(format!("{name}.png")))?;
                Ok(verify::analyze(name, &board, &picture, &shot))
            }
        };
        results.insert(name.to_string(), result);
    }
    let data =
        serde_json::to_vec(&results).map_err(|e| format!("cannot encode comparisons: {e}"))?;
    std::fs::write(into, data).map_err(|e| format!("cannot write {}: {e}", into.display()))
}

/// The drawing folder and the result of checking each scene in it.
pub(crate) struct Matches {
    scenes: BTreeMap<String, (PathBuf, Result<Analysis, Vec<String>>)>,
}

impl Matches {
    pub(crate) fn read(groups: &[PathBuf]) -> Result<Self, String> {
        let mut scenes = BTreeMap::new();
        // Each --matched argument names the folder followed by the results file.
        for group in groups.chunks_exact(2) {
            let (folder, file) = (&group[0], &group[1]);
            let data =
                std::fs::read(file).map_err(|e| format!("cannot read {}: {e}", file.display()))?;
            let results: Results = serde_json::from_slice(&data)
                .map_err(|e| format!("cannot parse {}: {e}", file.display()))?;
            for (name, result) in results {
                if scenes
                    .insert(name.clone(), (folder.clone(), result))
                    .is_some()
                {
                    return Err(format!("The checker received two comparisons for {name}."));
                }
            }
        }
        Ok(Self { scenes })
    }

    pub(crate) fn problems(&self, taken: &Path, name: &Name) -> Vec<String> {
        match self.scenes.get(&name.to_string()) {
            Some((_, Ok(_))) => Vec::new(),
            Some((_, Err(problems))) => problems.clone(),
            // A failed capture without a scale or a scene without a board
            // has no drawing. The report still checks the capture itself.
            None => capture::scene_problems(taken, name),
        }
    }

    pub(crate) fn take(&mut self, name: &Name) -> Result<(PathBuf, Analysis), String> {
        match self.scenes.remove(&name.to_string()) {
            Some((folder, Ok(result))) => Ok((folder, result)),
            Some((_, Err(problems))) => Err(problems.join("; ")),
            None => Err(format!("The checker received no comparison for {name}.")),
        }
    }
}

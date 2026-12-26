//! Bazel checks each group of captured shots against its drawings, without
//! depending on the report's commit or reference.

use crate::capture;
use crate::shots::{Picture, Shot};
use crate::verify::{self, Analysis};
use drawing::element_list::ElementList;
use drawing::names::Name;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

type Results = BTreeMap<String, Analysis>;

/// Builds schedules a drawing for a capture with a usable picture and scale.
/// A failure to read those inputs here fails the comparison action. The report
/// diagnoses scenes left out of the drawings, including failed captures.
pub(crate) fn check(
    names: &[Name],
    taken: &Path,
    boards: &Path,
    into: &Path,
) -> Result<(), String> {
    let mut results = Results::new();
    for name in names {
        let shot = capture::read_scene(taken, name)
            .map_err(|problems| format!("{name}: {}", problems.join("; ")))?;
        let board =
            ElementList::load(&boards.join(format!("{name}.json"))).map_err(|e| e.to_string())?;
        let picture = boards.join(format!("{name}.png"));
        results.insert(name.to_string(), analyze(name, &board, &picture, &shot)?);
    }
    let data =
        serde_json::to_vec(&results).map_err(|e| format!("cannot encode comparisons: {e}"))?;
    std::fs::write(into, data).map_err(|e| format!("cannot write {}: {e}", into.display()))
}

/// The analysis of the pair of <name>: its board, whose element list is
/// <board> and whose picture is the file <picture>, and its shot.
pub(crate) fn analyze(
    name: &Name,
    board: &ElementList,
    picture: &Path,
    shot: &Shot,
) -> Result<Analysis, String> {
    if board.scale != shot.list.scale {
        return Err(format!(
            "The board of {name} uses {} pixels per point and its shot uses {}.",
            board.scale, shot.list.scale
        ));
    }
    let picture = Picture::load(picture)?;
    Ok(verify::analyze(name, board, &picture, shot))
}

/// The drawing folder and analysis of each matched scene.
pub(crate) struct Matches {
    scenes: BTreeMap<String, (PathBuf, Analysis)>,
}

impl Matches {
    pub(crate) fn read(groups: &[PathBuf]) -> Result<Self, String> {
        let mut scenes = BTreeMap::new();
        // Each --matched argument names the folder followed by the results file.
        for [folder, file] in groups.as_chunks::<2>().0 {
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
        if self.scenes.contains_key(&name.to_string()) {
            Vec::new()
        } else {
            capture::scene_problems(taken, name)
        }
    }

    pub(crate) fn take(&mut self, name: &Name) -> Result<(PathBuf, Analysis), String> {
        self.scenes
            .remove(&name.to_string())
            .ok_or_else(|| format!("The checker received no comparison for {name}."))
    }
}

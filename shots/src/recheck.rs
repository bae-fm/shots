//! `recheck`: compares again the pairs of a report this checker, or another
//! version of it, wrote, with this checker's comparison. The report holds each
//! pair's two pictures and element lists (report.rs), so the command takes no
//! shot, draws no board and reads no repo: it shows what a change to the
//! comparison clears and adds on a run that has already been made. It prints
//! only what it compared again, the scenes and their findings, and none of
//! the run's failed captures or component listing, which it does not read.

use crate::capture::Failed;
use crate::findings_file::{self, Component, FILE, FailedScene, Sizes};
use crate::report::{board_list, board_picture, load_shot, shot_picture};
use crate::shots::Picture;
use crate::verify::{self, Board, Drawn, Outcome};
use drawing::element_list::ElementList;
use drawing::failing::Failing;
use drawing::names::{App, Name, NameError, Platform};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::io::ErrorKind;
use std::path::Path;

/// The parts of the report's findings.json that name what to compare.
#[derive(Deserialize, Serialize)]
struct Pairs {
    /// The capture version of the checker that made the report's pictures,
    /// which a comparison again leaves as it is.
    capture_version: String,
    commit: String,
    scenes: Vec<String>,
    /// The board hash of each scene's pair, which a comparison again leaves
    /// as it is.
    boards: BTreeMap<String, String>,
    /// The scenes the capture wrote no usable shot of, which fail the run.
    failed: Vec<FailedScene>,
    /// How many problems the run found, each of which fails it.
    problems: usize,
    /// The scenes that fail the run (findings_file.rs `File::failing`).
    failing: Vec<String>,
}

/// CI also publishes sizes and component previews for the dashboard.
/// A standalone recheck needs neither to compare the saved pairs.
#[derive(Deserialize, Serialize)]
pub struct ReportInputs {
    #[serde(flatten)]
    pairs: Pairs,
    sizes: BTreeMap<String, Sizes>,
    components: Vec<Component>,
    // The pinned checker recomputes these fields for the selected pairs.
    #[serde(skip_serializing, rename = "version")]
    _version: Option<serde::de::IgnoredAny>,
    #[serde(skip_serializing, rename = "seen")]
    _seen: Option<serde::de::IgnoredAny>,
    #[serde(skip_serializing, rename = "findings")]
    _findings: Option<serde::de::IgnoredAny>,
    // Forward fields the pinned checker will read or reject.
    #[serde(flatten)]
    other: Map<String, Value>,
}

/// The device of the volume that holds <path>.
fn device_of(path: &Path) -> std::io::Result<u64> {
    use std::os::unix::fs::MetadataExt;
    Ok(std::fs::metadata(path)?.dev())
}

/// Puts the file <source> at <target>: a hard link when the folder of <target>
/// and <source> are on one device, a copy when they are on two, which a link
/// cannot cross. <device> reads the device of a path.
fn place(
    source: &Path,
    target: &Path,
    device: impl Fn(&Path) -> std::io::Result<u64>,
) -> std::io::Result<()> {
    let folder = target
        .parent()
        .expect("a target is a file in a folder, as `into.join(file)`");
    if device(source)? == device(folder)? {
        std::fs::hard_link(source, target)
    } else {
        std::fs::copy(source, target).map(|_| ())
    }
}

/// Stages the selected pairs of a complete CI report as inputs to recheck.
/// The pairs' files are links to the source's when both folders are on one
/// volume and copies when they are on two. Recheck supplies the comparison
/// version, elements seen and findings for the subset.
pub fn stage_reference(
    from: &Path,
    into: &Path,
    selected: &BTreeSet<String>,
) -> Result<(), String> {
    let source = from.join(FILE);
    let bytes =
        std::fs::read(&source).map_err(|e| format!("cannot read {}: {e}", source.display()))?;
    let mut report: ReportInputs = serde_json::from_slice(&bytes)
        .map_err(|e| format!("cannot read {}: {e}", source.display()))?;
    let inputs = &mut report.pairs;
    inputs.scenes.retain(|scene| selected.contains(scene));
    let paired: BTreeSet<_> = inputs.scenes.iter().collect();
    inputs.boards.retain(|scene, _| paired.contains(scene));
    inputs.failing.retain(|scene| selected.contains(scene));
    report.sizes.retain(|scene, _| paired.contains(scene));
    report.components.retain_mut(|component| {
        component.rows.retain(|row| paired.contains(row));
        !component.rows.is_empty()
    });

    std::fs::create_dir_all(into).map_err(|e| format!("cannot create {}: {e}", into.display()))?;
    if !inputs.scenes.is_empty() {
        let pictures = into.join("img");
        std::fs::create_dir(&pictures)
            .map_err(|e| format!("cannot create {}: {e}", pictures.display()))?;
    }
    for scene in &inputs.scenes {
        for file in ReportInputs::pair_files(scene) {
            let source = from.join(&file);
            let target = into.join(file);
            place(&source, &target, device_of).map_err(|e| {
                format!(
                    "cannot place {} at {}: {e}",
                    source.display(),
                    target.display()
                )
            })?;
        }
    }
    let target = into.join(FILE);
    let bytes = serde_json::to_vec(&report)
        .map_err(|e| format!("cannot serialize {}: {e}", target.display()))?;
    std::fs::write(&target, bytes).map_err(|e| format!("cannot write {}: {e}", target.display()))
}

impl ReportInputs {
    pub fn scenes(&self) -> &[String] {
        &self.pairs.scenes
    }

    /// The scenes that the capture wrote no usable shot of, which are in no
    /// pair.
    pub fn failed(&self) -> impl Iterator<Item = &str> {
        self.pairs.failed.iter().map(|failed| failed.scene.as_str())
    }

    /// CI needs a board hash and positive dimensions for the compared pairs.
    /// A preview can name further scenes, but sizes promise actual pictures.
    /// A failed capture is no problem of the pairs (`failed` names it).
    pub fn problem(
        &self,
        compared: &BTreeSet<&str>,
        declared: &boards::app_build::Harnesses,
    ) -> Option<String> {
        if self.pairs.problems != 0 {
            return Some("the checker reported shots with no board".to_string());
        }
        if let Some(problem) = self
            .components
            .iter()
            .find_map(|component| component.problem(declared))
        {
            return Some(problem);
        }
        for &scene in compared {
            if !self.pairs.boards.contains_key(scene) {
                return Some(format!("the checker recorded no board hash for {scene}"));
            }
            let Some(sizes) = self.sizes.get(scene) else {
                return Some(format!("the checker recorded no sizes for {scene}"));
            };
            if let Some(problem) = sizes.problem(scene) {
                return Some(problem);
            }
        }
        self.sizes
            .keys()
            .find(|name| !compared.contains(name.as_str()))
            .map(|scene| format!("the checker recorded sizes for {scene} without comparing it"))
    }

    /// Why the pictures and element lists of <scene> in the report in
    /// <report> do not load: a file is missing, or is no PNG or no element
    /// list. None when all four load. Err when the system refuses a read.
    pub fn pair_problem(report: &Path, scene: &str) -> std::io::Result<Option<String>> {
        for file in Self::pair_files(scene) {
            let path = report.join(&file);
            let bytes = match std::fs::read(&path) {
                Ok(bytes) => bytes,
                Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::IsADirectory) => {
                    return Ok(Some(format!("the report lacks {file}")));
                }
                Err(e) => {
                    return Err(std::io::Error::new(
                        e.kind(),
                        format!("cannot read {}: {e}", path.display()),
                    ));
                }
            };
            let loaded = if file.ends_with(".png") {
                Picture::decode(&bytes).map(drop).map_err(|e| e.to_string())
            } else {
                std::str::from_utf8(&bytes)
                    .map_err(|e| e.to_string())
                    .and_then(|text| {
                        ElementList::parse(text)
                            .map(drop)
                            .map_err(|e| e.to_string())
                    })
            };
            if let Err(why) = loaded {
                return Ok(Some(format!("the report's {file} does not load: {why}")));
            }
        }
        Ok(None)
    }

    /// The pictures and element lists recheck reads for a scene.
    pub fn pair_files(scene: &str) -> [String; 4] {
        [
            board_picture(scene),
            shot_picture(scene),
            board_list(scene),
            crate::report::shot_list(scene),
        ]
    }
}

/// The scenes and findings (findings_file.rs `rechecked`) that this checker, version <version>, makes of the pairs
/// the report in <report> holds.
pub(crate) fn text(report: &Path, version: &str, failing: &Failing) -> Result<String, String> {
    let file = report.join(FILE);
    let named: Pairs = serde_json::from_str(
        &std::fs::read_to_string(&file)
            .map_err(|e| format!("cannot read {}: {e}", file.display()))?,
    )
    .map_err(|e| format!("{}: {e}", file.display()))?;
    let mut checked = Vec::new();
    for scene in &named.scenes {
        let [board_png, shot_png, board_elements, _] =
            ReportInputs::pair_files(scene).map(|file| report.join(file));
        let board = Drawn {
            picture: Picture::load(&board_png)?,
            board: Board {
                list: ElementList::load(&board_elements).map_err(|e| e.to_string())?,
                png: board_png,
                hash: named
                    .boards
                    .get(scene)
                    .ok_or_else(|| format!("{}: names no board hash for {scene}", file.display()))?
                    .clone(),
            },
        };
        let shot = load_shot(report, scene)?;
        // The report reads no repo, so the shot's own list gives the platform
        // of the app the scene's first segment names.
        let name = scene_name(scene, shot.list.platform)
            .map_err(|e| format!("{}: {e}", file.display()))?;
        checked.push(verify::compare_pair(&name, board, &shot, shot_png, failing));
    }
    let mut failed = Vec::new();
    for scene in &named.failed {
        let name = scene_name(&scene.scene, scene.platform)
            .map_err(|e| format!("{}: {e}", file.display()))?;
        failed.push(Failed {
            name,
            why: scene.error.clone(),
        });
    }
    // The run has no before run, so each pair's findings fail it, as the
    // checker's own verdict says (`Outcome::passed`). The report holds only
    // the count of the run's problems, so each counts as one that fails.
    let outcome = Outcome {
        runtime: String::new(),
        checked,
        problems: Vec::new(),
        lists: Default::default(),
        not_taken: Vec::new(),
        failed,
        components: Default::default(),
    };
    // A scene that is no pair of the report, a failed capture or a problem,
    // fails the run as before; each pair fails it when it has a finding.
    let mut failing = outcome.failing_scenes();
    failing.extend(
        named
            .failing
            .iter()
            .filter(|scene| !named.scenes.contains(scene))
            .cloned(),
    );
    failing.sort();
    failing.dedup();
    Ok(findings_file::rechecked(
        version,
        &named.capture_version,
        &named.commit,
        &outcome.checked,
        named.problems == 0 && outcome.passed(),
        failing,
    ))
}

/// The findings.json of the report in <report> compared again by this
/// checker, version <version>: the report's own file with the comparison
/// version, the findings, the elements read and the failing scenes that
/// `text` makes. The rest of the file records the pictures and stays, so a
/// run can compare with the report's pictures and these findings
/// (before.rs `load_with_pictures`).
pub(crate) fn findings_file(report: &Path, version: &str) -> Result<String, String> {
    let source = report.join(FILE);
    let mut file: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(&source)
            .map_err(|e| format!("cannot read {}: {e}", source.display()))?,
    )
    .map_err(|e| format!("{}: {e}", source.display()))?;
    // A run compares with the file by each record's kind (before.rs), so the
    // failing warning kinds change nothing here.
    let again: serde_json::Value =
        serde_json::from_str(&text(report, version, &Failing::default())?)
            .expect("`text` writes JSON");
    for key in ["version", "findings", "seen", "failing"] {
        file[key] = again[key].clone();
    }
    Ok(file.to_string())
}

/// The name of the scene <scene>, of the app its first segment names, which
/// runs on <platform>.
fn scene_name(scene: &str, platform: Platform) -> Result<Name, NameError> {
    let app = scene.split('.').next().unwrap_or_default();
    Name::parse_in(
        scene,
        &App {
            name: app.to_string(),
            platform,
        },
    )
}

#[cfg(test)]
#[path = "recheck_tests.rs"]
mod tests;

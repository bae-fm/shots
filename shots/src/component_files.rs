//! Each design-system component's capture file. A component that has a
//! preview keeps the code that captures it on a platform in one file,
//! in the component folder of the app's harness or its Rust component crate
//! (the `shots-declared` line), which declares one shot for each row of the
//! component's preview, named `<app>.component.<thing>.<state>`. A
//! component whose name starts with a platform (`MacRow`) is that platform's;
//! one whose name starts with none (`Artwork`) is every platform's.
//!
//! The listing names each preview row whose shot the component's capture file
//! does not declare, with the file that declares it instead, and each capture
//! file whose component has no preview on its platform. It fails nothing.
//! Web shots are fixture files that each declare one shot by their name, so
//! web keeps no capture files and the listing leaves it out.

use crate::backend;
use crate::declared::{self, DeclarationFolders, Declared};
use crate::names::{App, Name, Platform, Previews};
use crate::settings::{Settings, split_design_only};
use std::path::{Path, PathBuf};

/// Every component's capture file and every capture file with no preview.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct Listing {
    /// Each component with a preview, once for each app that draws it, by
    /// name and then app.
    pub(crate) components: Vec<Component>,
    /// The capture files whose component has no preview on their platform,
    /// by path.
    pub(crate) strays: Vec<Stray>,
    /// The folders that hold a preview and whose name is no component's
    /// name, relative to the repo's top: no capture file can be named for
    /// them.
    pub(crate) unnamed: Vec<String>,
    /// How many components, counted once for each app, the listing
    /// leaves out because the app draws them for the design only
    /// (`shots-design-only`): its app has no view their shots could draw.
    pub(crate) design_only: usize,
    /// How many preview rows, counted once for each app, the listing
    /// leaves out because the app draws them for the design only
    /// (`shots-design-only Component.row`) while it draws the component's
    /// other rows.
    pub(crate) design_only_rows: usize,
}

/// A component of one app: its capture file and its preview's rows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Component {
    pub(crate) name: String,
    pub(crate) app: App,
    /// The capture file, relative to the repo's top.
    pub(crate) file: PathBuf,
    pub(crate) file_exists: bool,
    /// The preview's rows, in the preview's order.
    pub(crate) rows: Vec<Row>,
}

/// A preview row: the shot that draws it and which file declares that shot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Row {
    pub(crate) shot: Name,
    pub(crate) place: Place,
}

/// Which file declares a row's shot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Place {
    /// The component's capture file.
    File,
    /// Another harness file, relative to the repo's top.
    Elsewhere(PathBuf),
    /// No harness file.
    Nowhere,
}

/// A capture file whose component has no preview on its platform.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Stray {
    /// The file, relative to the repo's top.
    pub(crate) file: PathBuf,
    pub(crate) platform: Platform,
    pub(crate) why: String,
}

impl Stray {
    fn named_for(&self, name: &str) -> bool {
        let stem = backend::of(self.platform).component_stem(name);
        self.file.file_stem() == Some(std::ffi::OsStr::new(&stem))
    }
}

impl Listing {
    /// The sentence that counts every row the components leave out of their
    /// capture files, every capture file with no preview and every preview
    /// folder with no component name.
    pub(crate) fn counts(&self) -> String {
        counts(
            &self.components.iter().collect::<Vec<_>>(),
            self.strays.len(),
            self.unnamed.len(),
            (self.design_only, self.design_only_rows),
        )
    }

    /// Whether a row is left out of its capture file, a capture file has no
    /// preview or a preview folder has no component name.
    pub(crate) fn has_gaps(&self) -> bool {
        !self.strays.is_empty()
            || !self.unnamed.is_empty()
            || self.components.iter().any(|c| c.missing().next().is_some())
    }
}

impl Component {
    /// The rows whose shot the capture file does not declare.
    fn missing(&self) -> impl Iterator<Item = &Row> {
        self.rows.iter().filter(|r| r.place != Place::File)
    }
}

/// The listing for the repo at <root>, with its previews, its settings and
/// the shots its harnesses declare.
pub(crate) fn list(
    root: &Path,
    previews: &Previews,
    settings: &Settings,
    declared: &[Declared],
) -> Result<Listing, String> {
    let apps: Vec<(&App, &dyn backend::Backend, &Path)> = settings
        .declared
        .iter()
        .filter_map(|(app, folder)| {
            let backend = backend::of(app.platform);
            backend
                .holds_capture_code()
                .then(|| (app, backend, Path::new(folder)))
        })
        .collect();
    let relative = |path: &Path| path.strip_prefix(root).unwrap_or(path).to_path_buf();

    let mut components = Vec::new();
    let mut design_only = 0;
    let mut design_only_rows = 0;
    if let Some(problem) = design_only_problems(root, previews, settings)?
        .into_iter()
        .next()
    {
        return Err(problem);
    }
    let mut modules = std::collections::BTreeMap::new();
    let mut strays = Vec::new();
    for (app, backend, folder) in &apps {
        let by_stem: std::collections::BTreeMap<_, _> = previews
            .components
            .iter()
            .map(|(name, key)| (backend.component_stem(name), (name, key)))
            .collect();
        let rust = matches!(backend.folders(), DeclarationFolders::Crates { .. });
        let files =
            declared::capture_files(&root.join(folder), app.platform).map_err(|e| e.to_string())?;
        // Rust registries and helpers share the component crate with the capture files.
        for file in files.into_iter().filter(|file| {
            !rust
                || by_stem
                    .get(&file.stem)
                    .is_some_and(|(_, key)| key.applies_to(app.platform))
                || declared.iter().any(|scene| scene.file == file.path)
        }) {
            let stem = file.stem;
            let why = match by_stem.get(&stem) {
                Some((name, key)) => match key.other_owner(app.platform) {
                    Some(owner) => format!(
                        "{name} is a component of {owner}, not of {}",
                        app.platform.word()
                    ),
                    None => {
                        if rust
                            && let Some(other) = modules.insert((*app, *name), relative(&file.path))
                        {
                            return Err(format!(
                                "{} and {} both use the module name for {name}.",
                                other.display(),
                                relative(&file.path).display()
                            ));
                        }
                        continue;
                    }
                },
                None if rust => {
                    format!("No component with a preview uses the Rust module {stem}.")
                }
                None => format!(
                    "no folder {}/{stem} holds a preview.html",
                    boards::preview::COMPONENTS
                ),
            };
            strays.push(Stray {
                file: relative(&file.path),
                platform: app.platform,
                why,
            });
        }
    }
    strays.sort_by(|a, b| a.file.cmp(&b.file));

    for (name, key) in &previews.components {
        let states = preview_rows(root, name, settings)?;
        let preview = root.join(boards::preview::preview_path(name));
        for (app, backend, folder) in &apps {
            if !key.applies_to(app.platform) {
                continue;
            }
            let marked = |row: Option<&str>| {
                settings.design_only.iter().any(|(only, spec)| {
                    only == *app && split_design_only(spec) == (name.as_str(), row)
                })
            };
            if marked(None) {
                design_only += 1;
                continue;
            }
            let file = match modules.get(&(*app, name)) {
                Some(module) => module.clone(),
                None => folder.join(backend.folders().components()).join(format!(
                    "{}.{}",
                    backend.component_stem(name),
                    backend.declaring_extension()
                )),
            };
            let path = root.join(&file);
            let mut rows = Vec::new();
            for state in &states {
                if marked(Some(state)) {
                    design_only_rows += 1;
                    continue;
                }
                let shot = crate::names::component_shot(key, app, state)
                    .map_err(|e| format!("{}: {e}", preview.display()))?;
                let place = match declared.iter().find(|d| d.name == shot) {
                    Some(d) if d.file == path => Place::File,
                    Some(d) => Place::Elsewhere(relative(&d.file)),
                    None => Place::Nowhere,
                };
                rows.push(Row { shot, place });
            }
            components.push(Component {
                name: name.clone(),
                app: (*app).clone(),
                file_exists: path.is_file(),
                file,
                rows,
            });
        }
    }
    components.sort_by(|a, b| a.name.cmp(&b.name).then(a.app.cmp(&b.app)));

    let unnamed = previews
        .unnamed
        .iter()
        .map(|name| format!("{}/{name}", boards::preview::COMPONENTS))
        .collect();
    Ok(Listing {
        components,
        strays,
        unnamed,
        design_only,
        design_only_rows,
    })
}

/// One sentence for each `shots-design-only` name that names a component
/// with no preview on its platform, or a row its component's preview lacks.
pub(crate) fn design_only_problems(
    root: &Path,
    previews: &Previews,
    settings: &Settings,
) -> Result<Vec<String>, String> {
    let mut problems = Vec::new();
    for (app, spec) in &settings.design_only {
        let (name, row) = split_design_only(spec);
        let drawn = previews
            .components
            .iter()
            .find(|(known, key)| known == name && key.applies_to(app.platform));
        let Some((name, _)) = drawn else {
            problems.push(format!(
                "shots-design-only names {name} on {}, which has no preview there",
                app.name
            ));
            continue;
        };
        if let Some(row) = row
            && !preview_rows(root, name, settings)?.contains(&row.to_string())
        {
            problems.push(format!(
                "shots-design-only names {name}.{row} on {}, which is no row of {name}'s preview",
                app.name
            ));
        }
    }
    Ok(problems)
}

/// The ids of the rows of component <name>'s preview page in the repo at
/// <root>.
fn preview_rows(root: &Path, name: &str, settings: &Settings) -> Result<Vec<String>, String> {
    let preview = root.join(boards::preview::preview_path(name));
    let html = std::fs::read_to_string(&preview)
        .map_err(|e| format!("cannot read {}: {e}", preview.display()))?;
    Ok(crate::lint::rows(&html, &settings.preview_calls))
}

/// Fails, naming it, when a name in <only> names no component with a preview
/// and no capture file.
pub(crate) fn check_names(listing: &Listing, only: &[String]) -> Result<(), String> {
    for name in only {
        if !listing.components.iter().any(|c| &c.name == name)
            && !listing.strays.iter().any(|s| s.named_for(name))
        {
            return Err(format!(
                "no component {name} has a preview, and no capture file is named {name}"
            ));
        }
    }
    Ok(())
}

/// The listing as lines of text. With no <only>, each component that has a
/// row its capture file does not declare, with those rows and the file that
/// declares each instead, named from the declare folder, then each capture
/// file with no preview. With component names in <only>, those components
/// with every row, so that someone moving one component's shots sees each
/// row's place, and the capture files named for them. With no <only>, the
/// preview folders whose name is no component name come last. The last line
/// counts what the lines show.
pub(crate) fn lines(listing: &Listing, only: &[String]) -> Vec<String> {
    let named = |name: &str| only.iter().any(|n| n == name);
    let components: Vec<&Component> = listing
        .components
        .iter()
        .filter(|c| {
            if only.is_empty() {
                c.missing().next().is_some()
            } else {
                named(&c.name)
            }
        })
        .collect();
    let strays: Vec<&Stray> = listing
        .strays
        .iter()
        .filter(|s| only.is_empty() || only.iter().any(|name| s.named_for(name)))
        .collect();

    let mut lines = Vec::new();
    for component in &components {
        let file = component.file.display();
        if component.file_exists {
            lines.push(format!(
                "{} on {}: {file}",
                component.name, component.app.name
            ));
        } else {
            lines.push(format!(
                "{} on {}: {file} does not exist",
                component.name, component.app.name
            ));
        }
        // The declare folder, which holds the capture file's Components
        // folder: another file is named from it, the shorter for that.
        let folder = component.file.parent().and_then(Path::parent);
        for row in &component.rows {
            let place = match &row.place {
                Place::File if only.is_empty() => continue,
                Place::File => "this file declares it".to_string(),
                Place::Elsewhere(other) => {
                    let shown = folder
                        .and_then(|f| other.strip_prefix(f).ok())
                        .unwrap_or(other);
                    format!("{} declares it, not this file", shown.display())
                }
                Place::Nowhere => "no harness file declares it".to_string(),
            };
            lines.push(format!("  {}: {place}", row.shot));
        }
    }
    if !strays.is_empty() {
        lines.push("Capture files with no preview:".to_string());
        for stray in &strays {
            lines.push(format!("  {}: {}", stray.file.display(), stray.why));
        }
    }
    let unnamed: &[String] = if only.is_empty() {
        &listing.unnamed
    } else {
        &[]
    };
    if !unnamed.is_empty() {
        lines.push(
            "Preview folders whose name is no component name, so no capture file can be named for them:"
                .to_string(),
        );
        for folder in unnamed {
            lines.push(format!("  {folder}"));
        }
    }
    lines.push(counts(
        &components,
        strays.len(),
        unnamed.len(),
        (listing.design_only, listing.design_only_rows),
    ));
    lines
}

/// The sentence that counts the rows <components> leave out of their capture
/// files, the <strays>, the <unnamed> preview folders and the components the
/// listing leaves out because they draw for the design only, <design_only>
/// whole components and <design_only_rows> single rows of the rest.
fn counts(
    components: &[&Component],
    strays: usize,
    unnamed: usize,
    (design_only, design_only_rows): (usize, usize),
) -> String {
    let rows = components
        .iter()
        .map(|c| c.missing().count())
        .sum::<usize>();
    let short = components
        .iter()
        .filter(|c| c.missing().next().is_some())
        .count();
    let mut parts = Vec::new();
    if rows > 0 {
        parts.push(format!(
            "{rows} preview {} of {short} {} {} no shot in {} capture {}",
            if rows == 1 { "row" } else { "rows" },
            if short == 1 {
                "component"
            } else {
                "components"
            },
            if rows == 1 { "has" } else { "have" },
            if short == 1 { "its" } else { "their" },
            if short == 1 { "file" } else { "files" },
        ));
    }
    if strays > 0 {
        parts.push(format!(
            "{strays} capture {} no preview",
            if strays == 1 {
                "file has"
            } else {
                "files have"
            }
        ));
    }
    if unnamed > 0 {
        parts.push(format!(
            "{unnamed} preview {} no component name",
            if unnamed == 1 {
                "folder has"
            } else {
                "folders have"
            }
        ));
    }
    let gaps = match parts.split_last() {
        None => "Each preview row has its shot in its component's capture file.".to_string(),
        Some((last, [])) => format!("{last}."),
        Some((last, rest)) => format!("{}, and {last}.", rest.join(", ")),
    };
    let mut left_out = Vec::new();
    if design_only > 0 {
        left_out.push(format!(
            "{design_only} {} draw for the design only and have no shots.",
            if design_only == 1 {
                "component"
            } else {
                "components"
            }
        ));
    }
    if design_only_rows > 0 {
        left_out.push(format!(
            "{design_only_rows} preview {} for the design only and {} no shot.",
            if design_only_rows == 1 {
                "row draws"
            } else {
                "rows draw"
            },
            if design_only_rows == 1 { "has" } else { "have" },
        ));
    }
    if left_out.is_empty() {
        return gaps;
    }
    format!("{gaps} {}", left_out.join(" "))
}

#[cfg(test)]
#[path = "component_files_tests.rs"]
mod tests;

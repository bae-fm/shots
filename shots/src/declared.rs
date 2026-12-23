//! The folders of the app's shots-declared line give its declarations.
//! Rust and Kotlin use the first argument of shot and component calls,
//! Swift uses board name literals and web uses fixture filenames.

use crate::backend;
use drawing::names::{App, Name, NameError, Platform};
use regex::Regex;
use std::path::{Path, PathBuf};

#[derive(Debug, thiserror::Error)]
pub(crate) enum DeclaredError {
    #[error("{0}: {1}")]
    Name(PathBuf, NameError),
    #[error("cannot read {0}: {1}")]
    Read(PathBuf, std::io::Error),
    #[error(
        "{0}: a scene shown in its window is written `ShotScene(id: \"<board name>\", …, frame: .window(…)) {{ … }}` so the tool can tell it needs the window"
    )]
    WindowScene(PathBuf),
    #[error(
        "{0}: a scene that takes the keyboard focus is written `ShotScene(id: \"<board name>\", …, takesFocus: true) {{ … }}` so the tool can tell it takes the focus"
    )]
    FocusScene(PathBuf),
    #[error("{0}: {1}")]
    Rust(PathBuf, syn::Error),
    #[error("{0}: the file's name is not UTF-8")]
    NotUtf8(PathBuf),
    #[error("{first} and {second} both declare {name}; one file declares each shot")]
    Twice {
        name: String,
        first: PathBuf,
        second: PathBuf,
    },
    #[error(
        "{} has no shots-declared line, so there is no harness to read",
        drawing::settings::FILE
    )]
    NoHarness,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Declared {
    pub name: Name,
    pub file: PathBuf,
    pub marks: Marks,
}

/// What a harness's source says of how a shot is drawn.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Marks {
    /// The scene is shown in its window, drawn on a display of the Mac's.
    /// Declared in Swift by `frame: .window(…)` among the arguments of its
    /// `ShotScene(` call.
    pub in_window: bool,
    /// The scene's window must be drawn by an app that holds the keyboard
    /// focus, so only a run given `--windows` takes it. Declared in Swift by
    /// `takesFocus: true` among the same arguments.
    pub takes_focus: bool,
}

/// How a platform reads each folder that `shots-declared` names.
#[derive(Clone, Copy)]
pub enum DeclarationFolders {
    /// The folder's own files and its component folder.
    Together { components: &'static str },
    /// The folder with its subfolders, where a Rust crate keeps its modules.
    Crates,
}

impl DeclarationFolders {
    /// Where the capture file called <file> sits below a declaration folder.
    pub(crate) fn capture_path(self, file: &str) -> PathBuf {
        match self {
            Self::Together { components } => Path::new(components).join(file),
            Self::Crates => PathBuf::from(file),
        }
    }
}

pub fn declaration_folders(platform: Platform) -> DeclarationFolders {
    backend::of(platform).folders()
}

/// The name of the file at <path> without its extension.
fn stem(path: &Path) -> Result<&str, DeclaredError> {
    path.file_stem()
        .and_then(|s| s.to_str())
        .ok_or_else(|| DeclaredError::NotUtf8(path.to_path_buf()))
}

/// A harness file: its path, and its name without its extension.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct HarnessFile {
    pub(crate) path: PathBuf,
    pub(crate) stem: String,
}

/// The files of <platform> that can be a component's capture file, in the
/// declaration folders <folders> of the repo at <root>, each once and in path
/// order: those of each folder's component folder, or each file of a Rust
/// crate's folders, its registry modules among them.
pub(crate) fn capture_files(
    root: &Path,
    folders: &[String],
    platform: Platform,
) -> Result<Vec<HarnessFile>, DeclaredError> {
    let mut files = Vec::new();
    for folder in folders {
        let folder = root.join(folder);
        match declaration_folders(platform) {
            DeclarationFolders::Together { components } => {
                files.extend(component_folder(&folder.join(components), platform)?)
            }
            DeclarationFolders::Crates => files.extend(harness_in(&folder, platform)?),
        }
    }
    Ok(each_once(files))
}

/// The files of <platform> that can declare a shot, in the declaration folders
/// <folders> of the repo at <root>, each once: the capture files, and each
/// folder's own files where the component folder is apart.
fn declaration_files(
    root: &Path,
    folders: &[String],
    platform: Platform,
) -> Result<Vec<HarnessFile>, DeclaredError> {
    let mut files = capture_files(root, folders, platform)?;
    if let DeclarationFolders::Together { .. } = declaration_folders(platform) {
        for folder in folders {
            files.extend(harness_in(&root.join(folder), platform)?);
        }
    }
    Ok(each_once(files))
}

fn each_once(mut files: Vec<HarnessFile>) -> Vec<HarnessFile> {
    files.sort_by(|a, b| a.path.cmp(&b.path));
    files.dedup_by(|a, b| a.path == b.path);
    files
}

/// The files of the component folder at <path>. A declaration folder can have
/// none.
fn component_folder(path: &Path, platform: Platform) -> Result<Vec<HarnessFile>, DeclaredError> {
    match harness_in(path, platform) {
        // A dangling link means a folder is missing, not that the app has no components.
        Err(DeclaredError::Read(_, e)) if e.kind() == std::io::ErrorKind::NotFound => {
            match path.symlink_metadata() {
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
                Err(error) => Err(DeclaredError::Read(path.to_path_buf(), error)),
                Ok(_) => Err(DeclaredError::Read(path.to_path_buf(), e)),
            }
        }
        result => result,
    }
}

/// The harness files of <platform> in <directory>, each a file with the
/// harness's extension that is no test of the harness: a test writes its own
/// boards and declares none. A Rust crate can put a module in a subfolder, so
/// its subfolders are read too.
fn harness_in(directory: &Path, platform: Platform) -> Result<Vec<HarnessFile>, DeclaredError> {
    let backend = backend::of(platform);
    let modules = matches!(backend.folders(), DeclarationFolders::Crates);
    let mut harness = Vec::new();
    let mut folders = vec![directory.to_owned()];
    while let Some(folder) = folders.pop() {
        let read_error = |error| DeclaredError::Read(folder.clone(), error);
        for entry in std::fs::read_dir(&folder).map_err(read_error)? {
            let entry = entry.map_err(read_error)?;
            let path = entry.path();
            if modules && entry.file_type().map_err(read_error)?.is_dir() {
                if backend.is_source(stem(&path)?) {
                    folders.push(path);
                }
            } else if path.extension().and_then(|e| e.to_str())
                == Some(backend.declaring_extension())
            {
                let stem = stem(&path)?.to_string();
                if backend.is_source(&stem) {
                    harness.push(HarnessFile { path, stem });
                }
            }
        }
    }
    Ok(harness)
}

/// Every shot the harnesses in <folders> (each app's declaration folders,
/// relative to <root>) declare, in name order. The Swift reader can see
/// several references to one scene in a file. Rust calls register distinct
/// scenes even within a single file.
pub(crate) fn read(
    root: &Path,
    folders: &[(App, Vec<String>)],
) -> Result<Vec<Declared>, DeclaredError> {
    if folders.is_empty() {
        return Err(DeclaredError::NoHarness);
    }
    let mut all = Vec::new();
    for (app, directories) in folders {
        for file in declaration_files(root, directories, app.platform)? {
            all.extend(backend::of(app.platform).declared_in(&file.path, app)?);
        }
    }
    all.sort_by(|a, b| a.name.cmp(&b.name).then(a.file.cmp(&b.file)));
    if let Some(pair) = all.windows(2).find(|pair| pair[0].name == pair[1].name) {
        return Err(DeclaredError::Twice {
            name: pair[0].name.to_string(),
            first: pair[0].file.clone(),
            second: pair[1].file.clone(),
        });
    }
    Ok(all)
}

/// The one shot of <app> the fixture file <path> declares by its name.
pub(crate) fn declared_by_name(path: &Path, app: &App) -> Result<Vec<Declared>, DeclaredError> {
    let name =
        Name::parse_in(stem(path)?, app).map_err(|e| DeclaredError::Name(path.to_path_buf(), e))?;
    Ok(vec![Declared {
        name,
        file: path.to_path_buf(),
        marks: Marks::default(),
    }])
}

/// The shots of <app> the Swift source <path> declares, in the order it writes
/// them.
pub(crate) fn declared_in_swift(path: &Path, app: &App) -> Result<Vec<Declared>, DeclaredError> {
    let source = without_line_comments(&read_source(path)?);
    let found = swift(&source, app);
    let count = |mark: fn(&Marks) -> bool| found.iter().filter(|f| mark(&f.1)).count();
    if window_frames(&source) != count(|m| m.in_window) {
        return Err(DeclaredError::WindowScene(path.to_path_buf()));
    }
    if focus_markers(&source) != count(|m| m.takes_focus) {
        return Err(DeclaredError::FocusScene(path.to_path_buf()));
    }
    named(path, app, found)
}

/// The shots of <app> the Kotlin source <path> declares, in the order it
/// writes them.
pub(crate) fn declared_in_kotlin(path: &Path, app: &App) -> Result<Vec<Declared>, DeclaredError> {
    named(path, app, kotlin(&read_source(path)?))
}

#[path = "rust_scenes.rs"]
mod rust_scenes;
pub(crate) use rust_scenes::declared_in_rust;

fn read_source(path: &Path) -> Result<String, DeclaredError> {
    std::fs::read_to_string(path).map_err(|e| DeclaredError::Read(path.to_path_buf(), e))
}

fn named(
    path: &Path,
    app: &App,
    found: Vec<(String, Marks)>,
) -> Result<Vec<Declared>, DeclaredError> {
    let mut seen = std::collections::BTreeSet::new();
    found
        .into_iter()
        .filter(|(text, _)| seen.insert(text.clone()))
        .map(|(text, marks)| {
            Ok(Declared {
                name: Name::parse_in(&text, app)
                    .map_err(|e| DeclaredError::Name(path.to_path_buf(), e))?,
                file: path.to_path_buf(),
                marks,
            })
        })
        .collect()
}

/// The first string argument of each `shot(` and `component(` call.
fn kotlin(source: &str) -> Vec<(String, Marks)> {
    let call = Regex::new(r#"\b(?:shot|component)\(\s*"([^"]*)""#).unwrap();
    call.captures_iter(source)
        .map(|c| (c[1].to_string(), Marks::default()))
        .collect()
}

/// Each string literal that begins like a board name of <app>, with whether it is
/// the id of a `ShotScene(…)` call whose arguments give `frame: .window(` and
/// `takesFocus: true`.
fn swift(source: &str, app: &App) -> Vec<(String, Marks)> {
    let app = regex::escape(&app.name);
    let literal = Regex::new(&format!(r#""({app}\.[^"\s]*)""#)).unwrap();
    let scene = Regex::new(&format!(
        r#"ShotScene\(\s*id:\s*"({app}\.[^"\s]*)"[^{{}}]*?\)\s*\{{"#
    ))
    .unwrap();
    let calls: Vec<(&str, Marks)> = scene
        .captures_iter(source)
        .map(|c| {
            let marks = Marks {
                in_window: c[0].contains("frame: .window("),
                takes_focus: c[0].contains("takesFocus: true"),
            };
            (c.get(1).unwrap().as_str(), marks)
        })
        .collect();
    literal
        .captures_iter(source)
        .map(|c| {
            let mut marks = Marks::default();
            for (id, called) in &calls {
                if *id == &c[1] {
                    marks.in_window |= called.in_window;
                    marks.takes_focus |= called.takes_focus;
                }
            }
            (c[1].to_string(), marks)
        })
        .collect()
}

/// The source without its whole-line comments, which may describe a scene's
/// form in the very words the readers look for.
fn without_line_comments(source: &str) -> String {
    source
        .lines()
        .filter(|l| !l.trim_start().starts_with("//"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// How many times the source writes `frame: .window(`, each of which the
/// reading above must have tied to a scene id.
fn window_frames(source: &str) -> usize {
    source.matches("frame: .window(").count()
}

/// How many times the source writes `takesFocus: true` outside a string
/// literal, each of which the reading above must have tied to a scene id.
fn focus_markers(source: &str) -> usize {
    let literal = Regex::new(r#""[^"\n]*""#).unwrap();
    literal
        .replace_all(source, "\"\"")
        .matches("takesFocus: true")
        .count()
}

/// Each shot the harnesses in <folders> declare under <root>, in name order.
pub fn declared_scenes(
    root: &Path,
    folders: &[(App, Vec<String>)],
) -> Result<Vec<Declared>, String> {
    read(root, folders).map_err(|e| e.to_string())
}

#[cfg(test)]
#[path = "declared_tests.rs"]
mod tests;

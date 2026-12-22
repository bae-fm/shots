//! The design files the boards render from: the design system the boards
//! load, the files and the text of a scene's page, a board's frame, and the
//! hash of everything a board's picture depends on, which a comparison records
//! beside each picture.

use crate::names::{Name, Previews};
use crate::render::preview::{REACT, REACT_DOM};
use crate::settings::{Markers, Preview, Settings};
use boards::{MOCKS, Source, board_path};
use regex::Regex;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// The design system's built files, as the hashes name them: their paths in
/// the repo.
const TOKENS: &str = boards::TOKENS_CSS;
const BUNDLE_CSS: &str = "design/system/components/bundle.css";
const BUNDLE_JS: &str = "design/system/components/bundle.js";

/// The files of a folder that `DesignSystem::write` writes.
const NAMESPACE_FILE: &str = "namespace";
const TOKENS_FILE: &str = "tokens.css";
const BUNDLE_CSS_FILE: &str = "bundle.css";
const BUNDLE_JS_FILE: &str = "bundle.js";

#[derive(Debug, thiserror::Error)]
pub(crate) enum DesignError {
    #[error("{0}")]
    Build(#[from] boards::Error),
    #[error("cannot read {path}: {reason}")]
    Unreadable { path: PathBuf, reason: String },
    #[error("{0} is not valid canvas.json: {1}")]
    BadCanvas(PathBuf, String),
    #[error("canvas.json has no board {0}")]
    NoFrame(String),
    #[error("canvas.json has a board {0}, which names no board file (<name>.dc.html)")]
    NoBoardFile(String),
    #[error("{0} does not name a regular board file")]
    NotARegularBoardFile(PathBuf),
    #[error("board {board} imports {part}, but {file} does not exist")]
    MissingPart {
        board: String,
        part: String,
        file: PathBuf,
    },
}

/// A board's frame on the canvas, in points.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub(crate) struct Frame {
    pub(crate) w: u32,
    pub(crate) h: u32,
}

#[derive(Deserialize)]
struct Canvas {
    boards: BTreeMap<String, Frame>,
}

/// The design system the boards load, built from the repo's files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DesignSystem {
    /// The folder the boards load it from, `ds/<namespace>/`.
    pub(crate) namespace: String,
    pub(crate) tokens_css: String,
    pub(crate) bundle_css: String,
    pub(crate) bundle_js: String,
    /// The folder the boards' SF Mono files are served from, which
    /// `tokens_css` has rules for (`boards::fonts`).
    pub(crate) fonts: Option<PathBuf>,
}

impl DesignSystem {
    /// The design system of the repo at <root>, its bundles built in a
    /// scratch folder in the cache of <folders>, with rules for the SF Mono
    /// files in its fonts folder; nothing is written into the repo.
    pub(crate) fn of(root: &Path, folders: &boards::Folders) -> Result<Self, DesignError> {
        let namespace = Self::namespace_of(root)?;
        let [tokens_css, bundle_css, bundle_js] = Source::Dir(root).board_design_system(folders)?;
        Ok(Self {
            namespace,
            tokens_css,
            bundle_css,
            bundle_js,
            fonts: folders.fonts.clone(),
        })
    }

    /// The design system of the repo at <root> with no rules for the SF Mono
    /// files, its bundles built by the Python at <python> in a scratch folder
    /// in <cache>. `read` adds the rules of the machine that draws with it.
    pub(crate) fn without_fonts(
        root: &Path,
        cache: &Path,
        python: &Path,
    ) -> Result<Self, DesignError> {
        let namespace = Self::namespace_of(root)?;
        let [css, bundle_css, bundle_js] = Source::Dir(root).design_system_by(python, cache)?;
        Ok(Self {
            namespace,
            tokens_css: format!("{css}\n"),
            bundle_css,
            bundle_js,
            fonts: None,
        })
    }

    /// The folder that the boards of the repo at <root> load their design
    /// system from, which canvas.json names.
    fn namespace_of(root: &Path) -> Result<String, DesignError> {
        let canvas = root.join(boards::CANVAS);
        let index: serde_json::Value = serde_json::from_slice(&read(&canvas)?)
            .map_err(|e| DesignError::BadCanvas(canvas, e.to_string()))?;
        Ok(boards::design_namespace(&index)?)
    }

    /// Writes the namespace and the built files into the folder <into>, which
    /// `read` reads, so that one step builds the design system and others
    /// draw with it (draw_program.rs).
    pub(crate) fn write(&self, into: &Path) -> Result<(), String> {
        std::fs::create_dir_all(into)
            .map_err(|e| format!("cannot prepare {}: {e}", into.display()))?;
        for (file, text) in [
            (NAMESPACE_FILE, self.namespace.as_str()),
            (TOKENS_FILE, &self.tokens_css),
            (BUNDLE_CSS_FILE, &self.bundle_css),
            (BUNDLE_JS_FILE, &self.bundle_js),
        ] {
            let path = into.join(file);
            std::fs::write(&path, text)
                .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
        }
        Ok(())
    }

    /// The design system that `write` wrote into <from>, with rules for the SF
    /// Mono files in <fonts> added to its tokens; without <fonts>, as it was
    /// written.
    pub(crate) fn read(from: &Path, fonts: Option<PathBuf>) -> Result<Self, String> {
        let text = |file: &str| {
            let path = from.join(file);
            std::fs::read_to_string(&path)
                .map_err(|e| format!("cannot read {}: {e}", path.display()))
        };
        let mut tokens_css = text(TOKENS_FILE)?;
        if let Some(fonts) = &fonts {
            tokens_css.push_str(&boards::fonts::font_face_css(fonts).map_err(|e| e.text())?);
        }
        Ok(Self {
            namespace: text(NAMESPACE_FILE)?,
            tokens_css,
            bundle_css: text(BUNDLE_CSS_FILE)?,
            bundle_js: text(BUNDLE_JS_FILE)?,
            fonts,
        })
    }

    /// The built files under the names the hashes give them.
    fn built(&self) -> [(&'static str, &str); 3] {
        [
            (TOKENS, &self.tokens_css),
            (BUNDLE_CSS, &self.bundle_css),
            (BUNDLE_JS, &self.bundle_js),
        ]
    }
}

/// Runs <use_it> over the design files of the repo at <root> as they are at
/// revision <rev>, written into a scratch folder of <cache> (the design
/// system's inputs and the repo's `.shots` included).
pub(crate) fn at_revision<T>(
    git: &boards::Git,
    root: &Path,
    rev: &str,
    cache: &Path,
    use_it: impl FnOnce(&Path) -> Result<T, String>,
) -> Result<T, String> {
    let source = boards::Source::Commit {
        git,
        repo: root,
        rev,
    };
    source.check().map_err(|e| e.text())?;
    let mut paths = vec!["design".to_string()];
    paths.extend(
        source
            .design_system_inputs()
            .map_err(|e| e.text())?
            .into_iter()
            .filter(|p| p != "design" && !p.starts_with("design/")),
    );
    if boards::exists_in(git, root, rev, crate::settings::FILE).map_err(|e| e.text())? {
        paths.push(crate::settings::FILE.to_string());
    }
    boards::in_scratch(cache, |work| {
        boards::export(git, root, rev, &paths, work, "the design files")?;
        use_it(work).map_err(boards::Error::new)
    })
    .map_err(|e| format!("{rev}: {}", e.text()))
}

fn read(path: &Path) -> Result<Vec<u8>, DesignError> {
    std::fs::read(path).map_err(|e| DesignError::Unreadable {
        path: path.to_path_buf(),
        reason: e.to_string(),
    })
}

/// The boards the design session marks ready to be shot, one name a line.
pub(crate) fn ready_boards(root: &Path) -> Result<Vec<String>, DesignError> {
    let text = String::from_utf8_lossy(&read(&root.join(MOCKS).join("shots.txt"))?).into_owned();
    Ok(text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(str::to_string)
        .collect())
}

/// Every board's frame from `canvas.json`, by board name. Every entry must
/// refer to a file in the design tree.
pub(crate) fn frames(root: &Path) -> Result<BTreeMap<String, Frame>, DesignError> {
    let frames = canvas_frames(root)?;
    for name in frames.keys() {
        match board_is_file(root, name) {
            Ok(true) => {}
            Ok(false) => return Err(DesignError::NotARegularBoardFile(board_file(root, name))),
            Err(error) => {
                return Err(DesignError::Unreadable {
                    path: board_file(root, name),
                    reason: error.to_string(),
                });
            }
        }
    }
    Ok(frames)
}

pub(crate) fn canvas_frames(root: &Path) -> Result<BTreeMap<String, Frame>, DesignError> {
    let path = root.join(boards::CANVAS);
    let canvas: Canvas = serde_json::from_slice(&read(&path)?)
        .map_err(|e| DesignError::BadCanvas(path, e.to_string()))?;
    canvas
        .boards
        .into_iter()
        .map(
            |(file, frame)| match file.strip_suffix(boards::BOARD_SUFFIX) {
                Some(name) => Ok((name.to_string(), frame)),
                None => Err(DesignError::NoBoardFile(file)),
            },
        )
        .collect()
}

/// The board's frame from `canvas.json`.
pub(crate) fn frame(root: &Path, name: &str) -> Result<Frame, DesignError> {
    canvas_frames(root)?
        .remove(name)
        .ok_or_else(|| DesignError::NoFrame(name.to_string()))
}

/// Whether the screen board's path is a regular file.
pub(crate) fn board_is_file(root: &Path, name: &str) -> std::io::Result<bool> {
    std::fs::metadata(board_file(root, name)).map(|file| file.is_file())
}

/// The file of the board `name`.
fn board_file(root: &Path, name: &str) -> PathBuf {
    root.join(board_path(name))
}

/// The board's file and every part it mounts with `dc-import`, parts of parts
/// included, by name.
pub(crate) fn reached(root: &Path, name: &str) -> Result<BTreeMap<String, PathBuf>, DesignError> {
    let import = Regex::new(r#"<dc-import\s[^>]*?\bname="([^"]+)""#).unwrap();
    let mut files = BTreeMap::new();
    let mut pending = vec![(name.to_string(), name.to_string())];
    let mut seen = BTreeSet::new();
    while let Some((part, importer)) = pending.pop() {
        if !seen.insert(part.clone()) {
            continue;
        }
        let file = board_file(root, &part);
        let present = match board_is_file(root, &part) {
            Ok(is_file) => is_file,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => false,
            Err(error) => {
                return Err(DesignError::Unreadable {
                    path: file,
                    reason: error.to_string(),
                });
            }
        };
        if !present {
            return Err(DesignError::MissingPart {
                board: importer,
                part,
                file,
            });
        }
        let html = String::from_utf8_lossy(&read(&file)?).into_owned();
        for captures in import.captures_iter(&html) {
            pending.push((captures[1].to_string(), part.clone()));
        }
        files.insert(part, file);
    }
    Ok(files)
}

/// The paths in the repo at <root> of the files that the scene <name> is drawn
/// from besides the design system: its board with the parts it mounts, or its
/// component's preview.
pub(crate) fn page_files(
    root: &Path,
    name: &Name,
    previews: &Previews,
) -> Result<BTreeSet<String>, DesignError> {
    Ok(match name {
        Name::Screen(_) => reached(root, &name.to_string())?
            .keys()
            .map(|part| board_path(part))
            .collect(),
        Name::Component(component) => BTreeSet::from([boards::preview::preview_path(
            &component.component(previews),
        )]),
    })
}

/// What the pages of the scenes <names> of the repo at <root> write down, from
/// which the part of the design system they draw with is computed (part.rs):
/// the text of their files, and the class that <settings> give the body of a
/// component's preview.
pub(crate) fn page_texts<'n>(
    root: &Path,
    names: impl IntoIterator<Item = &'n Name>,
    previews: &Previews,
    settings: &Settings,
) -> Result<Vec<String>, DesignError> {
    let mut files = BTreeSet::new();
    let mut classes = BTreeSet::new();
    for name in names {
        files.extend(page_files(root, name, previews)?);
        if let Name::Component(_) = name {
            classes.extend(settings.markers(name.app()).body_class);
        }
    }
    let mut texts = Vec::new();
    for file in files {
        texts.push(String::from_utf8_lossy(&read(&root.join(file))?).into_owned());
    }
    texts.extend(classes.into_iter().map(str::to_string));
    Ok(texts)
}

fn feed(hasher: &mut Sha256, label: &str, bytes: &[u8]) {
    hasher.update(label.as_bytes());
    hasher.update([0]);
    hasher.update((bytes.len() as u64).to_le_bytes());
    hasher.update(bytes);
}

/// What every board's picture depends on besides its own files: the part of
/// the design system it draws with (part.rs), the browser, the program that
/// draws and reads it, the markers of its app, and the pixels per point it
/// draws at.
pub(crate) struct Common<'a> {
    pub(crate) design: &'a DesignSystem,
    pub(crate) browser_version: &'a str,
    pub(crate) program_version: &'a str,
    pub(crate) markers: Markers<'a>,
    pub(crate) scale: f64,
}

impl Common<'_> {
    fn feed(&self, hasher: &mut Sha256) {
        for (label, text) in self.design.built() {
            feed(hasher, label, text.as_bytes());
        }
        feed(hasher, "browser", self.browser_version.as_bytes());
        feed(hasher, "program", self.program_version.as_bytes());
        let Markers {
            unshot,
            animated,
            pictures,
            slot,
            glyph,
            window,
            focus,
            selection,
            body_class,
        } = self.markers;
        for (label, selectors) in [
            ("unshot", unshot),
            ("animated", animated),
            ("pictures", pictures),
        ] {
            feed(hasher, label, selectors.join("\n").as_bytes());
        }
        for (label, marker) in [
            ("slot", slot),
            ("glyph", glyph),
            ("window", window),
            ("focus", focus),
            ("selection", selection),
            ("body class", body_class),
        ] {
            if let Some(marker) = marker {
                feed(hasher, label, marker.as_bytes());
            }
        }
        feed(hasher, "scale", self.scale.to_string().as_bytes());
    }
}

/// What the picture of the screen board `name` depends on: its file and the
/// parts it mounts, its frame on the canvas, the runtime copy, and what every
/// board's picture depends on (`Common`).
pub(crate) fn board_hash(
    root: &Path,
    name: &str,
    runtime_sha256: &str,
    common: &Common,
) -> Result<String, DesignError> {
    let mut hasher = Sha256::new();
    for (part, file) in reached(root, name)? {
        feed(&mut hasher, &format!("board {part}"), &read(&file)?);
    }
    let frame = frame(root, name)?;
    feed(
        &mut hasher,
        "frame",
        format!("{}x{}", frame.w, frame.h).as_bytes(),
    );
    feed(&mut hasher, "runtime", runtime_sha256.as_bytes());
    common.feed(&mut hasher);
    Ok(crate::hex::hex(&hasher.finalize()))
}

/// What the picture of the component shot `name`, which draws the row
/// `state` of <component>'s preview, depends on: the preview page, the shot's
/// name (its platform and state), the copies of React, the marks <rows> of a
/// preview's rows, and what every board's picture depends on (`Common`).
pub(crate) fn preview_hash(
    root: &Path,
    name: &str,
    component: &str,
    rows: Option<&Preview>,
    common: &Common,
) -> Result<String, DesignError> {
    let mut hasher = Sha256::new();
    let preview = root.join(boards::preview::preview_path(component));
    feed(
        &mut hasher,
        &format!("preview {component}"),
        &read(&preview)?,
    );
    feed(&mut hasher, "shot", name.as_bytes());
    feed(&mut hasher, "react", REACT.as_bytes());
    feed(&mut hasher, "react-dom", REACT_DOM.as_bytes());
    if let Some(marks) = rows {
        feed(
            &mut hasher,
            "preview marks",
            format!("{}\n{}\n{}", marks.row, marks.name, marks.cell).as_bytes(),
        );
    }
    common.feed(&mut hasher);
    Ok(crate::hex::hex(&hasher.finalize()))
}

#[cfg(test)]
#[path = "design_tests.rs"]
pub(crate) mod tests;

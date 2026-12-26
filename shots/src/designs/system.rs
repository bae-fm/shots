//! The design system of a source as the pages of its boards load it: the
//! files tokens.css, bundle.css, bundle.js and React in one folder.

use std::collections::BTreeMap;
use std::hash::{DefaultHasher, Hasher as _};
use std::io::Write as _;
use std::os::unix::fs::MetadataExt as _;
use std::path::Path;

use base64::Engine as _;
use boards::{Folders, Source, fonts};
use drawing::render::{REACT, REACT_DOM};

use super::{Result, text, write_file};

#[derive(PartialEq, Eq)]
pub(super) struct System {
    tokens_css: String,
    bundle_css: String,
    bundle_js: String,
}

impl System {
    /// The design system of <from>. Its tokens.css ends with the SF Mono rules
    /// for the files in the fonts folder of <folders>, each file inside its
    /// rule: a page read from a server cannot load a file of the computer, and
    /// a sandboxed frame loads no font of another origin.
    pub(super) fn read(from: &Source, folders: &Folders) -> Result<System> {
        let mut tokens_css = from.tokens_css().map_err(text)?;
        let [bundle_css, bundle_js] = bundles(from, &folders.cache)?;
        if let Some(dir) = &folders.fonts {
            let faces = fonts::font_faces(dir, |_, path| {
                let file = std::fs::read(path)
                    .map_err(|e| boards::Error::new(format!("reading {}: {e}", path.display())))?;
                let file = base64::engine::general_purpose::STANDARD.encode(file);
                Ok(format!("data:font/otf;base64,{file}"))
            })
            .map_err(text)?;
            tokens_css = format!("{tokens_css}\n{faces}\n");
        }
        Ok(System {
            tokens_css,
            bundle_css,
            bundle_js,
        })
    }

    /// Writes the files into <folder>, which the pages there load by name.
    pub(super) fn write(&self, folder: &Path) -> Result<()> {
        for (name, contents) in [
            ("tokens.css", self.tokens_css.as_str()),
            ("bundle.css", &self.bundle_css),
            ("bundle.js", &self.bundle_js),
            ("react.js", REACT),
            ("react-dom.js", REACT_DOM),
        ] {
            write_file(&folder.join(name), contents)?;
        }
        Ok(())
    }
}

/// The bundle.css and bundle.js of <from>. A commit's are kept in <cache> by
/// `boards`. A checkout's are kept there with the marks of the files that the
/// bundler reads, and built again only when a mark differs: the scratch view
/// draws after each save of a board, which is none of those files.
fn bundles(from: &Source, cache: &Path) -> Result<[String; 2]> {
    let built = || {
        let [_, css, js] = from.design_system(cache).map_err(text)?;
        Ok([css, js])
    };
    let Source::Dir(root) = from else {
        return built();
    };
    let inputs = from.design_system_inputs().map_err(text)?;
    let marks = format!("{:016x}", hashed(&marks(root, &inputs)?));
    let kept = cache.join(format!("bundles-{:016x}", hashed(root)));
    if let Some(bundles) = read_kept(&kept, &marks)? {
        return Ok(bundles);
    }
    // The marks are of the files before the build: a save during it makes the
    // next draw build again.
    let [css, js] = built()?;
    let writing = |e: std::io::Error| format!("writing {}: {e}", kept.display());
    let mut file = tempfile::NamedTempFile::new_in(cache).map_err(writing)?;
    write!(file, "{marks}\n{}\n{css}{js}", css.len()).map_err(writing)?;
    file.persist(&kept).map_err(|e| writing(e.error))?;
    Ok([css, js])
}

fn hashed(value: &(impl std::hash::Hash + ?Sized)) -> u64 {
    let mut hasher = DefaultHasher::new();
    value.hash(&mut hasher);
    hasher.finish()
}

/// The bundles in the file <kept>, or None when it is not there or has those of
/// other marks than <marks>.
fn read_kept(kept: &Path, marks: &str) -> Result<Option<[String; 2]>> {
    let contents = match std::fs::read_to_string(kept) {
        Ok(contents) => contents,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("reading {}: {error}", kept.display())),
    };
    let parts = contents.split_once('\n').and_then(|(of, rest)| {
        let (length, bundles) = rest.split_once('\n')?;
        Some((of, bundles.split_at_checked(length.parse().ok()?)?))
    });
    let Some((of, (css, js))) = parts else {
        return Err(format!("{} holds no bundles: delete it", kept.display()));
    };
    Ok((of == marks).then(|| [css.to_string(), js.to_string()]))
}

/// What says whether a file under <inputs>, paths in <root>, was written, came
/// or went: each one's path, size, times and inode. A link has its own marks,
/// and what it names is one of the inputs.
fn marks(root: &Path, inputs: &[String]) -> Result<BTreeMap<std::path::PathBuf, [i64; 6]>> {
    let mut marks = BTreeMap::new();
    let mut todo: Vec<_> = inputs.iter().map(|input| root.join(input)).collect();
    while let Some(path) = todo.pop() {
        let reading = |e: std::io::Error| format!("reading {}: {e}", path.display());
        let file = std::fs::symlink_metadata(&path).map_err(reading)?;
        if file.is_dir() {
            for entry in std::fs::read_dir(&path).map_err(reading)? {
                todo.push(entry.map_err(reading)?.path());
            }
        } else {
            let mark = [
                file.size() as i64,
                file.mtime(),
                file.mtime_nsec(),
                file.ctime(),
                file.ctime_nsec(),
                file.ino() as i64,
            ];
            marks.insert(path, mark);
        }
    }
    Ok(marks)
}

//! The Chrome that a Bazel action on Linux has as inputs, and the environment it
//! draws in: the libraries the action has, a fontconfig file whose one font
//! folder has the last resort font, so that no picture depends on the fonts of
//! the machine, and a temporary folder of its own.

use super::Start;
use std::path::Path;

/// The folder the temporary folder is made in. Chrome puts a socket in its
/// temporary folder, whose path Linux limits to 107 bytes, which the folder of
/// an action is too long for.
const TEMPORARY_ROOT: &str = "/tmp";

/// The fontconfig file: the folder <fonts> alone, so Chrome finds no font of
/// the machine, and no hinting. Linux rounds each hinted glyph to whole pixels, which moves
/// the lines of a text, where macOS, which draws the apps' pictures of the
/// boards that stay there, does not hint.
fn fontconfig(fonts: &Path, cache: &Path) -> String {
    let edits = r#"<edit name="hinting" mode="assign"><bool>false</bool></edit><edit name="hintstyle" mode="assign"><const>hintnone</const></edit>"#;
    format!(
        r#"<?xml version="1.0"?>
<fontconfig>
  <dir>{}</dir>
  <cachedir>{}</cachedir>
  <match target="pattern">{edits}</match>
  <match target="font">{edits}</match>
</fontconfig>
"#,
        fonts.display(),
        cache.display()
    )
}

/// The given Chrome with its environment. Its temporary folder is deleted when
/// this drops, after a drawing that failed as after one that did not.
pub(crate) struct Given {
    start: Start,
    _temporary: tempfile::TempDir,
}

impl Given {
    /// The Chrome at <executable>, which loads the libraries in <libraries>
    /// and finds one font beside those of its pages, the file <font>.
    pub(crate) fn new(executable: &Path, libraries: &Path, font: &Path) -> Result<Self, String> {
        Self::in_folder(Path::new(TEMPORARY_ROOT), executable, libraries, font)
    }

    /// `new` with its temporary folder made in <root>.
    fn in_folder(
        root: &Path,
        executable: &Path,
        libraries: &Path,
        font: &Path,
    ) -> Result<Self, String> {
        let temporary = tempfile::Builder::new()
            .prefix("shots-")
            .tempdir_in(root)
            .map_err(|e| format!("cannot make a folder in {}: {e}", root.display()))?;
        let folder = temporary.path();
        // A folder of its own, so that fontconfig finds this font alone.
        let font_folder = folder.join("fonts");
        std::fs::create_dir(&font_folder)
            .map_err(|e| format!("cannot make {}: {e}", font_folder.display()))?;
        std::fs::copy(font, font_folder.join("last-resort.ttf"))
            .map_err(|e| format!("cannot copy {}: {e}", font.display()))?;
        let fonts = folder.join("fonts.conf");
        let config = fontconfig(&font_folder, &folder.join("fontconfig"));
        std::fs::write(&fonts, config)
            .map_err(|e| format!("cannot write {}: {e}", fonts.display()))?;
        // Chrome gets these as text, and runs in the program's folder, so each
        // path is absolute.
        let text = |path: &Path| {
            let path = std::path::absolute(path)
                .map_err(|e| format!("cannot find {}: {e}", path.display()))?;
            path.into_os_string()
                .into_string()
                .map_err(|path| format!("{} is not UTF-8", path.display()))
        };
        let executable = std::path::absolute(executable)
            .map_err(|e| format!("cannot find {}: {e}", executable.display()))?;
        let env = vec![
            ("LD_LIBRARY_PATH", text(libraries)?),
            ("FONTCONFIG_FILE", text(&fonts)?),
            // Chrome keeps its certificate store and caches under HOME.
            ("HOME", text(folder)?),
            ("TMPDIR", text(folder)?),
        ];
        Ok(Self {
            start: Start {
                executable,
                env,
                temporary: folder.to_path_buf(),
            },
            _temporary: temporary,
        })
    }

    pub(super) fn start(&self) -> Start {
        self.start.clone()
    }
}

/// The Chrome that the test's target has as data (bazel/chrome_test.bzl), for
/// every browser the tests start; none where the target gives none, as on a
/// Mac, where they download the pinned build. Its folder is in the one that the
/// target's script deletes, since a `static` never drops.
#[cfg(test)]
pub(super) fn of_the_test() -> Option<&'static Given> {
    static GIVEN: std::sync::LazyLock<Option<Given>> = std::sync::LazyLock::new(|| {
        let executable = std::env::var_os("SHOTS_TEST_CHROME")?;
        let value = |name: &str| {
            std::path::PathBuf::from(std::env::var_os(name).expect("the test's script sets it"))
        };
        Some(
            Given::in_folder(
                &value("SHOTS_TEST_TEMPORARY"),
                Path::new(&executable),
                &value("SHOTS_TEST_CHROME_LIBRARIES"),
                &value("SHOTS_TEST_LAST_RESORT_FONT"),
            )
            .expect("the test's Chrome is set up"),
        )
    });
    GIVEN.as_ref()
}

#[cfg(test)]
#[path = "given_tests.rs"]
mod tests;

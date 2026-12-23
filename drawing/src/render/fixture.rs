//! A served design tree for the tests that load boards in Chrome: the newest
//! runtime copy, a one-component design system, and the boards a test gives.
//! The crate `shots` takes the parts its tests use with the `fixtures`
//! feature.

use crate::design::DesignSystem;
use crate::render::chrome::{self, Chrome};
use crate::render::serve::{self, Server, Tree};
#[cfg(test)]
use crate::settings::Settings;
use std::path::{Path, PathBuf};

/// The head of the fixture's boards. It links Roboto: a drawing on Linux has no
/// font of the machine, so a page that loads none draws placeholder glyphs. A
/// form control takes no font from its page, so it names Roboto too.
pub(crate) const HEAD: &str = r#"<!doctype html><html><head><meta charset="utf-8">
<link rel="stylesheet" href="https://fonts.googleapis.com/css2?family=Roboto">
<style>html,button,input,select,textarea{font-family:Roboto}</style>
<script src="./support.js"></script>
<link rel="stylesheet" href="ds/demo/tokens.css">
<link rel="stylesheet" href="ds/demo/components/bundle.css">
<script src="ds/demo/components/bundle.js"></script></head><body>"#;

/// The lines that mark the fixtures' slots, glyphs, windows and Android
/// preview pages.
#[cfg(test)]
pub(crate) const MARKER_LINES: &str = "\
shots-slot .demo-slot
shots-glyph svg.demo-glyph
shots-window mac .demo-window, .demo-sheet
shots-body-class android demo-preview-android
";

/// The settings of `MARKER_LINES`.
#[cfg(test)]
pub(crate) fn marked() -> Settings {
    Settings::parse(MARKER_LINES).unwrap()
}

pub fn write(root: &Path, path: &str, text: &str) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// The design system the fixture's boards load: `Demo.Box`; `Demo.Card`,
/// which draws a heading, a `Demo.Box` with props of its own and its
/// children; `Demo.Frame`, which draws its children copied with a `place`
/// prop added; `Demo.Nothing`, which draws nothing; `Demo.Word`, which
/// returns its `value` as a bare string; and `Demo.Back`, whose button's
/// accessible name is "Back to " and its `to`.
pub(crate) fn design() -> DesignSystem {
    DesignSystem {
        namespace: "demo".to_string(),
        tokens_css: ":root{--text-primary:#fff}".to_string(),
        bundle_css: String::new(),
        bundle_js: "window.Demo={Box:function(){return React.createElement('div',{id:'inner'},'hello')},\
Card:function(p){return React.createElement('section',null,React.createElement('h3',null,'Card title'),React.createElement(window.Demo.Box,{kind:'inner'}),p.children)},\
Frame:function(p){return React.createElement('div',null,React.Children.map(p.children,function(c){return React.cloneElement(c,{place:'mid'})}))},\
Nothing:function(){return null},\
Word:function(p){return p.value},\
Back:function(p){return React.createElement('button',{'aria-label':'Back to '+p.to})}};"
            .to_string(),
        fonts: None,
    }
}

/// A tree holding each of `boards` (name, the page after the shared head).
pub fn tree(boards: &[(&str, &str)]) -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    for (name, page) in boards {
        write(
            root.path(),
            &format!("design/mocks/{name}.dc.html"),
            &format!("{HEAD}{page}</body></html>"),
        );
    }
    root
}

/// The tests' cache folder, in the test's temporary folder, with the pinned
/// Chrome in place, so that no test downloads it: builds gives the checker a
/// cache on its build volume, which a test does not have.
pub fn cache() -> PathBuf {
    let cache = PathBuf::from(std::env::var_os("TEST_TMPDIR").expect("Bazel sets TEST_TMPDIR"))
        .join("builds-shots");
    // The test's data (bazel/build_gen_config.py): a file of the unpacked
    // archive of MODULE.bazel's chrome_mac_arm64, by its path in the
    // runfiles. On Linux the test's script names a file in a folder it makes
    // with a launcher of the given Chrome (bazel/chrome_test.bzl).
    let about = PathBuf::from(std::env::var_os("TEST_SRCDIR").expect("Bazel sets TEST_SRCDIR"))
        .join(std::env::var_os("SHOTS_TEST_CHROME").expect("the test target names its Chrome"));
    let archive = about
        .parent()
        .and_then(Path::parent)
        .expect("the file is in the archive's folder");
    crate::render::chrome::place(archive, &cache);
    cache
}

/// The build volume the tests keep the Chrome slots in, so that the tests and
/// the builds runs on the host share them: the volume BUILDS_ROOT names, else
/// the default one.
pub fn volume() -> PathBuf {
    std::env::var_os("BUILDS_ROOT").map_or_else(|| PathBuf::from("/Volumes/Builds"), PathBuf::from)
}

/// Copies the folder <from> to <to>. Not `fs::copy`, which keeps the source's
/// permissions: a test changes its copy, and Bazel's files are read-only.
pub fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            std::fs::write(target, std::fs::read(entry.path()).unwrap()).unwrap();
        }
    }
}

/// The folders the tests start Chrome with.
pub fn folders() -> boards::Folders {
    boards::Folders {
        cache: cache(),
        fonts: None,
        volume: volume(),
    }
}

/// Runs `work` with the tree of `root` and the fixture's design system
/// served, and the tests' shared browser at a device scale of 1.
pub async fn with_browser<T>(root: &Path, work: impl AsyncFnOnce(&Server, &Chrome) -> T) -> T {
    with_browser_at(root, 1.0, work).await
}

/// `with_browser` with a browser at a device scale of <scale>.
pub async fn with_browser_at<T>(
    root: &Path,
    scale: f64,
    work: impl AsyncFnOnce(&Server, &Chrome) -> T,
) -> T {
    with_design_at(root, &design(), scale, work).await
}

#[cfg(test)]
/// `with_browser` with <design> in place of the fixture's.
pub(crate) async fn with_design<T>(
    root: &Path,
    design: &DesignSystem,
    work: impl AsyncFnOnce(&Server, &Chrome) -> T,
) -> T {
    with_design_at(root, design, 1.0, work).await
}

/// `with_design` with a browser at a device scale of <scale>.
pub(crate) async fn with_design_at<T>(
    root: &Path,
    design: &DesignSystem,
    scale: f64,
    work: impl AsyncFnOnce(&Server, &Chrome) -> T,
) -> T {
    let tree = Tree {
        root,
        design,
        runtime: boards::runtime::newest().text,
    };
    let chrome = chrome::shared::chrome(folders(), scale).await;
    serve::with_server(tree, async |server| work(server, chrome).await)
        .await
        .unwrap()
}

#[cfg(test)]
/// Serves <html> at every path on 127.0.0.1 from threads of the test, and
/// returns the page's URL.
pub(crate) fn serve_page(html: &'static str) -> String {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            std::thread::spawn(move || {
                let mut request = [0u8; 4096];
                if stream.read(&mut request).is_ok() {
                    let _ = stream.write_all(
                        format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{html}",
                            html.len()
                        )
                        .as_bytes(),
                    );
                }
            });
        }
    });
    url
}

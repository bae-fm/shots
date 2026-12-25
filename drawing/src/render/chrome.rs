//! The pinned Chrome for Testing build the boards render in.

pub(crate) mod given;
mod process_end;

use crate::render::chrome::process_end::Running;
use crate::render::slots::{Slot, Slots};
use chromiumoxide::Page;
use chromiumoxide::browser::{Browser, BrowserConfig};
use chromiumoxide::cdp::browser_protocol::browser::BrowserContextId;
use chromiumoxide::cdp::browser_protocol::dom::ResolveNodeParams;
use chromiumoxide::cdp::browser_protocol::page::{
    AddScriptToEvaluateOnNewDocumentParams, GetLayoutMetricsReturns,
};
use chromiumoxide::cdp::browser_protocol::target::{
    CreateBrowserContextParams, CreateTargetParams,
};
use chromiumoxide::cdp::js_protocol::runtime::{CallArgument, CallFunctionOnParams, RemoteObject};
use chromiumoxide::error::CdpError;
use chromiumoxide::js::{Evaluation, EvaluationResult};
use chromiumoxide::page::ScreenshotParams;
use chromiumoxide::types::{Command, CommandResponse};
use futures::StreamExt;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Real time one board or preview may take to draw on its page.
pub const DRAW_DEADLINE: Duration = Duration::from_secs(120);
/// Real time Chrome gets to close a page, to answer a question about a page
/// whose draw ran out of time, and to close.
const CLOSE_DEADLINE: Duration = Duration::from_secs(10);

/// The Chrome for Testing build every board hash names.
pub const PINNED: &str = "157.0.8103.78";

/// A platform Chrome for Testing is published for.
#[derive(Debug, PartialEq, Eq)]
struct Platform {
    /// The platform's name in the download URL and the archive.
    word: &'static str,
    /// The browser's executable inside the unpacked archive.
    executable: &'static str,
    /// The sha256 of the pinned version's archive.
    sha256: &'static str,
}

impl Platform {
    fn of(os: &str, arch: &str) -> Option<Self> {
        match (os, arch) {
            ("macos", "aarch64") => Some(Self {
                word: "mac-arm64",
                sha256: "bf3b49d0fe62a62397e98641aa736ef813c46014f03ec13d4913442e6966c7fc",
                executable: "chrome-mac-arm64/Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing",
            }),
            ("macos", "x86_64") => Some(Self {
                word: "mac-x64",
                sha256: "8f9590a4e011ba4ea135f50c711f8bf2c7f32b1fac20de68d1b85f010f095ab3",
                executable: "chrome-mac-x64/Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing",
            }),
            ("linux", "x86_64") => Some(Self {
                word: "linux64",
                executable: "chrome-linux64/chrome",
                sha256: "9223832977a13db3646201b1341c1f9cf08afa3ceae92540116d7b0c062364fb",
            }),
            _ => None,
        }
    }

    fn url(&self, version: &str) -> String {
        format!(
            "https://storage.googleapis.com/chrome-for-testing-public/{version}/{0}/chrome-{0}.zip",
            self.word
        )
    }

    /// The folder `version` unpacks into under the cache.
    fn folder(&self, cache: &Path, version: &str) -> PathBuf {
        cache.join(format!("{version}-{}", self.word))
    }
}

/// The host's platform, and the folder of its pinned build: in `chrome` in the
/// program's cache folder <cache>.
fn pinned(cache: &Path) -> Result<(Platform, PathBuf), ChromeError> {
    let platform = Platform::of(std::env::consts::OS, std::env::consts::ARCH).ok_or_else(|| {
        ChromeError::Fetch(format!(
            "no Chrome for Testing for {} {}",
            std::env::consts::OS,
            std::env::consts::ARCH
        ))
    })?;
    let folder = platform.folder(&cache.join("chrome"), PINNED);
    Ok((platform, folder))
}

/// The pinned browser, downloaded and unpacked into the cache when it is not
/// there. Each run unpacks in a folder of its own and renames
/// it into place, so the folder is whole or absent; of two runs that fetch at
/// once, the one that renames second finds the build there and uses it.
fn installed(cache: &Path) -> Result<Start, ChromeError> {
    let (platform, folder) = pinned(cache)?;
    let cache = folder.parent().expect("the folder is in `chrome`");
    let fetch = |e: std::io::Error| ChromeError::Fetch(e.to_string());
    std::fs::create_dir_all(cache).map_err(fetch)?;
    let executable = folder.join(platform.executable);
    if executable.is_file() {
        return Ok(Start::of(executable));
    }
    let work = tempfile::tempdir_in(cache).map_err(fetch)?;
    let archive = work.path().join("chrome.zip");
    let unpacked = work.path().join("unpacked");
    let (archive_arg, unpacked_arg) = (archive.to_string_lossy(), unpacked.to_string_lossy());
    run(
        "download Chrome for Testing",
        cache,
        "curl",
        &[
            "--fail",
            "--silent",
            "--show-error",
            "--location",
            "--output",
            &archive_arg,
            &platform.url(PINNED),
        ],
    )?;
    verify(&archive, platform.sha256)?;
    run(
        "unpack Chrome for Testing",
        cache,
        "unzip",
        &["-q", &archive_arg, "-d", &unpacked_arg],
    )?;
    match std::fs::rename(&unpacked, &folder) {
        Ok(()) => Ok(Start::of(executable)),
        Err(_) if executable.is_file() => Ok(Start::of(executable)),
        Err(e) => Err(fetch(e)),
    }
}

/// Links the unpacked pinned archive at <archive> to where `installed` looks
/// for it in the cache folder <cache>.
#[cfg(any(test, feature = "fixtures"))]
pub(crate) fn place(archive: &Path, cache: &Path) {
    let (platform, folder) = pinned(cache).expect("Chrome for Testing is published for the host");
    let executable = archive.join(platform.executable);
    assert!(executable.is_file(), "no {}", executable.display());
    std::fs::create_dir_all(folder.parent().expect("the folder is in `chrome`"))
        .expect("the cache folder is writable");
    match std::os::unix::fs::symlink(archive, &folder) {
        Ok(()) => {}
        // Another test of the process, or of one it started, linked it.
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(e) => panic!("cannot link the pinned Chrome into the cache: {e}"),
    }
}

/// Runs <program> with <args> in <cwd>, failing with <step> named.
fn run(step: &str, cwd: &Path, program: &str, args: &[&str]) -> Result<(), ChromeError> {
    crate::log::note(step);
    let status = std::process::Command::new(program)
        .args(args)
        .current_dir(cwd)
        .status()
        .map_err(|e| ChromeError::Fetch(format!("cannot start {step}: {e}")))?;
    if status.success() {
        return Ok(());
    }
    Err(ChromeError::Fetch(format!("{step} failed: {status}")))
}

/// Fails unless the file at `archive` hashes to `expected`.
fn verify(archive: &Path, expected: &str) -> Result<(), ChromeError> {
    let fetch = |e: std::io::Error| ChromeError::Fetch(format!("{}: {e}", archive.display()));
    let mut hasher = Sha256::new();
    std::io::copy(
        &mut std::fs::File::open(archive).map_err(fetch)?,
        &mut hasher,
    )
    .map_err(fetch)?;
    let actual: String = crate::hex::hex(&hasher.finalize());
    if actual == expected {
        return Ok(());
    }
    Err(ChromeError::Checksum {
        expected: expected.to_string(),
        actual,
    })
}

#[derive(Debug, thiserror::Error)]
pub enum ChromeError {
    #[error(
        "the downloaded Chrome for Testing archive hashes to {actual} but the pinned build is \
{expected}"
    )]
    Checksum { expected: String, actual: String },
    #[error("cannot fetch Chrome for Testing: {0}")]
    Fetch(String),
    #[error(
        "Chrome reports {actual}, not the pinned {expected}; board hashes name the pinned build"
    )]
    Version { expected: String, actual: String },
    #[error("cannot start Chrome: {0}")]
    Launch(String),
    /// Chrome ran and printed no debugging address in its deadline.
    #[error("cannot start Chrome: {0}")]
    NoAddress(String),
    #[error("Chrome did not answer Browser.getVersion in {} seconds", .0.as_secs_f64())]
    VersionTimeout(Duration),
    #[error("Chrome cleanup failed: {0}")]
    Cleanup(std::io::Error),
    #[error("Chrome failed: {0}")]
    Protocol(String),
}

/// A CDP command that failed, named by its method. chromiumoxide's own
/// timeout says only "Request timed out."
#[derive(Debug, thiserror::Error)]
#[error("{method}: {source}")]
pub struct CommandError {
    method: String,
    source: CdpError,
}

/// What counts the pages that a browser draws at once, so that the pages
/// drawing on a host use no more cores than the host gives them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pages {
    /// The worker that runs the browser's program as a Bazel action. The
    /// action draws one page at a time and asks the worker for that page's
    /// cores (rules.bzl, `_DRAWING_CORES`), so its page takes no slot of the
    /// host: a page that waited for one would keep the worker's cores idle.
    OfAction,
    /// The host's slots (slots.rs), for a program that draws outside any
    /// action, whose cores no worker counts.
    OfHost,
}

impl Pages {
    /// The slots that each page of a browser takes one of, which are in the
    /// build volume <volume>; none for an action's browser.
    fn slots(self, volume: &Path) -> Result<Option<Slots>, String> {
        match self {
            Pages::OfAction => Ok(None),
            Pages::OfHost => Slots::of_host(volume).map(Some),
        }
    }
}

/// The build of Chrome a run draws in.
#[derive(Clone, Copy)]
pub enum ChromeBuild<'a> {
    /// The pinned build, which the run downloads into the cache folder of
    /// <folders> and starts on this machine, whose fonts its pages can draw
    /// with. <pages> says what counts the pages it opens: the host's slots are
    /// in the build volume <folders> name.
    Downloaded {
        folders: &'a boards::Folders,
        pages: Pages,
    },
    /// The pinned build that a Bazel action has as inputs, which draws with no
    /// font of the machine. Its pages are the action's (`Pages::OfAction`).
    Given(&'a given::Given),
    /// The browser that the tests of one binary share at each device scale
    /// (`shared`), with the Chrome in the cache folder of these folders.
    #[cfg(any(test, feature = "fixtures"))]
    Shared(&'a boards::Folders),
}

/// How a browser starts: its executable, what its environment adds to the
/// program's, and the folder its profile goes in.
#[derive(Clone, Debug)]
struct Start {
    executable: PathBuf,
    env: Vec<(&'static str, String)>,
    temporary: PathBuf,
}

impl Start {
    /// The browser at <executable>, started as this program was.
    fn of(executable: PathBuf) -> Self {
        Self {
            executable,
            env: Vec::new(),
            temporary: std::env::temp_dir(),
        }
    }
}

pub struct Chrome {
    browser: Browser,
    /// The device scale of the browser's window, in pixels per point.
    scale: f64,
    /// The host's slots, one of which each open page holds; none for the
    /// browser of an action (`Pages::OfAction`).
    slots: Option<Slots>,
    /// Where a shared browser takes the contexts of its tests' dropped pages.
    #[cfg(any(test, feature = "fixtures"))]
    closing: Option<tokio::sync::mpsc::UnboundedSender<BrowserContextId>>,
}

/// The script that adds the style <rules> to each page as it is created.
fn style_script(rules: &str) -> String {
    let rules = serde_json::to_string(rules).expect("a string serializes");
    format!(
        "(() => {{ const style = document.createElement('style'); style.textContent = {rules}; \
         const put = () => {{ if (!document.documentElement) return false; \
         document.documentElement.prepend(style); return true; }}; \
         if (!put()) {{ new MutationObserver((_, watching) => {{ \
         if (put()) watching.disconnect(); }}).observe(document, {{ childList: true }}); }} }})();"
    )
}

/// A page, the slot it holds on the host, if its browser takes them (given back
/// when the page is dropped or closed), and the CDP command it waits on. Each command a page runs goes
/// through a method here, which names the command in its error and notes it as
/// the one in flight, so a page whose draw runs out of time says what Chrome
/// had not answered.
pub struct DrawPage {
    page: Page,
    _slot: Option<Slot>,
    in_flight: std::sync::Mutex<Option<String>>,
    /// The browser context the page is the only page of.
    context: BrowserContextId,
    /// Set once the page is given the script that watches how far its draw
    /// got (`watch`).
    watched: std::sync::atomic::AtomicBool,
    /// Disposes `context` on drop, for a test's page in a shared browser.
    #[cfg(any(test, feature = "fixtures"))]
    dispose: Option<shared::Dispose>,
}

impl std::ops::Deref for DrawPage {
    type Target = Page;

    fn deref(&self) -> &Page {
        &self.page
    }
}

impl DrawPage {
    /// Awaits <command>, a CDP command of <method>, with <method> noted as in
    /// flight until Chrome answers. A command that the page's deadline cancels
    /// stays noted, which is how the deadline's error names it.
    async fn tracked<T>(
        &self,
        method: &str,
        command: impl Future<Output = Result<T, CdpError>>,
    ) -> Result<T, CommandError> {
        *self
            .in_flight
            .lock()
            .expect("the note of a command does not panic") = Some(method.to_string());
        let answer = command.await;
        *self
            .in_flight
            .lock()
            .expect("the note of a command does not panic") = None;
        answer.map_err(|source| CommandError {
            method: method.to_string(),
            source,
        })
    }

    /// Gives each document the page loads <script>, which keeps how far the
    /// draw got in `window.__buildsShots.state`. A page that then runs out of
    /// time says that state, or why it cannot read it.
    pub(crate) async fn watch(&self, script: String) -> Result<(), CommandError> {
        self.watched
            .store(true, std::sync::atomic::Ordering::Relaxed);
        self.run(AddScriptToEvaluateOnNewDocumentParams::new(script))
            .await
            .map(|_| ())
    }

    /// Gives each document the page loads the style <rules>, ahead of the
    /// document's own styles.
    pub(crate) async fn add_style(&self, rules: &str) -> Result<(), CommandError> {
        self.run(AddScriptToEvaluateOnNewDocumentParams::new(style_script(
            rules,
        )))
        .await
        .map(|_| ())
    }

    /// The method of the command Chrome has not answered, if one waits.
    fn waiting_on(&self) -> Option<String> {
        self.in_flight
            .lock()
            .expect("the note of a command does not panic")
            .clone()
    }

    /// Runs a CDP command.
    pub async fn run<T: Command>(
        &self,
        command: T,
    ) -> Result<CommandResponse<T::Response>, CommandError> {
        let method = command.identifier().to_string();
        self.tracked(&method, self.page.execute(command)).await
    }

    /// Calls <function> on the node that <node> names, with <arguments>, and
    /// gives what it returns, by value. None when Chrome resolves no object
    /// for the node; an error that says why when a command fails or the
    /// function throws.
    pub(crate) async fn call_on(
        &self,
        node: ResolveNodeParams,
        function: &str,
        arguments: Vec<CallArgument>,
    ) -> Result<Option<RemoteObject>, String> {
        let resolved = self.run(node).await.map_err(|e| e.to_string())?;
        let Some(object_id) = resolved.result.object.object_id else {
            return Ok(None);
        };
        let mut call = CallFunctionOnParams::new(function);
        call.object_id = Some(object_id);
        call.arguments = Some(arguments);
        call.return_by_value = Some(true);
        let called = self.run(call).await.map_err(|e| e.to_string())?.result;
        if let Some(thrown) = called.exception_details {
            let detail = thrown
                .exception
                .and_then(|e| e.description)
                .unwrap_or_default();
            return Err(format!("the function threw: {} {detail}", thrown.text));
        }
        Ok(Some(called.result))
    }

    /// Evaluates <evaluation> in the page. The command's name holds the start
    /// of its script, since a page runs many.
    pub(crate) async fn evaluate(
        &self,
        evaluation: impl Into<Evaluation>,
    ) -> Result<EvaluationResult, CommandError> {
        let evaluation = evaluation.into();
        let script = match &evaluation {
            Evaluation::Expression(params) => &params.expression,
            Evaluation::Function(params) => &params.function_declaration,
        };
        let start: String = one_line(script).chars().take(60).collect();
        let method = format!("Runtime.evaluate `{start}`");
        self.tracked(&method, self.page.evaluate(evaluation)).await
    }

    /// Takes the picture <params> name.
    pub(crate) async fn screenshot(
        &self,
        params: impl Into<ScreenshotParams>,
    ) -> Result<Vec<u8>, CommandError> {
        self.tracked("Page.captureScreenshot", self.page.screenshot(params))
            .await
    }

    /// Navigates to <url> and waits for the page to load.
    pub(crate) async fn goto(&self, url: &str) -> Result<(), CommandError> {
        self.tracked("Page.navigate", async {
            self.page.goto(url).await.map(|_| ())
        })
        .await
    }

    /// The page's layout metrics.
    pub(crate) async fn layout_metrics(&self) -> Result<GetLayoutMetricsReturns, CommandError> {
        self.tracked("Page.getLayoutMetrics", self.page.layout_metrics())
            .await
    }

    /// Closes the page and its browser context, noting each that fails, then
    /// gives the slot back. <what> is the board or preview it drew.
    async fn close(self, browser: &Browser, what: &str, close_deadline: Duration) {
        note_unless_done_within(
            close_deadline,
            &format!("closing the page of {what}"),
            self.page.close(),
        )
        .await;
        note_unless_done_within(
            close_deadline,
            &format!("closing the browser context of {what}"),
            browser.dispose_browser_context(self.context),
        )
        .await;
    }
}

impl Chrome {
    /// The device scale of the browser's window, in pixels per point.
    pub fn scale(&self) -> f64 {
        self.scale
    }

    /// The slot that a page drawing <what> holds: one of the host's, taken
    /// once one is free, for a browser that takes them.
    async fn take_slot(&self, what: &str) -> Result<Option<Slot>, String> {
        match &self.slots {
            Some(slots) => slots.take(what).await.map(Some),
            None => Ok(None),
        }
    }

    /// A new page for a test, opened once the host has a free slot for it.
    #[cfg(any(test, feature = "fixtures"))]
    pub async fn new_page(&self) -> Result<DrawPage, String> {
        let slot = self.take_slot("a page").await?;
        let mut page = self.open_page(slot).await.map_err(|e| e.to_string())?;
        page.dispose = self
            .closing
            .clone()
            .map(|to| shared::Dispose::of(to, page.context.clone()));
        Ok(page)
    }

    /// Opens a page in a browser context of its own. Pages of one browser
    /// context share renderer processes, and with several drawing at once the
    /// script that redraws a board (board.rs, `REDRAW`) can wait on
    /// `requestAnimationFrame` past the draw deadline. Turning off Chrome's
    /// background throttling and bringing the page to the front did not stop
    /// that; a context for each page does.
    async fn open_page(&self, slot: Option<Slot>) -> Result<DrawPage, ChromeError> {
        let context = self
            .browser
            .create_browser_context(CreateBrowserContextParams::default())
            .await
            .map_err(|e| ChromeError::Protocol(format!("opening a browser context: {e}")))?;
        let mut target = CreateTargetParams::new("about:blank");
        target.browser_context_id = Some(context.clone());
        match self.browser.new_page(target).await {
            Ok(page) => Ok(DrawPage {
                page,
                _slot: slot,
                in_flight: std::sync::Mutex::new(None),
                context,
                watched: std::sync::atomic::AtomicBool::new(false),
                #[cfg(any(test, feature = "fixtures"))]
                dispose: None,
            }),
            Err(e) => {
                note_unless_done(
                    "disposing the browser context of a page that did not open",
                    self.browser.dispose_browser_context(context),
                )
                .await;
                Err(ChromeError::Protocol(format!("opening a page: {e}")))
            }
        }
    }

    /// Runs <work> on a new page and closes the page after it, whatever
    /// <work> returns; a page that fails to close is noted. Every error names
    /// <what>, the board or preview being drawn. Chrome gets `DRAW_DEADLINE`
    /// to open the page and finish <work>, counted from when the page has its
    /// slot, if the browser takes them: waiting for the slot is not drawing.
    pub async fn with_page<T>(
        &self,
        what: &str,
        work: impl AsyncFnOnce(&DrawPage) -> Result<T, String>,
    ) -> Result<T, String> {
        self.with_page_within(what, DRAW_DEADLINE, work).await
    }

    pub async fn with_page_within<T>(
        &self,
        what: &str,
        deadline: Duration,
        work: impl AsyncFnOnce(&DrawPage) -> Result<T, String>,
    ) -> Result<T, String> {
        self.with_page_closing_within(what, deadline, CLOSE_DEADLINE, work)
            .await
    }

    /// `with_page_within`, where Chrome gets <close_deadline> in place of
    /// `CLOSE_DEADLINE` for each answer about a page that ran out of time and
    /// for each step of closing it.
    pub(crate) async fn with_page_closing_within<T>(
        &self,
        what: &str,
        deadline: Duration,
        close_deadline: Duration,
        work: impl AsyncFnOnce(&DrawPage) -> Result<T, String>,
    ) -> Result<T, String> {
        let slot = self
            .take_slot(what)
            .await
            .map_err(|e| format!("{what}: {e}"))?;
        let end = tokio::time::Instant::now() + deadline;
        let late = |doing: &str, last: String| {
            format!(
                "{what}: Chrome did not finish within {} seconds, while {doing}{last}",
                deadline.as_secs()
            )
        };
        let page = tokio::time::timeout_at(end, self.open_page(slot))
            .await
            .map_err(|_| late("opening its page", String::new()))?
            .map_err(|e| format!("{what}: {e}"))?;
        let out = match tokio::time::timeout_at(end, work(&page)).await {
            Ok(out) => out.map_err(|e| format!("{what}: {e}")),
            Err(_) => Err(late("drawing it", last_said(&page, close_deadline).await)),
        };
        page.close(&self.browser, what, close_deadline).await;
        out
    }
}

/// Runs <step> for at most `CLOSE_DEADLINE`, and notes that <doing> failed,
/// with the error, or took too long.
async fn note_unless_done<T, E: std::fmt::Display>(
    doing: &str,
    step: impl Future<Output = Result<T, E>>,
) {
    note_unless_done_within(CLOSE_DEADLINE, doing, step).await;
}

/// `note_unless_done` with <deadline> in place of `CLOSE_DEADLINE`.
async fn note_unless_done_within<T, E: std::fmt::Display>(
    deadline: Duration,
    doing: &str,
    step: impl Future<Output = Result<T, E>>,
) {
    match tokio::time::timeout(deadline, step).await {
        Ok(Ok(_)) => {}
        Ok(Err(error)) => crate::log::note(format_args!("{doing} failed: {error}")),
        Err(_) => crate::log::note(format_args!(
            "{doing} took over {} seconds",
            deadline.as_secs_f64()
        )),
    }
}

/// What <page> still answers after its draw ran out of time: its address and,
/// for a page that was given the watch script (`DrawPage::watch`), how far
/// the draw got, or the error of each question that failed, or that Chrome
/// answered none within <close_deadline>; with the command it had not
/// answered, if one.
async fn last_said(page: &DrawPage, close_deadline: Duration) -> String {
    // Read before the questions below, which each note themselves as in flight.
    let waiting = match page.waiting_on() {
        Some(method) => format!("; Chrome had not answered {method}"),
        None => String::new(),
    };
    let ask = async {
        let url = match page.url().await {
            Ok(Some(url)) => url,
            Ok(None) => "no address".to_string(),
            Err(error) => format!("an address that failed to read ({error})"),
        };
        if !page.watched.load(std::sync::atomic::Ordering::Relaxed) {
            return format!("; the page was at {url}{waiting}");
        }
        let state = match page.evaluate("window.__buildsShots.state").await {
            Ok(result) => match result.into_value::<String>() {
                Ok(state) => format!("reached '{state}'"),
                Err(error) => format!("a state that failed to read ({error})"),
            },
            Err(error) => format!("a state that failed to read ({error})"),
        };
        format!("; the page at {url} had {state}{waiting}")
    };
    match tokio::time::timeout(close_deadline, ask).await {
        Ok(said) => said,
        Err(_) => format!(
            "; Chrome answered no question about the page within {} seconds{waiting}",
            close_deadline.as_secs_f64()
        ),
    }
}

/// How long Chrome has to print the address of its debugging socket. On macOS
/// its main thread waits in its registration with the window server, which
/// took 17 to 43 seconds on a busy build host with or without `ARGS`;
/// chromiumoxide gives up after 20.
const LAUNCH_DEADLINE: Duration = Duration::from_secs(120);

/// How Chrome starts: sRGB colour, no scrollbars, and software rasterization on
/// one thread with no partial raster, checker imaging or LCD text. GPU and
/// multi-threaded rasterization put single pixels of a gradient or an edge a
/// level or more off from one run to the next while the machine is busy.
/// Starting the compositor on one thread or running all its stages before each
/// draw makes screenshots time out. chromiumoxide puts the `--` in front of each
/// argument itself.
const ARGS: [&str; 7] = [
    "force-color-profile=srgb",
    "hide-scrollbars",
    "disable-gpu",
    "num-raster-threads=1",
    "disable-partial-raster",
    "disable-checker-imaging",
    "disable-lcd-text",
];

/// The size of the browser's window, in points. Each page sets its own
/// viewport (`board::prepare`), so the window needs only some size. Without
/// one, headless Chrome sizes its window from its screen of 800x600 pixels,
/// which at more than 2 pixels a point comes out 0x0 points: Chrome then draws
/// no frame, and a page's `requestAnimationFrame` never calls back.
const WINDOW: (u32, u32) = (800, 600);

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Fetches the pinned build into the program's cache folder, in <folders>, when
/// it does not hold it, starts it
/// headless with `ARGS` and a window of `WINDOW`, runs `work` with it and closes
/// it. The browser's events are driven alongside `work` and end with it, so
/// no task outlives the call. The browser's window has a device scale of
/// <scale> pixels per point, as the apps' windows have: Chrome rounds boxes and
/// text lines to device pixels (half points at 2), where a device scale that a
/// page emulates (`Emulation.setDeviceMetricsOverride`) rounds them to whole
/// points. <pages> says what counts the pages it opens: the host's slots are
/// in the build volume <folders> name.
pub async fn with_chrome<T>(
    folders: &boards::Folders,
    pages: Pages,
    scale: f64,
    work: impl AsyncFnOnce(&Chrome) -> T,
) -> Result<T, ChromeError> {
    let slots = pages.slots(&folders.volume).map_err(ChromeError::Launch)?;
    with_chrome_slots(&folders.cache, slots, scale, work).await
}

/// `with_chrome` with the pages it opens taking their slots from <slots>, or
/// none.
pub(crate) async fn with_chrome_slots<T>(
    cache: &Path,
    slots: Option<Slots>,
    scale: f64,
    work: impl AsyncFnOnce(&Chrome) -> T,
) -> Result<T, ChromeError> {
    with_executable(installed(cache)?, LAUNCH_DEADLINE, slots, scale, work).await
}

/// The locale in which `pkill` and `pgrep` match the watchdog's pattern against
/// each process's command line, whatever the caller's locale. A command line
/// can hold any bytes. In a UTF-8 locale macOS's two fail while one is not
/// UTF-8, and in the C locale they compare bytes. Linux's read each byte
/// outside ASCII as `?` in the C locale, where a profile folder whose path has
/// one would match nothing.
#[cfg(target_os = "macos")]
const MATCHING_LOCALE: &str = "C";
#[cfg(target_os = "linux")]
const MATCHING_LOCALE: &str = "C.UTF-8";

/// The watchdog's pattern: an extended regular expression, as `pkill` and
/// `pgrep` read theirs, of a command line with the argument that makes <profile>
/// a browser's profile folder. The expression reads each character of the path
/// as itself. The argument ends at a space or at the line's end, so that a
/// folder whose path only starts with <profile>'s does not match.
fn profile_pattern(profile: &Path) -> String {
    let argument = format!("--user-data-dir={}", profile.display());
    let mut pattern = String::new();
    for character in argument.chars() {
        if r"\^$.[()|*+?{".contains(character) {
            pattern.push('\\');
        }
        pattern.push(character);
    }
    pattern.push_str("( |$)");
    pattern
}

/// Ends every process of one Chrome when the program that started it ends,
/// however it ends. The program's kill (SIGKILL, which no handler sees) leaves
/// the browser and its helpers running, with the program's parent as their
/// parent; the kernel closes the program's end of the watchdog's stdin, and the
/// watchdog then kills each process whose command line names the browser's
/// profile folder (`profile_pattern`), which no other browser shares. Each run
/// that ends the program's own way calls `fire`, which does the same for what
/// the browser left behind.
struct Watchdog {
    pattern: String,
    child: tokio::process::Child,
}

impl Watchdog {
    /// Starts the watchdog of the Chrome that will use the profile folder
    /// <profile>, before Chrome starts, so that a kill while Chrome starts
    /// leaves nothing either.
    fn over(profile: &Path) -> Result<Self, ChromeError> {
        let pattern = profile_pattern(profile);
        let child = tokio::process::Command::new("sh")
            .args([
                "-c",
                "cat >/dev/null; exec pkill -KILL -f -- \"$0\"",
                &pattern,
            ])
            .env("LC_ALL", MATCHING_LOCALE)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .spawn()
            .map_err(|e| ChromeError::Launch(format!("cannot start the Chrome watchdog: {e}")))?;
        Ok(Self { child, pattern })
    }

    /// Sends the kill and waits for each matching process to end, for
    /// <deadline> in all.
    async fn fire(self, deadline: Duration) -> std::io::Result<()> {
        let until = tokio::time::Instant::now() + deadline;
        let running = tokio::time::timeout_at(until, self.signal())
            .await
            .map_err(|_| {
                std::io::Error::new(
                    std::io::ErrorKind::TimedOut,
                    format!(
                        "Chrome watchdog exceeded {} seconds",
                        deadline.as_secs_f64()
                    ),
                )
            })??;
        process_end::all_end(running, until).await
    }

    /// Sends the kill and returns the matching processes that have not ended.
    /// A process that got the signal ends only once the kernel next runs it.
    /// A process that the signal failed for runs on, and pkill's status does
    /// not name it.
    async fn signal(mut self) -> std::io::Result<Vec<Running>> {
        drop(self.child.stdin.take());
        let status = self.child.wait().await?;
        if !matches!(status.code(), Some(0 | 1)) {
            return Err(std::io::Error::other(format!("pkill failed: {status}")));
        }
        let check = tokio::process::Command::new("pgrep")
            .args(["-f", "--", &self.pattern])
            .env("LC_ALL", MATCHING_LOCALE)
            .kill_on_drop(true)
            .output()
            .await?;
        match check.status.code() {
            Some(0 | 1) => Running::listed(&check.stdout),
            _ => Err(std::io::Error::other(format!(
                "pgrep failed: {}",
                check.status
            ))),
        }
    }
}

/// Chrome has connected to its local socket. This first request needs no page.
const VERSION_DEADLINE: Duration = Duration::from_secs(10);

async fn verify_version(
    deadline: Duration,
    reply: impl Future<Output = Result<String, ChromeError>>,
) -> Result<(), ChromeError> {
    let product = tokio::time::timeout(deadline, reply)
        .await
        .map_err(|_| ChromeError::VersionTimeout(deadline))??;
    if product
        .rsplit_once('/')
        .is_some_and(|(_, version)| version == PINNED)
    {
        Ok(())
    } else {
        Err(ChromeError::Version {
            expected: PINNED.to_string(),
            actual: product,
        })
    }
}

/// Chrome with its event stream, watchdog and profile.
struct Launched {
    browser: Browser,
    events: chromiumoxide::handler::Handler,
    watchdog: Watchdog,
    profile: tempfile::TempDir,
}

/// Launches the browser that <start> names at a device scale of <scale>, which
/// has <launch_deadline> to print its debugging address.
async fn launch(
    start: Start,
    launch_deadline: Duration,
    scale: f64,
    check: impl AsyncFnMut(&mut Launched) -> Result<(), ChromeError>,
) -> Result<Launched, ChromeError> {
    let connect = || {
        let start = start.clone();
        async move { connect(&start, launch_deadline, scale).await }
    };
    launch_with(connect, check).await
}

/// Starts a browser with <connect> and runs <check> on it. A browser that
/// printed no debugging address, or did not answer its version in time, gets
/// one fresh browser in its place: on a busy build host one launch can wait
/// out its deadline for the window server while launches beside it and after
/// it start in seconds.
async fn launch_with<Started>(
    mut connect: impl FnMut() -> Started,
    mut check: impl AsyncFnMut(&mut Launched) -> Result<(), ChromeError>,
) -> Result<Launched, ChromeError>
where
    Started: Future<Output = Result<Launched, ChromeError>>,
{
    let mut replaced = false;
    loop {
        let mut chrome = match connect().await {
            Ok(chrome) => chrome,
            Err(error @ ChromeError::NoAddress(_)) if !replaced => {
                crate::log::note(format_args!("{error}. Starting a fresh browser."));
                replaced = true;
                continue;
            }
            Err(error) => return Err(error),
        };
        let Err(error) = check(&mut chrome).await else {
            return Ok(chrome);
        };
        chrome.stop().await.map_err(|cause| {
            ChromeError::Launch(format!("{error}. Could not stop Chrome: {cause}"))
        })?;
        if replaced || !matches!(error, ChromeError::VersionTimeout(_)) {
            return Err(error);
        }
        crate::log::note(format_args!("{error}. Starting a fresh browser."));
        replaced = true;
    }
}

async fn connect(
    start: &Start,
    launch_deadline: Duration,
    scale: f64,
) -> Result<Launched, ChromeError> {
    let profile =
        tempfile::tempdir_in(&start.temporary).map_err(|e| ChromeError::Launch(e.to_string()))?;
    let watchdog = Watchdog::over(profile.path())?;
    let mut config = BrowserConfig::builder()
        .user_data_dir(profile.path())
        .chrome_executable(&start.executable)
        .viewport(None)
        .window_size(WINDOW.0, WINDOW.1)
        .args(ARGS)
        .arg(format!("force-device-scale-factor={scale}"))
        .launch_timeout(launch_deadline)
        .request_timeout(DRAW_DEADLINE);
    for (name, value) in &start.env {
        config = config.env(*name, value);
    }
    let config = config.build().map_err(ChromeError::Launch)?;
    let (browser, events) = Browser::launch(config).await.map_err(|e| {
        let text = e.to_string();
        if matches!(e, chromiumoxide::error::CdpError::LaunchTimeout(_)) {
            ChromeError::NoAddress(format!(
                "Chrome printed no debugging address in {} seconds. On macOS its main thread can stop while it registers as an app with the window server, though launches beside it start in seconds ({text})",
                launch_deadline.as_secs()
            ))
        } else {
            ChromeError::Launch(text)
        }
    })?;
    Ok(Launched {
        browser,
        events,
        watchdog,
        profile,
    })
}

impl Launched {
    /// Reap the browser and end the helpers before a replacement starts.
    async fn stop(mut self) -> std::io::Result<()> {
        let browser = self.browser.kill().await.transpose();
        let helpers = self.watchdog.fire(CLOSE_DEADLINE).await;
        match (browser, helpers) {
            (Err(browser), Err(helpers)) => Err(std::io::Error::other(format!(
                "Chrome failed to stop: {browser}. Helper cleanup failed: {helpers}"
            ))),
            (Err(error), _) | (_, Err(error)) => Err(error),
            (Ok(_), Ok(())) => Ok(()),
        }
    }

    async fn check_version(&mut self) -> Result<(), ChromeError> {
        verify_version(VERSION_DEADLINE, async {
            let protocol = |e| ChromeError::Protocol(format!("Browser.getVersion: {e}"));
            let drive = async {
                while let Some(event) = self.events.next().await {
                    event.map_err(protocol)?;
                }
                Err(ChromeError::Protocol(
                    "Chrome closed before answering Browser.getVersion".into(),
                ))
            };
            tokio::select! {
                version = self.browser.version() => Ok(version.map_err(protocol)?.product),
                closed = drive => closed,
            }
        })
        .await
    }
}

/// Runs <work> with <build> started at a device scale of <scale> and closes it,
/// as `with_chrome` does with the downloaded one. The shared browser stays
/// open for the next test.
pub(crate) async fn with_build<T>(
    build: ChromeBuild<'_>,
    scale: f64,
    work: impl AsyncFnOnce(&Chrome) -> T,
) -> Result<T, ChromeError> {
    match build {
        ChromeBuild::Downloaded { folders, pages } => {
            with_chrome(folders, pages, scale, work).await
        }
        ChromeBuild::Given(given) => {
            with_executable(given.start(), LAUNCH_DEADLINE, None, scale, work).await
        }
        #[cfg(any(test, feature = "fixtures"))]
        ChromeBuild::Shared(folders) => {
            Ok(work(shared::chrome(folders.clone(), scale).await).await)
        }
    }
}

/// `with_chrome_slots` for the browser that <start> names, which has
/// <launch_deadline> to print its debugging address.
async fn with_executable<T>(
    start: Start,
    launch_deadline: Duration,
    slots: Option<Slots>,
    scale: f64,
    work: impl AsyncFnOnce(&Chrome) -> T,
) -> Result<T, ChromeError> {
    let Launched {
        browser,
        mut events,
        watchdog,
        profile: _profile,
    } = launch(start, launch_deadline, scale, Launched::check_version).await?;
    let running = async move {
        let mut chrome = Chrome {
            browser,
            scale,
            slots,
            #[cfg(any(test, feature = "fixtures"))]
            closing: None,
        };
        let out = work(&chrome).await;
        note_unless_done("closing Chrome", chrome.browser.close()).await;
        note_unless_done("waiting for Chrome", chrome.browser.wait()).await;
        watchdog
            .fire(CLOSE_DEADLINE)
            .await
            .map_err(ChromeError::Cleanup)?;
        Ok(out)
    };
    // The events end when the browser closes, which `running` does last; a
    // browser that dies before that fails the work's requests.
    let driven = async {
        while events.next().await.is_some() {}
        std::future::pending::<std::convert::Infallible>().await
    };
    tokio::select! {
        out = running => out,
        never = driven => match never {},
    }
}

#[cfg(any(test, feature = "fixtures"))]
pub mod shared;

#[cfg(test)]
#[path = "chrome_tests.rs"]
mod tests;

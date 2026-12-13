//! The browsers the tests share: one for each device scale, launched by the
//! first test that asks for it and driven by a runtime of its own, since each
//! test has a runtime that ends with it. Each page is in a browser context of
//! its own, so no test reads what another left. A shared browser closes with
//! the test process: its watchdog then ends it.

use super::{
    Chrome, LAUNCH_DEADLINE, Launched, PINNED, Slots, installed, launch, note_unless_done,
};
use chromiumoxide::cdp::browser_protocol::browser::BrowserContextId;
use futures::StreamExt;
use std::collections::BTreeMap;
use std::sync::{Arc, LazyLock, Mutex};
use tokio::sync::OnceCell;
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};

static RUNTIME: LazyLock<tokio::runtime::Runtime> = LazyLock::new(|| {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .expect("the tests' browser runtime starts")
});

type Browsers = BTreeMap<u64, Arc<OnceCell<&'static Chrome>>>;

static BROWSERS: LazyLock<Mutex<Browsers>> = LazyLock::new(Mutex::default);

/// Disposes a page's browser context once the page is dropped, so that a test's
/// page stops drawing in the shared browser when the test ends.
pub(super) struct Dispose {
    to: UnboundedSender<BrowserContextId>,
    context: BrowserContextId,
}

impl Dispose {
    pub(super) fn of(to: UnboundedSender<BrowserContextId>, context: BrowserContextId) -> Self {
        Self { to, context }
    }
}

impl Drop for Dispose {
    fn drop(&mut self) {
        // The receiver is in a task that lasts as long as the process, so a
        // send fails only while the process ends.
        if self.to.send(self.context.clone()).is_err() {
            crate::log::note("a test's page outlived the shared browser");
        }
    }
}

/// The shared browser at a device scale of <scale>, with the Chrome in the
/// cache folder of <folders>.
pub(crate) async fn chrome(folders: boards::Folders, scale: f64) -> &'static Chrome {
    let browser = BROWSERS
        .lock()
        .expect("no test panics while it holds the browsers")
        .entry(scale.to_bits())
        .or_default()
        .clone();
    browser
        .get_or_init(|| async move {
            RUNTIME
                .spawn(start(folders, scale))
                .await
                .expect("the shared browser starts")
        })
        .await
}

async fn start(folders: boards::Folders, scale: f64) -> &'static Chrome {
    let slots = Slots::of_host(&folders.volume).expect("the host has Chrome slots");
    let executable = installed(&folders.cache).expect("the pinned Chrome is installed");
    let Launched {
        browser,
        mut events,
        watchdog,
        profile,
    } = launch(executable, LAUNCH_DEADLINE, scale)
        .await
        .expect("the pinned Chrome starts");
    tokio::spawn(async move { while events.next().await.is_some() {} });
    let version = browser
        .version()
        .await
        .expect("Chrome says its version")
        .product;
    assert!(version.contains(PINNED), "the shared Chrome is {version}");
    // Both stay as long as the process: the watchdog ends Chrome when the
    // process closes its input.
    std::mem::forget((watchdog, profile));
    let (closing, mut closed) = unbounded_channel();
    let chrome: &'static Chrome = Box::leak(Box::new(Chrome {
        browser,
        scale,
        slots,
        version,
        closing: Some(closing),
    }));
    tokio::spawn(async move {
        while let Some(context) = closed.recv().await {
            note_unless_done(
                "closing the browser context of a test's page",
                chrome.browser.dispose_browser_context(context),
            )
            .await;
        }
    });
    chrome
}

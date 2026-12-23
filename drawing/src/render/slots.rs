//! The limit on pages drawing at once on one host outside the Bazel actions
//! that draw. Every program that starts the pinned Chrome outside such an
//! action (`builds shots draws`, `builds web picture`, a test) takes a slot for
//! each page it has open and gives it back when the page closes, so those pages
//! never pass the limit, however many processes draw. A drawing action's page
//! takes none: the action's worker counts its cores (chrome.rs, `Pages`).
//!
//! A slot is an exclusive flock on one of `count` files in a folder on the
//! host. The kernel gives the lock back when the process ends, however it ends,
//! so a process that dies frees its slots. When the slots are full, blocking
//! locks wait on their release and pass each slot that frees to a waiting page.

use std::collections::VecDeque;
use std::fs::{File, OpenOptions, TryLockError};
use std::io;
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::sync::oneshot;

/// The folder of the host's Chrome slot files, in the build volume's root. A
/// name that starts with a dot is one of the volume's own, which `builds
/// status` leaves out.
pub const CHROME_SLOTS_FOLDER: &str = ".chrome-slots";

/// How long a page waits for a slot before it fails: longer than a shots run
/// holds the slots on a loaded host, short enough that a test that holds its
/// slots for good fails the run instead of stalling it.
const WAIT_LIMIT: Duration = Duration::from_secs(10 * 60);

/// The slots a host of <cores> cores offers: half of them, and at least one. A
/// page draws on several threads (the compositor, the renderer and the browser
/// process, besides the one raster thread), so half the cores leaves room for
/// the host's other work.
fn chrome_slots(cores: NonZeroUsize) -> NonZeroUsize {
    NonZeroUsize::new(cores.get() / 2).unwrap_or(NonZeroUsize::MIN)
}

/// The slots one host offers for pages.
#[derive(Clone, Debug)]
pub(crate) struct Slots {
    folder: PathBuf,
    count: usize,
    wait_limit: Duration,
    waits: Arc<Mutex<Waits>>,
    /// Told once each time a page starts waiting, so a test knows it waits.
    #[cfg(test)]
    waiting: Option<std::sync::mpsc::Sender<()>>,
}

/// A page's place among the host's drawing pages, given back on drop.
#[derive(Debug)]
pub(crate) struct Slot {
    _lock: File,
}

type SlotAnswer = Result<Slot, String>;

/// The pages and the blocking lock calls they share. A call on a slot can
/// stay blocked after the last page leaves the queue. The next page reuses
/// that call, so a busy slot does not accumulate threads.
#[derive(Debug)]
struct Waits {
    pages: VecDeque<oneshot::Sender<SlotAnswer>>,
    locking: Vec<bool>,
}

enum Take {
    Ready(Slot),
    Waiting(oneshot::Receiver<SlotAnswer>),
}

impl Slots {
    /// The host's slots in the build volume <volume>: half the host's cores
    /// (`chrome_slots`). Fails when the host does not say how many cores it
    /// has.
    pub(crate) fn of_host(volume: &Path) -> Result<Self, String> {
        let cores = std::thread::available_parallelism()
            .map_err(|e| format!("cannot read the host's core count: {e}"))?;
        Ok(Self::new(
            &volume.join(CHROME_SLOTS_FOLDER),
            chrome_slots(cores),
        ))
    }

    /// <count> slots in <folder>.
    pub(crate) fn new(folder: &Path, count: NonZeroUsize) -> Self {
        Self {
            folder: folder.to_path_buf(),
            count: count.get(),
            wait_limit: WAIT_LIMIT,
            waits: Arc::new(Mutex::new(Waits {
                pages: VecDeque::new(),
                locking: vec![false; count.get()],
            })),
            #[cfg(test)]
            waiting: None,
        }
    }

    /// These slots, where a page waits at most <limit> for one.
    #[cfg(test)]
    fn with_wait_limit(mut self, limit: Duration) -> Self {
        self.wait_limit = limit;
        self
    }

    /// These slots, which tell <waiting> each time a page starts waiting.
    #[cfg(test)]
    fn telling_waits(mut self, waiting: std::sync::mpsc::Sender<()>) -> Self {
        self.waiting = Some(waiting);
        self
    }

    /// Takes a slot, waiting while every slot is held, and fails once none
    /// came free within the limit. Notes once on stderr that it waits, naming
    /// <what> it waits to draw.
    pub(crate) async fn take(&self, what: &str) -> SlotAnswer {
        let slots = self.clone();
        let description = what.to_string();
        match tokio::task::spawn_blocking(move || slots.try_take(&description))
            .await
            .map_err(|e| format!("taking a Chrome slot failed: {e}"))??
        {
            Take::Ready(slot) => Ok(slot),
            Take::Waiting(slot) => match tokio::time::timeout(self.wait_limit, slot).await {
                Ok(Ok(answer)) => answer,
                Ok(Err(error)) => Err(format!("waiting for a Chrome slot failed: {error}")),
                Err(_) => Err(format!(
                    "no Chrome slot of the host's {} in {} came free in {} seconds, to draw {what}",
                    self.count,
                    self.folder.display(),
                    self.wait_limit.as_secs()
                )),
            },
        }
    }

    fn open(&self, index: usize) -> io::Result<File> {
        OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(self.folder.join(format!("slot-{index}")))
    }

    fn error(&self, error: io::Error) -> String {
        format!(
            "cannot take a Chrome slot in {}: {error}",
            self.folder.display()
        )
    }

    fn try_take(&self, what: &str) -> Result<Take, String> {
        // Makes only the slots' folder, never the build volume's, so a volume
        // that is not mounted fails the slot and leaves nothing on the system
        // disk.
        match std::fs::create_dir(&self.folder) {
            Err(e) if e.kind() != io::ErrorKind::AlreadyExists => return Err(self.error(e)),
            _ => {}
        }
        let mut files = (0..self.count)
            .map(|index| self.open(index).map_err(|error| self.error(error)))
            .collect::<Result<Vec<_>, _>>()?;
        for (index, file) in files.iter().enumerate() {
            match file.try_lock() {
                Ok(()) => {
                    return Ok(Take::Ready(Slot {
                        _lock: files.swap_remove(index),
                    }));
                }
                Err(TryLockError::WouldBlock) => {}
                Err(TryLockError::Error(error)) => return Err(self.error(error)),
            }
        }
        crate::log::note(format_args!(
            "waiting for one of the host's {} Chrome slots, to draw {what}",
            self.count
        ));
        let (page, slot) = oneshot::channel();
        let mut waits = self.waits.lock().expect("Chrome slot wait queue");
        for (index, file) in files.into_iter().enumerate() {
            if !waits.locking[index] {
                let slots = self.clone();
                std::thread::Builder::new()
                    .spawn(move || slots.wait_on(index, file))
                    .map_err(|error| self.error(error))?;
                waits.locking[index] = true;
            }
        }
        waits.pages.retain(|page| !page.is_closed());
        waits.pages.push_back(page);
        #[cfg(test)]
        if let Some(waiting) = &self.waiting {
            let _ = waiting.send(());
        }
        Ok(Take::Waiting(slot))
    }

    fn wait_on(&self, index: usize, first: File) {
        let mut file = Ok(first);
        loop {
            let result = file.and_then(|file| {
                file.lock()?;
                Ok(Slot { _lock: file })
            });
            let mut waits = self.waits.lock().expect("Chrome slot wait queue");
            match result {
                Ok(slot) => {
                    let mut answer = Ok(slot);
                    while let Some(page) = waits.pages.pop_front() {
                        match page.send(answer) {
                            Ok(()) => break,
                            Err(returned) => answer = returned,
                        }
                    }
                }
                Err(error) => {
                    let error = self.error(error);
                    for page in waits.pages.drain(..) {
                        let _ = page.send(Err(error.clone()));
                    }
                }
            }
            // A page can time out or be cancelled while the kernel waits.
            // Give back the lock if none of the pages still wants it.
            waits.pages.retain(|page| !page.is_closed());
            if waits.pages.is_empty() {
                waits.locking[index] = false;
                return;
            }
            drop(waits);
            file = self.open(index);
        }
    }
}

#[cfg(test)]
#[path = "slots_tests.rs"]
mod tests;

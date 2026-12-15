//! The limit on pages drawing at once on one host. Every program that starts the
//! pinned Chrome (a shots run, `builds shots draws`, `builds web picture`, a
//! test) takes a slot for each page it has open and gives it back when the page closes, so the pages
//! drawing on the host never pass the limit, however many processes draw.
//!
//! A slot is an exclusive flock on one of `count` files in a folder on the
//! host. The kernel gives the lock back when the process ends, however it ends,
//! so a process that dies frees its slots. A page that waits for a slot tries
//! each slot again until one is free, so it takes the first slot that any
//! holder, a page of its own process included, gives back, and it fails when
//! none came free within the limit.

use std::fs::File;
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// How long a page waits for a slot before it fails: longer than a shots run
/// holds the slots on a loaded host, short enough that a test that holds its
/// slots for good fails the run instead of stalling it.
const WAIT_LIMIT: Duration = Duration::from_secs(10 * 60);

/// How long a waiting page sleeps between two tries of the slots.
const RETRY_EVERY: Duration = Duration::from_millis(50);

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
    /// Told once each time a page starts waiting, so a test knows it waits.
    #[cfg(test)]
    waiting: Option<std::sync::mpsc::Sender<()>>,
}

/// A page's place among the host's drawing pages, given back on drop.
#[derive(Debug)]
pub(crate) struct Slot {
    _lock: File,
}

impl Slots {
    /// The host's slots in the build volume <volume>: half the host's cores
    /// (`chrome_slots`). Fails when the host does not say how many cores it
    /// has.
    pub(crate) fn of_host(volume: &Path) -> Result<Self, String> {
        let cores = std::thread::available_parallelism()
            .map_err(|e| format!("cannot read the host's core count: {e}"))?;
        Ok(Self::new(
            &volume.join(crate::CHROME_SLOTS_FOLDER),
            chrome_slots(cores),
        ))
    }

    /// <count> slots in <folder>.
    pub(crate) fn new(folder: &Path, count: NonZeroUsize) -> Self {
        Self {
            folder: folder.to_path_buf(),
            count: count.get(),
            wait_limit: WAIT_LIMIT,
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
    pub(crate) async fn take(&self, what: &str) -> Result<Slot, String> {
        let slots = self.clone();
        let what = what.to_string();
        tokio::task::spawn_blocking(move || slots.take_waiting(&what))
            .await
            .map_err(|e| format!("taking a Chrome slot failed: {e}"))?
    }

    fn take_waiting(&self, what: &str) -> Result<Slot, String> {
        let fail = |e: std::io::Error| {
            format!(
                "cannot take a Chrome slot in {}: {e}",
                self.folder.display()
            )
        };
        // Makes only the slots' folder, never the build volume's, so a volume
        // that is not mounted fails the slot and leaves nothing on the system
        // disk.
        match std::fs::create_dir(&self.folder) {
            Err(e) if e.kind() != std::io::ErrorKind::AlreadyExists => return Err(fail(e)),
            _ => {}
        }
        let files = (0..self.count)
            .map(|index| {
                std::fs::OpenOptions::new()
                    .read(true)
                    .write(true)
                    .create(true)
                    .truncate(false)
                    .open(self.folder.join(format!("slot-{index}")))
                    .map_err(fail)
            })
            .collect::<Result<Vec<_>, _>>()?;
        let try_each = || -> Result<Option<Slot>, String> {
            for file in &files {
                match file.try_lock() {
                    Ok(()) => {
                        return Ok(Some(Slot {
                            _lock: file.try_clone().map_err(fail)?,
                        }));
                    }
                    Err(std::fs::TryLockError::WouldBlock) => {}
                    Err(std::fs::TryLockError::Error(e)) => return Err(fail(e)),
                }
            }
            Ok(None)
        };
        if let Some(slot) = try_each()? {
            return Ok(slot);
        }
        crate::log::note(format_args!(
            "waiting for one of the host's {} Chrome slots, to draw {what}",
            self.count
        ));
        // A blocking lock on one slot would wait for that slot's holder, which
        // can be a page of this process that waits for this one, while another
        // slot is free. Each try covers every slot, so the first one given back
        // is taken.
        #[cfg(test)]
        if let Some(waiting) = &self.waiting {
            let _ = waiting.send(());
        }
        let started = Instant::now();
        loop {
            std::thread::sleep(RETRY_EVERY);
            if let Some(slot) = try_each()? {
                return Ok(slot);
            }
            if started.elapsed() >= self.wait_limit {
                return Err(format!(
                    "no Chrome slot of the host's {} in {} came free in {} seconds, to draw {what}",
                    self.count,
                    self.folder.display(),
                    self.wait_limit.as_secs()
                ));
            }
        }
    }
}

#[cfg(test)]
#[path = "slots_tests.rs"]
mod tests;

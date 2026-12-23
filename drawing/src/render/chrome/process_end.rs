//! The end of a process that need not be a child of this one, which the kernel
//! reports on a descriptor: a pidfd on Linux, a kqueue on macOS.

use futures::StreamExt;
use futures::stream::FuturesUnordered;
use rustix::process::Pid;
use std::io;
use std::os::fd::OwnedFd;
use tokio::io::Interest;
use tokio::io::unix::AsyncFd;
use tokio::time::Instant;

/// A process that had not ended when it was looked up.
pub(super) struct Running {
    id: Pid,
    /// Turns readable when the process ends.
    end: AsyncFd<OwnedFd>,
}

impl Running {
    /// The processes of pgrep's <listing> of process ids that have not ended
    /// since pgrep listed them.
    pub(super) fn listed(listing: &[u8]) -> io::Result<Vec<Self>> {
        String::from_utf8_lossy(listing)
            .split_whitespace()
            .filter_map(|id| Self::of(id).transpose())
            .collect()
    }

    /// The process <id>, or none when it has ended.
    fn of(id: &str) -> io::Result<Option<Self>> {
        let id = id
            .parse()
            .ok()
            .and_then(Pid::from_raw)
            .ok_or_else(|| io::Error::other(format!("pgrep listed no process id: {id}")))?;
        match end_of(id) {
            Ok(end) => Ok(Some(Self {
                id,
                // SAFETY: an `OwnedFd` keeps its one descriptor open until it
                // is dropped, which is when the `AsyncFd` drops it.
                end: unsafe { AsyncFd::register_with_interest(end, Interest::READABLE) }?,
            })),
            // No process has the id: it ended.
            Err(rustix::io::Errno::SRCH) => Ok(None),
            Err(error) => Err(error.into()),
        }
    }

    async fn ended(self) -> io::Result<Pid> {
        // The descriptor stays readable, so nothing clears the readiness.
        let _ready = self.end.readable().await?;
        Ok(self.id)
    }
}

/// Waits for each of <processes> to end, and fails with the ids of those still
/// running at <deadline>.
pub(super) async fn all_end(processes: Vec<Running>, deadline: Instant) -> io::Result<()> {
    let mut running: Vec<Pid> = processes.iter().map(|process| process.id).collect();
    let mut ends: FuturesUnordered<_> = processes.into_iter().map(Running::ended).collect();
    loop {
        match tokio::time::timeout_at(deadline, ends.next()).await {
            Ok(Some(ended)) => {
                let ended = ended?;
                running.retain(|id| *id != ended);
            }
            Ok(None) => return Ok(()),
            Err(_) => {
                let ids: Vec<String> = running.iter().map(Pid::to_string).collect();
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    format!("Chrome processes still use the profile: {}", ids.join(" ")),
                ));
            }
        }
    }
}

#[cfg(target_os = "linux")]
fn end_of(id: Pid) -> rustix::io::Result<OwnedFd> {
    rustix::process::pidfd_open(id, rustix::process::PidfdFlags::empty())
}

#[cfg(target_os = "macos")]
fn end_of(id: Pid) -> rustix::io::Result<OwnedFd> {
    use rustix::event::kqueue::{
        Event, EventFilter, EventFlags, ProcessEvents, kevent_timespec, kqueue,
    };
    let queue = kqueue()?;
    let exit = Event::new(
        EventFilter::Proc {
            pid: id,
            flags: ProcessEvents::EXIT,
        },
        EventFlags::ADD,
        std::ptr::null_mut(),
    );
    let mut none: [Event; 0] = [];
    // SAFETY: the one change names a process, so the queue holds no descriptor
    // or pointer that must outlive it.
    unsafe { kevent_timespec(&queue, &[exit], &mut none, None) }?;
    Ok(queue)
}

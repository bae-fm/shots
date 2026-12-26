//! Replaces a folder of pages whole, so that a reload of a page finds the old
//! folder or the new one, and never half of one.

use std::fs::File;
use std::path::Path;

use super::{Result, make_folder};

/// Writes a new folder beside <into> with <write>, then renames it into
/// <into>'s place. A <write> that fails leaves <into> as it was. Two commands
/// that write one folder take turns at the renames.
pub(super) fn replace<T>(into: &Path, write: impl FnOnce(&Path) -> Result<T>) -> Result<T> {
    let (Some(parent), Some(name)) = (into.parent(), into.file_name()) else {
        return Err(format!("{} names no folder to write", into.display()));
    };
    let name = name.to_string_lossy();
    make_folder(parent)?;
    let beside = |kind: &str| {
        tempfile::Builder::new()
            .prefix(&format!(".{name}.{kind}-"))
            .tempdir_in(parent)
            .map_err(|e| format!("making a folder in {}: {e}", parent.display()))
    };
    let new = beside("new")?;
    let written = write(new.path())?;
    let lock = parent.join(format!(".{name}.lock"));
    let lock = File::create(&lock)
        .and_then(|file| file.lock().map(|()| file))
        .map_err(|e| format!("locking {}: {e}", lock.display()))?;
    // Dropped with what <into> had, or empty.
    let old = beside("old")?;
    let there = into
        .try_exists()
        .map_err(|e| format!("looking for {}: {e}", into.display()))?;
    let moved = |from: &Path, to: &Path| {
        std::fs::rename(from, to)
            .map_err(|e| format!("renaming {} to {}: {e}", from.display(), to.display()))
    };
    if there {
        moved(into, old.path())?;
    }
    if let Err(error) = moved(new.path(), into) {
        if there {
            moved(old.path(), into)?;
        }
        return Err(error);
    }
    // The folder has another name now: nothing to delete at the old one.
    let _ = new.keep();
    drop(lock);
    Ok(written)
}

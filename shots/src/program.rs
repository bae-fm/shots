//! The `shots-checker` program, which an app repo installs from this repo to run the
//! checker's commands where builds is not installed (an app's release
//! workflow). It runs the code `builds shots <command>` runs (`main` in
//! lib.rs); only what builds gives the checker differs: the versions are
//! those of this program's executable (`own_versions`), and the folders are
//! under a volume folder that the environment names.

use crate::{Checker, command, own_versions};
use std::path::PathBuf;

/// The variable that names the volume folder: the checker keeps its cache
/// (pinned Chrome and the scratch folders the design system is built in) and
/// its Chrome slot files there.
pub const VOLUME_VARIABLE: &str = "SHOTS_VOLUME";

/// The volume folder: the variable's value, else `.cache/shots` in the home
/// folder.
fn volume() -> Result<PathBuf, String> {
    if let Some(volume) = std::env::var_os(VOLUME_VARIABLE) {
        return Ok(PathBuf::from(volume));
    }
    let home = std::env::var_os("HOME")
        .ok_or_else(|| format!("set {VOLUME_VARIABLE}: this program found no HOME"))?;
    Ok(PathBuf::from(home).join(".cache").join("shots"))
}

/// The folders the checker uses under <volume>: its cache, as builds gives it,
/// and Terminal.app's SF Mono files on a host that has them.
fn folders(volume: PathBuf) -> boards::Folders {
    let fonts = PathBuf::from(boards::fonts::TERMINAL_FONTS);
    boards::Folders {
        cache: volume.join("caches").join("builds-shots"),
        fonts: fonts.is_dir().then_some(fonts),
        volume,
    }
}

/// Runs the checker's command that <args> name, as `builds shots <args>` does.
/// Returns whether it passed, after it printed why not.
pub fn main(args: &[String]) -> bool {
    let setup = volume().and_then(|volume| Ok((own_versions()?, folders(volume))));
    match setup {
        Ok((versions, folders)) => command(
            "shots-checker",
            &Checker {
                versions: &versions,
                folders: &folders,
            },
            args,
        ),
        Err(message) => {
            crate::log::note(message);
            false
        }
    }
}

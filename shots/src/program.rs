//! The `shots-checker` program, which an app repo installs from this repo to run the
//! checker's commands where builds is not installed (an app's release
//! workflow). It runs the code `builds shots <command>` runs (`main` in
//! lib.rs); only what builds gives the checker differs: the versions are
//! those of this program's executable (`own_versions`), and the folders are
//! those of the drawing program (`draw_program::folders`) under a volume
//! folder that the environment names.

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

/// Runs the checker's command that <args> name, as `builds shots <args>` does.
/// Returns whether it passed, after it printed why not.
pub fn main(args: &[String]) -> bool {
    let setup = volume().and_then(|volume| {
        Ok((
            own_versions()?,
            crate::draw_program::folders(&volume),
            boards::Git::find().map_err(|e| e.to_string())?,
        ))
    });
    match setup {
        Ok((versions, folders, git)) => command(
            "shots-checker",
            &Checker {
                versions: &versions,
                folders: &folders,
                git: &git,
            },
            args,
        ),
        Err(message) => {
            crate::log::note(message);
            false
        }
    }
}

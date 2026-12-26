//! What draws an app's design boards and reads them: the drawing program
//! (`shots-draw`, draw_program.rs) and what it shares with the checker, the
//! crate `shots`, which depends on this one.
//!
//! An app repo's Bazel keys each board's picture on the drawing program's
//! bytes, and each board's hash names them (`program_version`). So this crate
//! holds no code that only takes a shot or compares one, and a change to such
//! code leaves the program, and the cached pictures, as they were.

pub mod backend;
pub mod design;
pub mod draw_program;
pub mod element_list;
pub mod failing;
pub mod hex;
pub mod log;
pub mod names;
mod part;
pub mod render;
pub mod settings;

/// The version of a program that runs a step of the checker on its own
/// (draw_program.rs and shots/src/compare_program.rs): the first 8
/// bytes, in hex, of a sha256 of the program's executable, so the version
/// names the code the program was built from.
pub fn program_version() -> Result<String, String> {
    use sha2::{Digest, Sha256};
    let program = std::env::current_exe().map_err(|e| format!("cannot find this program: {e}"))?;
    let bytes =
        std::fs::read(&program).map_err(|e| format!("cannot read {}: {e}", program.display()))?;
    Ok(crate::hex::hex(&Sha256::digest(&bytes)[..8]))
}

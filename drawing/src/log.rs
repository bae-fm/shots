//! The program's lines on stderr: its notes, each after `shots: `, and
//! the lines of a check's outcome as they are, which builds keeps as a run's
//! findings.

use std::fmt::Display;

/// Writes `shots: <message>`.
pub fn note(message: impl Display) {
    eprintln!("shots: {message}");
}

/// Writes one line of a check's outcome as it is.
pub fn outcome(line: impl Display) {
    eprintln!("{line}");
}

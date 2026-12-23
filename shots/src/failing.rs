//! The `--failing` argument of `recheck`, which names a warning kind that
//! fails an app's scenes (`drawing::failing`).

use drawing::failing::WarningKind;

/// The app and the warning kind that the argument <choice>, `<app>:<kind>`,
/// names. The app is any name a scene can start with, since `recheck`, which
/// takes the argument, reads no repo to learn the apps.
pub(crate) fn choice(choice: &str) -> Result<(String, WarningKind), String> {
    let (app, kind) = choice
        .split_once(':')
        .ok_or_else(|| format!("{choice:?} is not <app>:<kind>"))?;
    if !boards::segment::is_segment(app) {
        return Err(format!("{app:?} is no app's name"));
    }
    let kind = WarningKind::named(kind).ok_or_else(|| format!("{kind:?} is no warning kind"))?;
    Ok((app.to_string(), kind))
}

#[cfg(test)]
#[path = "failing_tests.rs"]
mod tests;

//! Font families: the names under which the platforms report one design of
//! face, so that a text drawn in the same design on both sides matches
//! however each side names it.

/// The design of the face the family <name> names: the name a design goes
/// by in Chrome, for each other name a platform gives the same face, and
/// <name> itself for any other family.
/// - Android names its system faces by their generic family, and AOSP's
///   font list draws `sans-serif` in Roboto, `serif` in Noto Serif and
///   `monospace` in Droid Sans Mono.
/// - macOS names its system face `.AppleSystemUIFont`, and Chrome may give
///   the same face as `System Font`, `.SF NS` or `SF Pro`. It names its
///   monospaced system face `.AppleSystemUIFontMonospaced`, which boards
///   draw from the `SF Mono` files (`boards::fonts`).
pub(crate) fn design(name: &str) -> &str {
    const SAME: [(&str, &str); 8] = [
        ("Inter Variable", "Inter"),
        ("sans-serif", "Roboto"),
        ("serif", "Noto Serif"),
        ("monospace", "Droid Sans Mono"),
        (".AppleSystemUIFont", "SF Pro"),
        ("System Font", "SF Pro"),
        (".SF NS", "SF Pro"),
        (".AppleSystemUIFontMonospaced", "SF Mono"),
    ];
    SAME.iter()
        .find(|(alias, _)| alias.eq_ignore_ascii_case(name))
        .map_or(name, |(_, design)| design)
}

/// Whether the families <board> and <shot> name faces of one design.
pub(crate) fn same_design(board: &str, shot: &str) -> bool {
    design(board).eq_ignore_ascii_case(design(shot))
}

#[cfg(test)]
#[path = "families_tests.rs"]
mod tests;

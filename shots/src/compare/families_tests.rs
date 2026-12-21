use super::*;

#[test]
fn android_s_generic_families_are_the_faces_aosp_draws_them_in() {
    assert!(same_design("Roboto", "sans-serif"));
    assert!(same_design("Droid Sans Mono", "monospace"));
    assert!(same_design("Noto Serif", "serif"));
}

/// android.component.restore-code.shown: the board sets the code in Menlo,
/// and Android in its monospaced face.
#[test]
fn menlo_is_not_android_s_monospaced_face() {
    assert!(!same_design("Menlo", "monospace"));
}

#[test]
fn the_mac_system_face_matches_under_each_of_its_names() {
    assert!(same_design("System Font", ".AppleSystemUIFont"));
    assert!(same_design(".SF NS", "SF Pro"));
}

/// mac.import.identify.records-differ: the Mac names a file name's
/// monospaced face `.AppleSystemUIFontMonospaced`, and the board draws it from
/// the SF Mono files.
#[test]
fn the_mac_monospaced_face_is_sf_mono() {
    assert!(same_design("SF Mono", ".AppleSystemUIFontMonospaced"));
    assert!(!same_design("Menlo", ".AppleSystemUIFontMonospaced"));
}

#[test]
fn a_family_no_platform_renames_matches_only_itself() {
    assert!(same_design("Inter", "inter"));
    assert!(!same_design("Inter", "Roboto"));
}

#[test]
fn gpui_capture_recognizes_the_variable_face() {
    assert!(same_design("Inter", "Inter Variable"));
    assert!(!same_design("Inter", "Inter Display"));
}

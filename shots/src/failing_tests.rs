use super::*;

#[test]
fn a_failing_argument_names_an_app_and_a_warning_kind() {
    assert_eq!(
        choice("android:foreground-colour"),
        Ok(("android".to_string(), WarningKind::ForegroundColour))
    );
}

fn refuses(argument: &str, why: &str) {
    let error = choice(argument).unwrap_err();
    assert!(error.contains(why), "{error}");
}

#[test]
fn a_failing_argument_without_a_colon_is_refused() {
    refuses("moved", "is not <app>:<kind>");
}

#[test]
fn a_failing_argument_without_an_app_is_refused() {
    refuses(":moved", "is no app's name");
}

#[test]
fn a_failing_argument_with_an_unknown_kind_is_refused() {
    refuses("android:movd", "\"movd\" is no warning kind");
}

#[test]
fn a_failing_argument_with_a_finding_s_kind_is_refused() {
    refuses("android:missing", "is no warning kind");
}

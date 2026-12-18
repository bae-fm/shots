use super::*;

#[test]
fn a_failing_argument_names_an_app_and_a_warning_kind() {
    assert_eq!(
        choice("android:foreground-colour"),
        Ok(("android".to_string(), WarningKind::ForegroundColour))
    );
    for (argument, why) in [
        ("moved", "is not <app>:<kind>"),
        (":moved", "is no app's name"),
        ("android:movd", "\"movd\" is no warning kind"),
        ("android:missing", "is no warning kind"),
    ] {
        let error = choice(argument).unwrap_err();
        assert!(error.contains(why), "{argument}: {error}");
    }
}

use super::*;

#[test]
fn the_platforms_and_folders_are_those_of_the_shots_declared_lines() {
    let text = "step a mac x\nshots-declared mac app/Shots\n\
                shots-declared android app/shots/\nshots-capture mac run\n";
    assert_eq!(
        declared(text).unwrap(),
        [
            (App::named_for(Platform::Mac), vec!["app/Shots".to_string()]),
            (
                App::named_for(Platform::Android),
                vec!["app/shots".to_string()]
            )
        ]
    );
    assert!(declared("shots-capture mac run\n").unwrap().is_empty());
}

fn folders_of(text: &str, name: &str) -> Result<Option<Vec<String>>, LineError> {
    Harnesses::read(text, &Apps::read(text)?)?.folders_of(name)
}

#[test]
fn a_shots_declared_line_gives_each_folder_it_names() {
    let text = "shots-declared gpui app/shots/src app/component-shots/src/\n";
    assert_eq!(
        declared(text).unwrap(),
        [(
            App::named_for(Platform::Gpui),
            vec![
                "app/shots/src".to_string(),
                "app/component-shots/src".to_string()
            ]
        )]
    );
}

#[test]
fn an_app_lookup_validates_only_its_declarations() {
    let text = "  shots-declared  mac app/Shots/\n\
                shots-declared android app/first\n\
                shots-declared android app/second\n";
    assert_eq!(
        folders_of(text, "mac").unwrap(),
        Some(vec!["app/Shots".to_string()])
    );
    assert_eq!(
        folders_of(text, "android").unwrap_err().why,
        "gives an app a second line of folders"
    );
    assert_eq!(folders_of(text, "web").unwrap(), None);
    assert!(folders_of("shots-declared", "mac").is_err());
    assert_eq!(
        folders_of("shots-declared macos app/Shots", "mac")
            .unwrap_err()
            .why,
        "names no app (an app line or a platform's word gives one)"
    );
}

#[test]
fn a_shots_declared_line_with_a_second_folder_outside_the_repo_is_an_error() {
    assert_eq!(
        declared("shots-declared mac a ../b").unwrap_err().why,
        "names a folder outside the repo"
    );
}

#[test]
fn a_shots_declared_line_that_the_shots_program_would_refuse_is_an_error() {
    for (line, why) in [
        ("shots-declared", "names no app"),
        (
            "shots-declared tv a",
            "names no app (an app line or a platform's word gives one)",
        ),
        ("shots-declared mac", "names its app and nothing else"),
        ("shots-declared mac ../a", "names a folder outside the repo"),
        ("shots-declared mac /a", "names a folder outside the repo"),
        (
            "shots-declared mac a\nshots-declared mac b",
            "gives an app a second line of folders",
        ),
    ] {
        assert_eq!(declared(line).unwrap_err().why, why, "{line}");
    }
}

#[test]
fn an_app_named_for_a_platform_needs_no_line_and_another_name_needs_one() {
    let apps = Apps::read("step a mac x\napp windows web\n").unwrap();
    assert_eq!(apps.get("mac"), Some(App::named_for(Platform::Mac)));
    assert_eq!(
        apps.get("windows"),
        Some(App {
            name: "windows".to_string(),
            platform: Platform::Web
        })
    );
    assert_eq!(apps.get("linux"), None);
    assert_eq!(
        Apps::read("app mac mac\n").unwrap().get("mac"),
        Some(App::named_for(Platform::Mac))
    );
}

#[test]
fn an_app_line_can_name_the_ios_platform() {
    let apps = Apps::read("app phone ios\n").unwrap();
    assert_eq!(
        apps.get("phone"),
        Some(App {
            name: "phone".to_string(),
            platform: Platform::Ios
        })
    );
    assert_eq!(apps.get("ios"), Some(App::named_for(Platform::Ios)));
}

#[test]
fn two_apps_on_one_platform_declare_their_own_folders() {
    let text = "app windows web\napp linux web\n\
                shots-declared windows app/windows\nshots-declared linux app/linux\n";
    let declared = declared(text).unwrap();
    assert_eq!(declared.len(), 2);
    assert_eq!(declared[0].0.platform, declared[1].0.platform);
    assert_eq!(
        folders_of(text, "linux").unwrap(),
        Some(vec!["app/linux".to_string()])
    );
}

#[test]
fn an_app_line_that_is_wrong_is_an_error() {
    for (line, why) in [
        ("app", "names no app"),
        (
            "app Windows web",
            "names an app that is not lower-case words joined by '-'",
        ),
        ("app windows", "names its app and nothing else"),
        (
            "app windows tv",
            "names a platform other than mac, ios, android, gpui or web",
        ),
        (
            "app windows web x",
            "gives more than an app and its platform",
        ),
        (
            "app mac android",
            "names a platform's word as the name of an app on another platform",
        ),
        (
            "app a web\napp a web",
            "names an app that an earlier line named",
        ),
    ] {
        assert_eq!(Apps::read(line).unwrap_err().why, why, "{line}");
    }
}

#[test]
fn an_app_name_over_the_most_bytes_is_refused_for_its_length() {
    let longest = "a".repeat(APP_NAME_BYTES);
    assert!(Apps::read(&format!("app {longest} web")).is_ok());
    let error = Apps::read(&format!("app {longest}a web")).unwrap_err();
    assert_eq!(error.why, "names an app in more than 32 bytes");
}

#[test]
fn the_folders_of_an_app_are_those_of_its_app_folders_line() {
    let text = "app-folders mac bae-macos BaeKit/\napp-folders ios bae-ios BaeKit\n";
    assert_eq!(
        app_paths(text).unwrap().folders,
        [
            (
                App::named_for(Platform::Mac),
                vec!["bae-macos".to_string(), "BaeKit".to_string()]
            ),
            (
                App::named_for(Platform::Ios),
                vec!["bae-ios".to_string(), "BaeKit".to_string()]
            ),
        ]
    );
    assert!(
        app_paths("shots-declared mac x\n")
            .unwrap()
            .folders
            .is_empty()
    );
}

#[test]
fn the_files_of_an_app_are_those_of_its_app_plumbing_line() {
    let text = "app-folders mac bae-macos\napp-plumbing mac bazel/swift.bazelrc\napp-plumbing ios bazel/swift.bazelrc\n";
    assert_eq!(
        app_paths(text).unwrap().plumbing,
        [
            (
                App::named_for(Platform::Mac),
                vec!["bazel/swift.bazelrc".to_string()]
            ),
            (
                App::named_for(Platform::Ios),
                vec!["bazel/swift.bazelrc".to_string()]
            ),
        ]
    );
    assert!(
        app_paths("app-folders mac x\n")
            .unwrap()
            .plumbing
            .is_empty()
    );
    assert_eq!(
        app_paths("app-plumbing mac ../x").unwrap_err().why,
        "names a folder outside the repo"
    );
}

#[test]
fn an_app_folders_line_that_names_no_app_is_an_error() {
    assert_eq!(app_paths("app-folders").unwrap_err().why, "names no app");
}

#[test]
fn an_app_folders_line_that_an_unknown_app_is_an_error() {
    assert_eq!(
        app_paths("app-folders macos x").unwrap_err().why,
        "names no app (an app line or a platform's word gives one)"
    );
}

#[test]
fn an_app_folders_line_that_no_folder_is_an_error() {
    assert_eq!(
        app_paths("app-folders mac").unwrap_err().why,
        "names its app and nothing else"
    );
}

#[test]
fn an_app_folders_line_that_a_folder_with_dots_is_an_error() {
    assert_eq!(
        app_paths("app-folders mac ../x").unwrap_err().why,
        "names a folder outside the repo"
    );
}

#[test]
fn an_app_folders_line_that_an_absolute_folder_is_an_error() {
    assert_eq!(
        app_paths("app-folders mac /x").unwrap_err().why,
        "names a folder outside the repo"
    );
}

#[test]
fn an_app_folders_line_that_a_second_line_for_one_app_is_an_error() {
    assert_eq!(
        app_paths("app-folders mac a\napp-folders mac b")
            .unwrap_err()
            .why,
        "gives an app a second line of folders"
    );
}

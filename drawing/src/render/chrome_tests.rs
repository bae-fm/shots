use super::*;
use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::process::ExitStatusExt;
use tokio::io::AsyncReadExt;
use tokio::time::Instant;

#[test]
fn each_published_platform_has_a_url_and_a_folder() {
    let mac = Platform::of("macos", "aarch64").unwrap();
    assert_eq!(
        mac.url("157.0.8103.78"),
        "https://storage.googleapis.com/chrome-for-testing-public/157.0.8103.78/mac-arm64/chrome-mac-arm64.zip"
    );
    assert_eq!(
        mac.folder(Path::new("/cache"), "157.0.8103.78"),
        Path::new("/cache/157.0.8103.78-mac-arm64")
    );
    assert!(mac.executable.starts_with("chrome-mac-arm64/"));
    let linux = Platform::of("linux", "x86_64").unwrap();
    assert_eq!(linux.executable, "chrome-linux64/chrome");
    assert!(
        linux
            .url("1.2.3")
            .ends_with("/1.2.3/linux64/chrome-linux64.zip")
    );
}

#[test]
fn an_unpublished_platform_has_none() {
    assert_eq!(Platform::of("windows", "x86_64"), None);
    assert_eq!(Platform::of("linux", "aarch64"), None);
}

#[test]
fn an_archive_with_the_pinned_hash_passes() {
    let dir = tempfile::tempdir().unwrap();
    let archive = dir.path().join("chrome.zip");
    std::fs::write(&archive, b"abc").unwrap();
    verify(
        &archive,
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
    )
    .unwrap();
    assert!(archive.exists());
}

#[test]
fn an_archive_with_another_hash_fails_naming_both() {
    let dir = tempfile::tempdir().unwrap();
    let archive = dir.path().join("chrome.zip");
    std::fs::write(&archive, b"abc").unwrap();
    let wrong = "0".repeat(64);
    let message = verify(&archive, &wrong).unwrap_err().to_string();
    assert!(message.contains(&wrong), "{message}");
    assert!(
        message.contains("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"),
        "{message}"
    );
}

#[test]
fn every_platform_pins_a_sha256() {
    for (os, arch) in [
        ("macos", "aarch64"),
        ("macos", "x86_64"),
        ("linux", "x86_64"),
    ] {
        let sha256 = Platform::of(os, arch).unwrap().sha256;
        assert_eq!(sha256.len(), 64, "{os} {arch}");
        assert!(sha256.bytes().all(|b| b.is_ascii_hexdigit()), "{os} {arch}");
    }
}

#[tokio::test]
async fn a_page_that_never_finishes_fails_its_draw_at_the_deadline_naming_the_page() {
    use crate::design::Frame;
    use crate::render::{board, fixture};
    let root = fixture::tree(&[(
        "fixture.stuck",
        "<x-dc><div>stuck</div></x-dc><script>while (true) {}</script>",
    )]);
    let (error, took) = fixture::with_browser(root.path(), async |server, chrome| {
        let url = server.board_url("fixture.stuck");
        let started = std::time::Instant::now();
        let error = chrome
            .with_page_closing_within(
                "board fixture.stuck",
                Duration::from_secs(1),
                Duration::from_millis(200),
                async |page| {
                    board::render(page, "fixture.stuck", &url, Frame { w: 300, h: 200 })
                        .await
                        .map_err(|e| e.to_string())
                },
            )
            .await
            .err();
        (error, started.elapsed())
    })
    .await;
    let error = error.expect("the draw fails");
    assert!(error.contains("did not finish within 1 seconds"), "{error}");
    assert!(error.starts_with("board fixture.stuck: "), "{error}");
    assert!(
        error.contains("Chrome had not answered Page.navigate"),
        "{error}"
    );
    // The 1 second draw deadline, then three answers or closes of at most 0.2
    // seconds each: ending at the close deadline passed in, not the 10 seconds
    // of `CLOSE_DEADLINE`.
    assert!(took < Duration::from_secs(3), "{took:?} {error}");
}

#[test]
fn chrome_rasterizes_in_software_on_one_thread_so_a_picture_does_not_depend_on_the_machines_load() {
    use chromiumoxide::cdp::browser_protocol::system_info::GetInfoParams;
    let root = tempfile::tempdir().unwrap();
    let info = tokio::runtime::Runtime::new()
        .unwrap()
        .block_on(crate::render::fixture::with_browser(
            root.path(),
            async |_server, chrome| chrome.browser.execute(GetInfoParams::default()).await,
        ))
        .unwrap();
    let status = info.result.gpu.feature_status.unwrap();
    assert_eq!(status["gpu_compositing"], "disabled_software", "{status}");
    assert_eq!(status["rasterization"], "disabled_software", "{status}");
    assert_eq!(
        status["multiple_raster_threads"], "disabled_off",
        "{status}"
    );
}

#[test]
fn the_renderer_waits_for_a_browsers_address_longer_than_chromiumoxides_default() {
    // macOS holds Chrome's main thread in its registration with the window
    // server for 20 to 45 seconds on a busy host before Chrome prints the
    // address of its debugging socket. chromiumoxide gives up after 20; the
    // test below shows that `launch` passes its deadline on to chromiumoxide.
    assert!(
        LAUNCH_DEADLINE > Duration::from_secs(45),
        "{LAUNCH_DEADLINE:?}"
    );
}

#[test]
fn a_browser_that_prints_no_address_fails_saying_that_one_launch_stopped() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let browser = dir.path().join("browser");
    std::fs::write(&browser, "#!/bin/sh\nsleep 30\n").unwrap();
    let started = std::time::Instant::now();
    std::fs::set_permissions(&browser, std::fs::Permissions::from_mode(0o755)).unwrap();
    let error = tokio::runtime::Runtime::new()
        .unwrap()
        .block_on(with_executable(
            Start::of(browser),
            Duration::from_secs(2),
            Some(Slots::of_host(&crate::render::fixture::volume()).unwrap()),
            1.0,
            async |_chrome| (),
        ))
        .unwrap_err()
        .to_string();
    assert!(error.contains("in 2 seconds"), "{error}");
    assert!(error.contains("launches beside it start"), "{error}");
    // chromiumoxide's own default is 20 seconds: giving up near 2 shows that it
    // got the deadline.
    assert!(started.elapsed() < Duration::from_secs(10), "{error}");
}

#[test]
fn only_a_browser_outside_an_action_takes_the_host_s_slots() {
    let volume = Path::new("/a-build-volume");
    assert!(Pages::OfAction.slots(volume).unwrap().is_none());
    assert!(Pages::OfHost.slots(volume).unwrap().is_some());
}

#[tokio::test]
async fn a_stalled_version_request_gets_a_fresh_browser() {
    let executable = installed(&crate::render::fixture::cache()).unwrap();
    let mut first = None;
    let replacement = launch(executable, LAUNCH_DEADLINE, 1.0, async |chrome| {
        if first.is_none() {
            let child = chrome.browser.get_mut_child().unwrap().as_mut_inner();
            first = Some((child.id().unwrap(), chrome.profile.path().to_owned()));
            return verify_version(Duration::ZERO, std::future::pending()).await;
        }
        chrome.check_version().await
    })
    .await
    .unwrap();
    let (pid, profile) = first.unwrap();
    let distinct = replacement.profile.path() != profile;
    let reaped = std::process::Command::new("ps")
        .args(["-p", &pid.to_string(), "-o", "pid="])
        .output()
        .unwrap();
    replacement.stop().await.unwrap();
    assert!(distinct);
    assert!(!profile.try_exists().unwrap());
    assert_eq!(reaped.status.code(), Some(1), "{reaped:?}");
}

#[tokio::test]
async fn a_failed_watchdog_stops_browser_replacement() {
    let executable = installed(&crate::render::fixture::cache()).unwrap();
    let mut original = None;
    let result = launch(executable, LAUNCH_DEADLINE, 1.0, async |chrome| {
        assert!(
            original.is_none(),
            "Chrome restarted after its watchdog failed"
        );
        // Keep the real watchdog for cleanup.
        original = Some(std::mem::replace(&mut chrome.watchdog, failing_watchdog()));
        verify_version(Duration::ZERO, std::future::pending()).await
    })
    .await;
    original.unwrap().fire(CLOSE_DEADLINE).await.unwrap();
    let Err(ChromeError::Launch(message)) = result else {
        panic!("the failed cleanup must stop startup");
    };
    assert!(message.contains("pkill failed"), "{message}");
    assert!(message.contains("Browser.getVersion"), "{message}");
}

#[tokio::test]
async fn a_second_stalled_version_request_fails_the_draw() {
    let executable = installed(&crate::render::fixture::cache()).unwrap();
    let mut starts = 0;
    let result = launch(executable, LAUNCH_DEADLINE, 1.0, async |_| {
        starts += 1;
        assert!(starts <= 2);
        verify_version(Duration::ZERO, std::future::pending()).await
    })
    .await;
    assert_eq!(starts, 2);
    assert!(
        matches!(result, Err(ChromeError::VersionTimeout(_))),
        "expected a version timeout, got {:?}",
        result.as_ref().err()
    );
}

#[tokio::test]
async fn a_launch_that_printed_no_address_gets_one_fresh_browser() {
    let executable = installed(&crate::render::fixture::cache()).unwrap();
    let mut starts = 0;
    let replacement = launch_with(
        || {
            starts += 1;
            let first = starts == 1;
            let executable = executable.clone();
            async move {
                if first {
                    return Err(ChromeError::NoAddress("no address".to_string()));
                }
                connect(&executable, LAUNCH_DEADLINE, 1.0).await
            }
        },
        Launched::check_version,
    )
    .await
    .unwrap();
    replacement.stop().await.unwrap();
    assert_eq!(starts, 2);

    let mut starts = 0;
    let result = launch_with(
        || {
            starts += 1;
            async { Err(ChromeError::NoAddress("no address".to_string())) }
        },
        Launched::check_version,
    )
    .await;
    assert_eq!(starts, 2);
    assert!(
        matches!(result, Err(ChromeError::NoAddress(_))),
        "expected no address, got {:?}",
        result.as_ref().err()
    );
}

#[tokio::test]
async fn a_different_version_fails_without_restarting() {
    let executable = installed(&crate::render::fixture::cache()).unwrap();
    let mut starts = 0;
    let result = launch(executable, LAUNCH_DEADLINE, 1.0, async |_| {
        starts += 1;
        verify_version(VERSION_DEADLINE, async { Ok(format!("Chrome/{PINNED}0")) }).await
    })
    .await;
    assert_eq!(starts, 1);
    assert!(
        matches!(result, Err(ChromeError::Version { .. })),
        "expected a version error, got {:?}",
        result.as_ref().err()
    );
}

#[tokio::test]
async fn processes_of_a_chrome_end_when_the_program_that_started_it_ends() {
    // A stand-in browser: any process whose command line names the profile.
    let profile = tempfile::tempdir().unwrap();
    let mut browser = tokio::process::Command::new("sh")
        .args(["-c", "sleep 300; true", "--"])
        .arg(format!("--user-data-dir={}", profile.path().display()))
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let mut watchdog = Watchdog::over(profile.path()).unwrap();
    // The program ends: the kernel closes its end of the watchdog's stdin.
    drop(watchdog.child.stdin.take());
    let status = tokio::time::timeout(Duration::from_secs(20), browser.wait())
        .await
        .expect("the watchdog ended the browser")
        .unwrap();
    assert!(!status.success(), "{status}");
    watchdog.fire(CLOSE_DEADLINE).await.unwrap();
}

#[tokio::test]
async fn firing_the_watchdog_leaves_other_browsers_alone() {
    let (mine, other) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let start = |profile: &Path| {
        tokio::process::Command::new("sh")
            .args(["-c", "sleep 300; true", "--"])
            .arg(format!("--user-data-dir={}", profile.display()))
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .unwrap()
    };
    let (mut mine_browser, mut other_browser) = (start(mine.path()), start(other.path()));
    Watchdog::over(mine.path())
        .unwrap()
        .fire(CLOSE_DEADLINE)
        .await
        .unwrap();
    mine_browser.wait().await.unwrap();
    assert!(other_browser.try_wait().unwrap().is_none());
    other_browser.kill().await.unwrap();
}

#[tokio::test]
async fn a_watchdog_accepts_a_successful_kill_and_reports_a_failed_one() {
    let profile = tempfile::tempdir().unwrap();
    let nothing = Watchdog::over(profile.path())
        .unwrap()
        .fire(CLOSE_DEADLINE)
        .await;
    assert!(nothing.is_ok(), "{nothing:?}");
    let mut left = tokio::process::Command::new("sh")
        .args(["-c", "sleep 300; true", "--"])
        .arg(format!("--user-data-dir={}", profile.path().display()))
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let killed = Watchdog::over(profile.path())
        .unwrap()
        .fire(CLOSE_DEADLINE)
        .await;
    left.wait().await.unwrap();
    killed.unwrap();
    let failed = failing_watchdog().fire(CLOSE_DEADLINE).await;
    assert!(
        failed.unwrap_err().to_string().contains("pkill failed"),
        "named"
    );
}

/// A watchdog whose kill exits 2, as `pkill` does when it cannot match.
fn failing_watchdog() -> Watchdog {
    Watchdog {
        child: tokio::process::Command::new("sh")
            .args(["-c", "cat >/dev/null; exit 2"])
            .stdin(std::process::Stdio::piped())
            .spawn()
            .unwrap(),
        // A failed kill lists no process, so nothing reads the pattern.
        pattern: String::new(),
    }
}

/// Starts a process that has <argument> on its command line and runs until its
/// input closes, and returns once it runs. `echo` and `read` are the shell's own
/// commands, so the shell forks no child, which would have <argument> too.
async fn helper_naming(argument: impl AsRef<OsStr>) -> tokio::process::Child {
    let mut helper = tokio::process::Command::new("sh")
        .args(["-c", "echo; read line", "--"])
        .arg(argument)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    let mut line = [0];
    let output = helper.stdout.as_mut().unwrap();
    output.read_exact(&mut line).await.unwrap();
    helper
}

/// Ends a browser whose profile folder's name starts with <prefix>, while the
/// command line of another process is not UTF-8.
async fn ends_its_own_browser(prefix: &str) {
    let mut other = helper_naming(OsStr::from_bytes(b"\xff")).await;
    let profile = tempfile::Builder::new().prefix(prefix).tempdir().unwrap();
    let argument = format!("--user-data-dir={}", profile.path().display());
    let mut browser = helper_naming(argument).await;
    // The listing alone: `true` stands in for the kill.
    let listing = Watchdog {
        child: tokio::process::Command::new("true").spawn().unwrap(),
        pattern: profile_pattern(profile.path()),
    };
    assert_eq!(listing.signal().await.unwrap().len(), 1);
    Watchdog::over(profile.path())
        .unwrap()
        .fire(CLOSE_DEADLINE)
        .await
        .unwrap();
    // Signal 9 is SIGKILL: the browser did not end when its input closed.
    assert_eq!(browser.wait().await.unwrap().signal(), Some(9));
    assert!(other.try_wait().unwrap().is_none());
}

#[tokio::test]
async fn a_command_line_that_is_not_utf8_does_not_stop_the_cleanup() {
    ends_its_own_browser("profile-").await;
}

#[tokio::test]
async fn the_cleanup_ends_a_browser_whose_profile_path_is_not_ascii() {
    ends_its_own_browser("profile-é-").await;
}

#[tokio::test]
async fn the_cleanup_ends_a_browser_whose_profile_path_reads_as_an_expression() {
    // Each character that an extended regular expression reads specially.
    ends_its_own_browser(r"profile-^$.[]()|*+?{}\-").await;
}

#[tokio::test]
async fn the_cleanup_leaves_a_browser_whose_profile_path_starts_with_its_own() {
    let folder = tempfile::tempdir().unwrap();
    let own = folder.path().join("profile");
    let longer = folder.path().join("profile-longer");
    // Chrome's command lines go on after the profile folder's argument.
    let mut browser = helper_naming(format!("--user-data-dir={} --after", own.display())).await;
    let mut other = helper_naming(format!("--user-data-dir={}", longer.display())).await;
    Watchdog::over(&own)
        .unwrap()
        .fire(CLOSE_DEADLINE)
        .await
        .unwrap();
    assert_eq!(browser.wait().await.unwrap().signal(), Some(9));
    assert!(other.try_wait().unwrap().is_none());
}

#[tokio::test]
async fn a_successful_signal_does_not_cover_a_surviving_helper() {
    let profile = tempfile::tempdir().unwrap();
    let mut watchdog = Watchdog::over(profile.path()).unwrap();
    // The test controls the exit status without sending the kill. Keep
    // the real watchdog alive to reap the stand-in after the check.
    let signal = tokio::process::Command::new("true").spawn().unwrap();
    let cleanup = Watchdog {
        child: std::mem::replace(&mut watchdog.child, signal),
        pattern: watchdog.pattern.clone(),
    };
    let argument = format!("--user-data-dir={}", profile.path().display());
    let mut helper = helper_naming(argument).await;
    // The helper reads a pipe that stays open, so it has not ended at a
    // deadline that has passed.
    let running = watchdog.signal().await.unwrap();
    let result = process_end::all_end(running, Instant::now()).await;
    cleanup.fire(CLOSE_DEADLINE).await.unwrap();
    helper.wait().await.unwrap();
    assert!(
        result
            .unwrap_err()
            .to_string()
            .contains("still use the profile")
    );
}

#[tokio::test]
async fn cleanup_waits_for_a_helper_that_ends_after_the_signal() {
    let profile = tempfile::tempdir().unwrap();
    let cleanup = Watchdog {
        child: tokio::process::Command::new("true").spawn().unwrap(),
        pattern: profile_pattern(profile.path()),
    };
    let argument = format!("--user-data-dir={}", profile.path().display());
    let mut helper = helper_naming(argument).await;
    let running = cleanup.signal().await.unwrap();
    assert_eq!(running.len(), 1);
    let input = helper.stdin.take();
    // `join` polls the wait first, while the helper still reads its pipe, and
    // then closes the pipe, which ends the helper.
    let (ended, ()) = futures::join!(
        process_end::all_end(running, Instant::now() + CLOSE_DEADLINE),
        async { drop(input) }
    );
    ended.unwrap();
    helper.wait().await.unwrap();
}

#[tokio::test]
async fn a_stalled_watchdog_fails_cleanup() {
    let profile = tempfile::tempdir().unwrap();
    let mut watchdog = Watchdog::over(profile.path()).unwrap();
    // Keep the pipe open so the watchdog cannot receive EOF.
    let input = watchdog.child.stdin.take().unwrap();
    let error = watchdog.fire(Duration::ZERO).await.unwrap_err();
    drop(input);
    assert_eq!(error.kind(), std::io::ErrorKind::TimedOut);
}

#[test]
fn a_command_that_times_out_names_its_method() {
    let error = CommandError {
        method: "Runtime.evaluate".to_string(),
        source: chromiumoxide::error::CdpError::Timeout,
    };
    assert_eq!(error.to_string(), "Runtime.evaluate: Request timed out.");
}

#[test]
fn each_page_has_a_browser_context_of_its_own_and_gives_it_back() {
    use chromiumoxide::cdp::browser_protocol::target::GetBrowserContextsParams;
    let (while_open, after) = tokio::runtime::Runtime::new()
        .unwrap()
        // A browser of its own: other tests open pages in the shared one.
        .block_on(with_chrome(
            &crate::render::fixture::folders(),
            Pages::OfHost,
            1.0,
            async |chrome| {
                let contexts = async || {
                    chrome
                        .browser
                        .execute(GetBrowserContextsParams::default())
                        .await
                        .unwrap()
                        .result
                        .browser_context_ids
                        .len()
                };
                // Each page counts the contexts once both pages are open.
                let (opened_first, first_open) = futures::channel::oneshot::channel::<()>();
                let (opened_second, second_open) = futures::channel::oneshot::channel::<()>();
                let (first, second) = futures::future::join(
                    chrome.with_page("first", async |_page| {
                        opened_first.send(()).unwrap();
                        second_open.await.unwrap();
                        Ok(contexts().await)
                    }),
                    chrome.with_page("second", async |_page| {
                        opened_second.send(()).unwrap();
                        first_open.await.unwrap();
                        Ok(contexts().await)
                    }),
                )
                .await;
                ((first.unwrap(), second.unwrap()), contexts().await)
            },
        ))
        .unwrap();
    // Both pages are open when each counts, and each has a context of its own.
    assert_eq!(while_open, (2, 2));
    assert_eq!(after, 0);
}

/// What needs a Mac: only Mac and iPhone boards download the pinned build, and
/// only an iPhone's draw at three pixels a point (bazel/rust_test.bzl).
#[cfg(target_os = "macos")]
mod needs_mac {
    use super::*;

    /// macOS reports a process's end through kqueue and Linux through a pidfd,
    /// so the cleanup's waits are checked on both.
    #[test]
    fn the_cleanup_waits_for_a_helper_to_end() {
        super::cleanup_waits_for_a_helper_that_ends_after_the_signal();
    }

    #[test]
    fn the_cleanup_reports_a_surviving_helper() {
        super::a_successful_signal_does_not_cover_a_surviving_helper();
    }

    /// macOS's `pkill` and `pgrep` fail on a command line that is not UTF-8
    /// only in a UTF-8 locale, which the test target sets (BUILD.bazel).
    fn assert_utf8_locale() {
        let locale = std::env::var("LC_ALL").unwrap();
        assert!(locale.ends_with(".UTF-8"), "{locale}");
    }

    #[test]
    fn the_cleanup_ends_its_browser_in_a_utf8_locale() {
        assert_utf8_locale();
        super::a_command_line_that_is_not_utf8_does_not_stop_the_cleanup();
    }

    #[test]
    fn the_cleanup_ends_a_browser_with_a_non_ascii_profile_path_in_a_utf8_locale() {
        assert_utf8_locale();
        super::the_cleanup_ends_a_browser_whose_profile_path_is_not_ascii();
    }

    /// macOS's `pkill` and `pgrep` read an expression with another library than
    /// Linux's, so the pattern is checked on both.
    #[test]
    fn the_cleanup_ends_a_browser_whose_profile_path_reads_as_an_expression() {
        super::the_cleanup_ends_a_browser_whose_profile_path_reads_as_an_expression();
    }

    #[test]
    fn the_cleanup_leaves_a_browser_whose_profile_path_starts_with_its_own() {
        super::the_cleanup_leaves_a_browser_whose_profile_path_starts_with_its_own();
    }

    #[tokio::test]
    async fn the_pinned_chrome_starts_from_the_cache() {
        with_chrome(
            &crate::render::fixture::folders(),
            Pages::OfHost,
            1.0,
            async |_| (),
        )
        .await
        .unwrap();
    }

    /// An iPhone's shots are three pixels a point, and a board drawn at that
    /// scale waits on frames (`board::redraw`), which Chrome draws only for a
    /// window of some size.
    #[tokio::test]
    async fn a_board_draws_at_three_pixels_a_point() {
        use crate::design::Frame;
        use crate::render::{board, fixture};
        let root = fixture::tree(&[("fixture.plain", "<x-dc><div>plain</div></x-dc>")]);
        let drawn = fixture::with_browser_at(root.path(), 3.0, async |server, chrome| {
            let url = server.board_url("fixture.plain");
            chrome
                .with_page_within(
                    "board fixture.plain",
                    Duration::from_secs(20),
                    async |page| {
                        board::render(page, "fixture.plain", &url, Frame { w: 300, h: 200 })
                            .await
                            .map(|rendered| rendered.png.len())
                            .map_err(|e| e.to_string())
                    },
                )
                .await
        })
        .await;
        assert!(drawn.is_ok(), "{drawn:?}");
    }
}

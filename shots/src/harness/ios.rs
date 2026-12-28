//! The files of the ios harness (harness.rs): the shots host app's half in
//! `host`, the UI-testing bundle's half in `tests`, and what both compile in
//! `shared`.

use super::{File, Harness, file};

/// The selection the mac and ios harnesses share, which the written folder
/// keeps with the files both ios targets compile.
const SELECTION: File = (
    "shared/ShotSelection.swift",
    include_str!("../../harness/swift/ShotSelection.swift"),
);

/// The part of a capture, which the mac and ios harnesses share, and which
/// the written folder keeps with the files both ios targets compile.
const PART: File = (
    "shared/ShotPart.swift",
    include_str!("../../harness/swift/ShotPart.swift"),
);

/// The scenes a capture failed to take, which the mac and ios harnesses
/// share, and which the written folder keeps with the files both ios targets
/// compile.
const FAILURES: File = (
    "shared/SceneFailures.swift",
    include_str!("../../harness/swift/SceneFailures.swift"),
);

/// A wait's readings at the run loop's idles, which the mac and ios harnesses
/// share, and which the written folder keeps with the files both ios targets
/// compile.
const IDLE_READINGS: File = (
    "shared/IdleReadings.swift",
    include_str!("../../harness/swift/IdleReadings.swift"),
);

pub(crate) static IOS: Harness = Harness {
    bundle: &[
        file!("ios", "host/ShotBoardSizes.swift"),
        file!("ios", "host/ShotCaret.swift"),
        file!("ios", "host/ShotHost.swift"),
        file!("ios", "host/ShotKeyboard.swift"),
        file!("ios", "host/ShotLook.swift"),
        file!("ios", "host/ShotMark.swift"),
        file!("ios", "host/ShotNext.swift"),
        file!("ios", "host/ShotRenderer.swift"),
        file!("ios", "host/ShotScene.swift"),
        file!("ios", "host/ShotMaterial.swift"),
        file!("ios", "host/ShotVoiceOver.swift"),
        file!("ios", "host/Wait.swift"),
        file!("ios", "shared/HangGuard.swift"),
        IDLE_READINGS,
        FAILURES,
        file!("ios", "shared/ShotError.swift"),
        file!("ios", "shared/ShotLaunch.swift"),
        PART,
        file!("ios", "shared/ShotRequest.swift"),
        file!("ios", "shared/ShotTextLinks.swift"),
        file!("ios", "shared/ShotTouch.swift"),
        SELECTION,
        file!("ios", "tests/ShotElementList.swift"),
        file!("ios", "tests/ShotRunner.swift"),
    ],
};

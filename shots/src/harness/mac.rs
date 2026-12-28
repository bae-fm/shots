//! The files of the mac harness (harness.rs).

use super::{File, Harness, file};

/// The selection the mac and ios harnesses share.
const SELECTION: File = (
    "ShotSelection.swift",
    include_str!("../../harness/swift/ShotSelection.swift"),
);

/// The part of a capture, which the mac and ios harnesses share.
const PART: File = (
    "ShotPart.swift",
    include_str!("../../harness/swift/ShotPart.swift"),
);

/// The scenes a capture failed to take, which the mac and ios harnesses share.
const FAILURES: File = (
    "SceneFailures.swift",
    include_str!("../../harness/swift/SceneFailures.swift"),
);

/// A wait's readings at the run loop's idles, which the mac and ios harnesses
/// share.
const IDLE_READINGS: File = (
    "IdleReadings.swift",
    include_str!("../../harness/swift/IdleReadings.swift"),
);

pub(crate) static MAC: Harness = Harness {
    bundle: &[
        file!("mac", "AccessibilityTree.swift"),
        file!("mac", "EventDrop.swift"),
        file!("mac", "FocusHolder.swift"),
        file!("mac", "HangGuard.swift"),
        IDLE_READINGS,
        file!("mac", "KeyAppearance.swift"),
        file!("mac", "KeyLossDrop.swift"),
        file!("mac", "LoadedFunction.swift"),
        file!("mac", "MacPointer.swift"),
        file!("mac", "MacWindowServer.swift"),
        file!("mac", "NSScreen+ShotDisplayNumber.swift"),
        file!("mac", "NSView+Descendants.swift"),
        file!("mac", "PersonInputDrop.swift"),
        file!("mac", "PictureText.swift"),
        file!("mac", "ReadMark.swift"),
        file!("mac", "RefusedPictures.swift"),
        file!("mac", "ShotAccent.swift"),
        file!("mac", "ShotBackdrop.swift"),
        file!("mac", "ShotBoardSizes.swift"),
        file!("mac", "ShotCaret.swift"),
        file!("mac", "ShotDisplay.swift"),
        file!("mac", "ShotElementList.swift"),
        file!("mac", "ShotError.swift"),
        file!("mac", "ShotForeground.swift"),
        file!("mac", "ShotImage.swift"),
        file!("mac", "ShotLog.swift"),
        file!("mac", "ShotLook.swift"),
        FAILURES,
        PART,
        file!("mac", "ShotRenderer+Window.swift"),
        file!("mac", "ShotRenderer.swift"),
        file!("mac", "ShotRequest.swift"),
        file!("mac", "ShotRunner.swift"),
        file!("mac", "ShotScene.swift"),
        SELECTION,
        file!("mac", "ShotWindowState.swift"),
        file!("mac", "TypingField.swift"),
        file!("mac", "Wait.swift"),
    ],
};

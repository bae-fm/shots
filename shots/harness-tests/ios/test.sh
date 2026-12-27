#!/usr/bin/env bash
# Runs the tests of the iOS shots harness on the booted simulator whose id is
# in BUILDS_SIMULATOR:
#
#   BUILDS_SIMULATOR=<id> shots/harness-tests/ios/test.sh
#
# The project is generated from project.yml into .build, with Xcode's derived
# data beside it.
set -euo pipefail

if [[ -z "${BUILDS_SIMULATOR:-}" ]]; then
    echo "BUILDS_SIMULATOR names no simulator: set it to the id of a booted one." >&2
    exit 2
fi

cd "$(dirname "$0")"
mkdir -p .build
# .build is a link to the checkout's build root. Xcode reads the project's
# paths from where the project is, so XcodeGen writes them from there too.
BUILD="$(cd .build && pwd -P)"
xcodegen --quiet --spec project.yml --project "$BUILD"
xcodebuild test -project "$BUILD/ShotHarness.xcodeproj" \
    -scheme ShotHarness -derivedDataPath "$BUILD/derivedData" \
    -destination "id=$BUILDS_SIMULATOR" CODE_SIGNING_ALLOWED=NO

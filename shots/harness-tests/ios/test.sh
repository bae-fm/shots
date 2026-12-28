#!/usr/bin/env bash
# Runs the tests of the iOS harness's own code: `builds-next bazel test
# //:ios_harness_tests`. They run in the booted simulator whose id is in
# BUILDS_SIMULATOR, which `builds-next` lends to the test, and fail without
# one. XcodeGen makes the project from project.yml in the test's temporary
# folder, with Xcode's derived data beside it. One test runs with
# --test_arg=-only-testing:ShotHarnessTests/ShotRunnerTests/<test>.
set -euo pipefail

if [[ -z "${BUILDS_SIMULATOR:-}" ]]; then
    echo "BUILDS_SIMULATOR names no simulator: run the test with" >&2
    echo "builds-next bazel test //:ios_harness_tests, which lends it one." >&2
    exit 2
fi

generator="$PWD/$XCODEGEN"
# Xcode reads the project's paths from the folder that the project is in, so
# XcodeGen needs that folder's own path, with no link in it.
build="$(cd "$TEST_TMPDIR" && pwd -P)"
cd shots/harness-tests/ios
"$generator" --quiet --spec project.yml --project "$build"
exec xcodebuild test -project "$build/ShotHarness.xcodeproj" \
    -scheme ShotHarness -derivedDataPath "$build/derivedData" \
    -destination "id=$BUILDS_SIMULATOR" CODE_SIGNING_ALLOWED=NO "$@"

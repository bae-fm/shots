#!/usr/bin/env bash
# Runs the tests of the Mac harness's own code (shots/Package.swift) with
# SwiftPM: `bazel test //:mac_harness_tests`. The window tests draw on the
# virtual display that the display worker leases the test and names in
# BUILDS_DISPLAY, and fail without one. SwiftPM writes its build, caches and
# settings in the test's temporary folder.
set -euo pipefail

if [[ -z "${BUILDS_DISPLAY:-}" ]]; then
    echo "BUILDS_DISPLAY names no display: run the test with bazel test," >&2
    echo "whose display worker leases one." >&2
    exit 2
fi

scratch="$TEST_TMPDIR/swiftpm"
mkdir -p "$scratch"
export HOME="$scratch/home"
mkdir -p "$HOME"
exec swift test \
    --package-path shots \
    --scratch-path "$scratch/build" \
    --cache-path "$scratch/cache" \
    --config-path "$scratch/config" \
    --security-path "$scratch/security" \
    --disable-sandbox \
    "$@"

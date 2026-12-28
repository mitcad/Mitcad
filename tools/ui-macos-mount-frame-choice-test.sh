#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/MountCommands.cpp app/library/MountFrames.cpp
# check-all sources: core/model/src/document/mount_choice.rs core/model/src/document/mount_ends.rs
# check-all sources: core/model-api/src/mounts.rs tools/cli
# Place Component's Mount Frame on Automatic takes the end that fits
# (mitcad#7310) on macOS, through the test driver
# (tools/ui-scripts/mount-frame-choice.mitcad-ui, the same script as the
# Linux test's), with a library of one synthetic fitting made here and
# fetched from a local git repository: its threaded end in a tapped collar
# whose outer edge is clicked, its press end on a pipe, a frame by hand kept
# until Automatic, Place one undo step.
# Usage: tools/ui-macos-mount-frame-choice-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-mount-frame-choice}"
UI_TIMEOUT=300
# A folder of its own for each run (a version is tagged once).
files=$(mktemp -d "$UI_OUT/files.XXXXXX") || exit 1
export MITCAD_LIBRARIES_DIR=$files/cache
lib=$files/test-fittings
g() { git -C "$1" -c user.name=T -c user.email=t@example.invalid "${@:2}" > /dev/null; }
setup() {
  "$2" library init "$lib" --id test-fittings --name "Test fittings" --license MIT &&
    "$2" run "$here/ui-scripts/mount-frame-choice-fitting.json" --save "$files/fitting.mitcad" &&
    "$2" library add "$lib" "$files/fitting.mitcad" --id fitting --name Fitting --category fittings &&
    g "$lib" add -A && g "$lib" commit -q -m 'Test design' && g "$lib" tag v1.0.0 &&
    "$2" library fetch "$lib" &&
    "$2" run "$here/ui-scripts/mount-frame-choice.json" --save "$files/mount-frame-choice.mitcad"
}
setup "$1" "$2" > "$UI_OUT/setup.log" 2>&1 || {
  cat "$UI_OUT/setup.log" >&2
  exit 1
}
MITCAD_TEST_STEP_MS=70 MITCAD_TEST_INPUT=$here/ui-scripts/mount-frame-choice.mitcad-ui \
  ui_run_app mount-frame-choice --ui=qt --no-recovery --no-mcp --open "$files/mount-frame-choice.mitcad"
ui_expect_log 'by its frame end_b on Elbow:1' 'the threaded end in the thread'
ui_expect_log 'by its frame end_a on Pipe:1' 'the press end on the pipe'
ui_expect_log 'TestDriver: done' 'each place got the end that fits it, a frame by hand stayed'
ui_expect_no_log '^TestDriver: FAIL' 'no failed driver assertion'
[ "$UI_FAILURES" = 0 ] || exit 1

#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Content added while Isolate is on (mitcad#4050, Cloud #1527) on macOS,
# through the test driver: the shared steps
# tools/ui-scripts/isolated-insert.mitcad-ui (also run by
# tools/ui-isolated-insert-test.sh and tools/ui-windows-isolated-insert-test.ps1)
# on the design and the download mitcad-cli makes
# (tools/ui-scripts/hidden-parent-insert.json and isolated-insert-part.json).
# Fairlead:1 isolated and the root active, Component from Web's test
# command brings the download in as a new component of the root: it joins
# the isolation in the insert's undo step and the status bar says so; after
# OK in Move/Copy the note is said again and the new component is drawn.
# Usage: tools/ui-macos-isolated-insert-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-isolated-insert}"
UI_TIMEOUT=240
files=$UI_OUT/files
mkdir -p "$files"
cli=$(cd "$(dirname "$2")" && pwd)/$(basename "$2")
sed "s|@STEP@|$files/PB300_mount.step|" "$here/ui-scripts/isolated-insert-part.json" > "$files/part.json"
{ "$cli" run "$files/part.json" &&
  "$cli" run "$here/ui-scripts/hidden-parent-insert.json" --save "$files/fairlead.mitcad"; } \
  > "$UI_OUT/setup.log" 2>&1 || {
  cat "$UI_OUT/setup.log" >&2
  exit 1
}
MITCAD_TEST_WORK=$files MITCAD_TEST_STEP_MS=70 \
  MITCAD_TEST_WEB_FILE=$files/PB300_mount.step MITCAD_WEB_DOWNLOADS_DIR=$files/downloads \
  MITCAD_TEST_INPUT=$here/ui-scripts/isolated-insert.mitcad-ui \
  ui_run_app isolated-insert --ui=qt --no-recovery --no-mcp --open "$files/fairlead.mitcad"
ui_expect_log 'Isolation joined: PB300_mount:1 \(by create_component\)' 'the new component joins the isolation'
ui_expect_log 'PB300_mount:1 was outside the isolation; added to it so the new component can be seen[.]' 'the status bar says so'
ui_expect_log 'TestDriver: done' 'inserting while Isolate is on'
ui_expect_no_log '^TestDriver: FAIL' 'no failed driver assertion'
[ "$UI_FAILURES" = 0 ] || exit 1

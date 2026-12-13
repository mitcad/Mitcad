#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Sketches of a component placed three times, made on an isolated
# occurrence (mitcad#4455, mitcad#4478, Cloud #1731), on macOS through the
# test driver: the shared steps
# tools/ui-scripts/isolated-occurrence-sketch.mitcad-ui (also run by
# tools/ui-isolated-occurrence-sketch-test.sh and
# tools/ui-windows-isolated-occurrence-sketch-test.ps1) on the design
# mitcad-cli makes (tools/ui-scripts/isolated-occurrence-sketch.json).
# Bolt:2 isolated, a sketch on its box and one on Bolt's XZ origin plane,
# which is drawn at Bolt:2: both stay drawn there after Finish Sketch,
# Unisolate, and Save, close and Open, and Edit Sketch edits the second
# there.
# Usage: tools/ui-macos-isolated-occurrence-sketch-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-isolated-occurrence-sketch}"
UI_TIMEOUT=300
files=$UI_OUT/files
mkdir -p "$files"
cli=$(cd "$(dirname "$2")" && pwd)/$(basename "$2")
"$cli" run "$here/ui-scripts/isolated-occurrence-sketch.json" --save "$files/bolts.mitcad" \
  > "$UI_OUT/setup.log" 2>&1 || {
  cat "$UI_OUT/setup.log" >&2
  exit 1
}
MITCAD_TEST_WORK=$files MITCAD_TEST_STEP_MS=70 MITCAD_LOG_PICKS=1 \
  MITCAD_TEST_INPUT=$here/ui-scripts/isolated-occurrence-sketch.mitcad-ui \
  ui_run_app isolated-occurrence-sketch --ui=qt --no-recovery --no-mcp --open "$files/bolts.mitcad"
ui_expect_log 'Sketches placed: F2 at O2' 'the finished sketch drawn on the isolated occurrence'
ui_expect_log "Origin drawn: Bolt's at O2, the root's pale" 'the origin drawn on the isolated occurrence'
ui_expect_log 'Sketch Sketch2 kept at O2' 'the origin-plane sketch kept where it was made'
ui_expect_log 'TestDriver: done' 'the sketches drawn and edited on the isolated occurrence, also after Open'
ui_expect_no_log '^TestDriver: FAIL' 'no failed driver assertion'
[ "$UI_FAILURES" = 0 ] || exit 1

#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SurfaceCommands.cpp app/framework/CommandSession.cpp app/framework/OpeningEdges.cpp
# check-all sources: app/framework/TestDriver.cpp core/model/src/features/extend_surface.rs
# check-all sources: core/model/src/features/geom_ref.rs geometry/src/surface_offsets.cpp tools/cli
# check-all sources: tools/ui-scripts/extend-setback-to.json tools/ui-scripts/extend-setback-to.mitcad-ui
# check-all sources: tools/ui-scripts/extend-setback-to-check.json tools/ui-scripts/extend-setback-to-reopen.mitcad-ui
# check-all sources: tools/ui-scripts/extend-setback-to-reopen-check.json
# Extend's negative Distance and its Extent To Object (mitcad#3735, the
# panel of mitcad#3666) through the real UI: the shared input scripts
# tools/ui-scripts/extend-setback-to.mitcad-ui and
# extend-setback-to-reopen.mitcad-ui (also run by
# tools/ui-windows-extend-setback-to-test.ps1 and
# tools/ui-macos-extend-setback-to-test.sh) on a surface wall, a sketch in
# its plane and a block under it that mitcad-cli makes
# (tools/ui-scripts/extend-setback-to.json):
#   - Distance -5 on the wall's top edge sets it back (preview and OK);
#   - To Object up to a sketch curve lying exactly on the wall's
#     continuation, then, edited, up to the block's top face; the block
#     moved by a parameter and the wall follows it;
#   - a curve beside the continuation refused in words, OK off;
#   - saved (checked by extend-setback-to-check.json), opened again: both
#     extends load their extent, the block moved again and the wall follows
#     it, saved (extend-setback-to-reopen-check.json).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-extend-setback-to-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-extend-setback-to.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
design=$work/extend-setback-to.mitcad
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_STEP_MS=100
"$cli" run "$here/ui-scripts/extend-setback-to.json" --save "$design" > "$work/cli.log" 2>&1 || {
  cat "$work/cli.log"
  ui_fail 'mitcad-cli: the design'
}
ui_start_display

# run_phase <script> <check>: one of the shared scripts on the design, then
# the saved design checked by mitcad-cli.
run_phase() {
  export MITCAD_TEST_INPUT=$here/ui-scripts/$1.mitcad-ui
  ui_start_app --ui=qt --no-mcp --open "$design"
  for _ in $(seq 1 1500); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$1: driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$1: the shared steps"
  "$cli" run "$here/ui-scripts/$2.json" --open "$design" > "$work/$2.log" 2>&1 || {
    cat "$work/$2.log"
    ui_fail "$1: the saved design does not pass $2.json"
  }
  echo "ok   $1: the saved design passes $2.json"
}

run_phase extend-setback-to extend-setback-to-check
ui_expect_log 'Added Extend as F7' 'a negative Distance sets the top edge back'
ui_expect_log 'Added Extend as F8' 'To Object runs the bottom edge up to a sketch curve'
ui_expect_log 'Edited F8' "edited, it runs up to the block's face"
ui_expect_log 'does not meet the continuation of the surface' 'a target beside the continuation is refused in words'
run_phase extend-setback-to-reopen extend-setback-to-reopen-check
ui_finish 'UI Extend setback and To Object'

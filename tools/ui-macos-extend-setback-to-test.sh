#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SurfaceCommands.cpp app/framework/CommandSession.cpp app/framework/TestDriver.cpp
# check-all sources: core/model/src/features/extend_surface.rs geometry/src/surface_offsets.cpp tools/cli
# check-all sources: tools/ui-scripts/extend-setback-to.json tools/ui-scripts/extend-setback-to.mitcad-ui
# check-all sources: tools/ui-scripts/extend-setback-to-check.json tools/ui-scripts/extend-setback-to-reopen.mitcad-ui
# check-all sources: tools/ui-scripts/extend-setback-to-reopen-check.json
# Extend's negative Distance and its Extent To Object (mitcad#3735): the
# shared input scripts tools/ui-scripts/extend-setback-to.mitcad-ui and
# extend-setback-to-reopen.mitcad-ui of tools/ui-extend-setback-to-test.sh
# in the Qt frontend, on the design mitcad-cli makes
# (tools/ui-scripts/extend-setback-to.json): a setback of a surface's edge,
# To Object up to a sketch curve and, edited, up to a face, the target
# moved, an invalid target refused in words, saved and opened again; each
# saved design checked by mitcad-cli.
# Usage: tools/ui-macos-extend-setback-to-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-extend-setback-to}"
UI_TIMEOUT=300
mkdir -p "$UI_OUT/files"
design=$UI_OUT/files/extend-setback-to.mitcad
"$2" run "$here/ui-scripts/extend-setback-to.json" --save "$design" > "$UI_OUT/setup.log" 2>&1 || {
  cat "$UI_OUT/setup.log" >&2
  exit 1
}
for phase in extend-setback-to extend-setback-to-reopen; do
  MITCAD_TEST_WORK=$UI_OUT/files MITCAD_TEST_STEP_MS=100 \
    MITCAD_TEST_INPUT=$here/ui-scripts/$phase.mitcad-ui \
    ui_run_app "$phase" --ui=qt --no-recovery --no-mcp --open "$design"
  ui_expect_log 'TestDriver: done' "$phase: the shared steps"
  ui_expect_no_log '^TestDriver: FAIL' "$phase: no failed driver assertion"
  if [ "$phase" = extend-setback-to ]; then
    ui_expect_log '^Added Extend as F7$' 'a negative Distance sets the top edge back'
    ui_expect_log '^Added Extend as F8$' 'To Object runs the bottom edge up to a sketch curve'
    ui_expect_log '^Edited F8' "edited, it runs up to the block's face"
    ui_expect_log 'does not meet the continuation of the surface' 'a target beside the continuation is refused in words'
  fi
  [ "$UI_FAILURES" = 0 ] || exit 1
  check=extend-setback-to-check
  [ "$phase" = extend-setback-to ] || check=extend-setback-to-reopen-check
  if "$2" run "$here/ui-scripts/$check.json" --open "$design" > "$UI_OUT/$check.log" 2>&1; then
    ui_pass "$phase: the saved design ($check.json)"
  else
    cat "$UI_OUT/$check.log" >&2
    ui_fail "$phase: the saved design ($check.json)"
    exit 1
  fi
done
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt Extend setback and To Object'

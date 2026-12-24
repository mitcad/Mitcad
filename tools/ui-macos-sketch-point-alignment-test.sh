#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch app/framework/TestDriver.cpp tools/cli
# check-all sources: core/sketch core/solver core/model-api/src/sketch.rs
# check-all sources: tools/ui-scripts/sketch-point-alignment.mitcad-ui tools/ui-scripts/sketch-point-alignment.json
# Resting the pointer on a sketch point acquires it while the Sketch
# Palette's Snap to point alignment is on, and a drawing tool snaps level
# or plumb with it and to where two acquired points' guides cross
# (mitcad#4282, mitcad#5755) in the Qt frontend on macOS (mitcad#5775): the
# shared steps tools/ui-scripts/sketch-point-alignment.mitcad-ui on the
# design mitcad-cli makes (tools/ui-scripts/sketch-point-alignment.json): a
# circle's centre plumb with a line's end gets Vertical; a rectangle's
# corner where two points' guides cross gets Horizontal and Vertical; with
# the setting off nothing is acquired; a line's midpoint is acquired and a
# corner held plumb with it follows the line; guides shown without
# snapping, snapping without constraints, a third point, a repeat rest and
# Esc. As tools/ui-sketch-point-alignment-test.sh (Linux) and
# tools/ui-windows-sketch-point-alignment-test.ps1 (Windows).
# Usage: bash tools/ui-macos-sketch-point-alignment-test.sh <app> <mitcad-cli> [out directory]
set -u
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ $# -lt 2 ] || [ $# -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [out directory]" >&2
  exit 2
fi
cli=$2
ui_init "$1" "${3:-ui-macos-sketch-point-alignment}"
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/sketch-point-alignment.json" --save "$MITCAD_TEST_WORK/points.mitcad" \
  > "$UI_OUT/setup.log" 2>&1 || { cat "$UI_OUT/setup.log" >&2; exit 1; }
UI_TIMEOUT=240
MITCAD_TEST_INPUT=$here/ui-scripts/sketch-point-alignment.mitcad-ui \
  ui_run_app sketch-point-alignment --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/points.mitcad"
ui_expect_log ' p3 \(alignment\)' 'a circle centre plumb with a line end gets Vertical'
ui_expect_log ' p4 \(alignment\)' 'a rectangle corner level with a point gets Horizontal'
ui_expect_log ' c1:mid \(alignment\)' 'a rectangle corner plumb with a line midpoint gets Vertical'
ui_expect_log 'Alignment guides shown without snapping: plumb with c1:mid' 'guides shown without snapping'
ui_expect_log 'TestDriver: done' 'points acquired, aligned to and turned off'
ui_expect_no_log 'TestDriver: FAIL|OCCT view event failed' 'all assertions passed'
if [ "$UI_FAILURES" -gt 0 ]; then
  echo "FAIL: sketch point alignment; evidence in $UI_OUT"
  exit 1
fi
echo "PASS: sketch point alignment; evidence in $UI_OUT"

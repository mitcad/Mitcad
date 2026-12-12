#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/framework/Cursors.cpp app/framework/Cursors.hpp
# check-all sources: app/view/PointerPreference.cpp app/view/ViewController.cpp app/framework/TestDriver.cpp
# check-all sources: tools/ui-scripts/high-contrast-pointer.mitcad-ui tools/ui-scripts/sketch-halo-face.json tools/cli
# Preferences › Display › High-contrast pointer on macOS (mitcad#3368, the
# sketch pen of mitcad#3609; Sketch pen pointer and Sketch precision cross
# off by default and turned on in the script, mitcad#4442): the
# shared input script of tools/ui-high-contrast-pointer-test.sh at the
# screen's own device pixel ratio (2 on a Retina display), through the
# real UI, Preferences being the Settings window. The arrow's picture is
# checked against the ratio from the log: 24 x 24 logical pixels, its
# device pixels 24 times the ratio, the hot spot at its tip (2,2).
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -ne 3 ]; then
  echo 'usage: ui-macos-high-contrast-pointer-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=300
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/sketch-halo-face.json" --save "$MITCAD_TEST_WORK/halo-face.mitcad" || exit 1
# Preferences is the Settings window here (no OK): Cmd+W closes it.
export MITCAD_TEST_PREFERENCES_DONE=ctrl+w
MITCAD_TEST_INPUT=$here/ui-scripts/high-contrast-pointer.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app high-contrast-pointer --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/halo-face.mitcad"
ui_expect_log '^Preferences: high-contrast pointer on$' 'the preference saved on'
# Sketch pen pointer and Sketch precision cross off by default
# (mitcad#4442): the high-contrast arrow in the Line tool first.
ui_expect_log '^Sketch cursor: arrow, icon line, high contrast$' 'the high-contrast arrow in the Line tool by default'
ui_expect_log '^Sketch cursor: bitmap 32x32, hot spot 10,10, ratio [0-9.]+, icon line, high contrast$' \
  'the high-contrast cross in the Line tool, the same hot spot'
ui_expect_log '^Preferences: high-contrast pointer off$' 'the preference saved off'
ui_expect_log '^Sketch cursor: bitmap 32x32, hot spot 10,10, ratio [0-9.]+, icon line$' 'the plain cross again'
# "3D view cursor: high-contrast arrow, hot spot 2,2, 24x24, ratio <r>,
# <w>x<h> device pixels": drawn at the screen's ratio.
arrows=$(grep -E '^3D view cursor: high-contrast arrow, ' "$UI_LOG_FILE")
[ -n "$arrows" ] || ui_fail 'no high-contrast arrow logged'
bad=$(sed -n 's/^3D view cursor: high-contrast arrow, hot spot \([0-9]*\),\([0-9]*\), 24x24, ratio \([0-9.]*\), \([0-9]*\)x\([0-9]*\) device pixels$/\1 \2 \3 \4 \5/p' \
  <<< "$arrows" | awk '{ s = 24 * $3; if ($1 != 2 || $2 != 2 || ($4 - s) ^ 2 > 1 || $4 != $5) print }')
[ -z "$bad" ] || ui_fail "the arrow not drawn at the screen's ratio: $bad"
echo "ok   the arrow drawn at the screen's ratio: $(head -1 <<< "$arrows")"
# The sketch editor's idle pen (mitcad#3609): "Sketch cursor: pen, hot spot
# 2,21, 24x24, ratio <r>, <w>x<h> device pixels" (", high contrast" with
# the preference), drawn at the screen's ratio with either contrast.
ui_expect_log '^Sketch cursor: pen, hot spot 2,21, 24x24, ratio [0-9.]+, [0-9]+x[0-9]+ device pixels, high contrast$' \
  'the high-contrast pen in the edited sketch'
ui_expect_log '^Sketch cursor: pen, hot spot 2,21, 24x24, ratio [0-9.]+, [0-9]+x[0-9]+ device pixels$' \
  'the plain pen with the preference off'
pens=$(grep -E '^Sketch cursor: pen, ' "$UI_LOG_FILE")
bad=$(sed -n 's/^Sketch cursor: pen, hot spot 2,21, 24x24, ratio \([0-9.]*\), \([0-9]*\)x\([0-9]*\) device pixels.*$/\1 \2 \3/p' \
  <<< "$pens" | awk '{ s = 24 * $1; if (($2 - s) ^ 2 > 1 || $2 != $3) print }')
[ -z "$bad" ] || ui_fail "the pen not drawn at the screen's ratio: $bad"
ui_expect_log '^Sketch cursor: arrow$' "the system's arrow after Finish Sketch"
ui_expect_log '^TestDriver: done' 'on, a click, the pen, the Line tool, off'
ui_expect_no_log 'TestDriver: FAIL' 'no failed step'
[ "$UI_FAILURES" = 0 ] || exit 1
echo "PASS: High-contrast pointer on macOS"

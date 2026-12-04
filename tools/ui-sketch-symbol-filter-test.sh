#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/SketchPalette.cpp app/sketch/PaletteSymbolFilter.cpp app/sketch/SymbolFilter.cpp
# check-all sources: app/sketch/SketchOverlay.cpp app/sketch/SketchController.cpp app/MainWindow.cpp
# check-all sources: app/framework/TestDriver.cpp core/sketch tools/cli
# check-all sources: tools/ui-scripts/sketch-symbol-filter.mitcad-ui tools/ui-scripts/sketch-symbol-filter.json
# The Sketch Palette's filter of constraint symbols and projected geometry
# (mitcad#3239, GitHub mitcad/Mitcad#1104) through the real UI, the input
# script tools/ui-scripts/sketch-symbol-filter.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/sketch-symbol-filter.json): Filter
# lists the sketch's six symbol types A to Z with Fix among them; Select
# All, Deselect All and single choices change before OK applies them; the
# chosen symbols alone are drawn and picked, the projected line hidden and
# not picked; Remove Filter shows everything again and Filter offers the
# last choices; none chosen hides every symbol; Show constraints still
# hides and shows them; the next edit starts without the filter. The
# screenshots (sketch-symbol-filter-on.png, sketch-symbol-filter-none.png)
# show the filtered sketch.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-symbol-filter-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-sketch-symbol-filter.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=${MITCAD_UI_LOG_DIR:-$WORK}
export MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-symbol-filter.mitcad-ui
"$CLI" run "$here/ui-scripts/sketch-symbol-filter.json" --save "$WORK/symbol-filter.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --chrome=floating --open "$WORK/symbol-filter.mitcad"
for _ in $(seq 1 1500); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'sketch symbol filter driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Palette symbol filter opened: Coincident (x), Equal (x), Fix (x), Horizontal (x), Parallel (x), Perpendicular (x)' \
  'Filter lists the types A to Z, Fix among them'
ui_expect_log 'Sketch symbol filter: on; hidden: coincident, equal, horizontal, perpendicular; projected geometry hidden' \
  'OK applies the chosen types and hides the projected geometry'
ui_expect_log 'Sketch symbols drawn: fix 2, parallel 2' 'only the chosen symbols are drawn'
ui_expect_log 'Sketch symbols drawn: none' 'none chosen hides every symbol'
ui_expect_log 'Sketch symbol filter: off' 'Remove Filter shows everything again'
ui_expect_log 'TestDriver: done' 'the symbol filter in the Sketch Palette'
ui_finish 'UI sketch symbol filter'

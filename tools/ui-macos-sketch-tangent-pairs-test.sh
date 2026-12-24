#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/SymbolHover.cpp app/sketch/SketchOverlay.cpp app/sketch/SketchHoverReveal.cpp
# check-all sources: app/sketch/GlyphRows.cpp app/sketch/PaletteSymbolFilter.cpp app/framework/TestDriverSketch.cpp
# check-all sources: core/sketch tools/cli
# check-all sources: tools/ui-scripts/sketch-tangent-pairs.mitcad-ui tools/ui-scripts/sketch-tangent-pairs.json
# check-all sources: tools/ui-scripts/sketch-tangent-pairs-view.mitcad-ui tools/ui-scripts/sketch-tangent-pairs-view.json
# A Tangent between two curves shows a symbol beside each of them
# (mitcad#5894, mitcad#6164) in the Qt frontend on macOS, in the Floating
# and the Docked layout: the shared steps of the Linux tests,
# tools/ui-scripts/sketch-tangent-pairs.mitcad-ui (both creation orders,
# picks, hover, Delete and Undo, the reveal while the symbols are hidden;
# tools/ui-sketch-tangent-pairs-test.sh) and
# tools/ui-scripts/sketch-tangent-pairs-view.mitcad-ui (the Filter, the
# zoom, a crowded row, circles that show other Tangents, saving and opening
# again; tools/ui-sketch-tangent-pairs-view-test.sh), each on the design
# mitcad-cli makes from the .json of its name.
# Usage: bash tools/ui-macos-sketch-tangent-pairs-test.sh <app> <mitcad-cli> [out directory]
set -u
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ $# -lt 2 ] || [ $# -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [out directory]" >&2
  exit 2
fi
cli=$2
ui_init "$1" "${3:-ui-macos-sketch-tangent-pairs}"
UI_TIMEOUT=240
export MITCAD_TEST_REVEAL_MS=1500 MITCAD_TEST_REVEAL_LINGER_MS=5000

# The view script's scales are per device pixel: it runs at a pixel ratio
# of 1, whatever the screen's (as tools/ui-macos-pick-test.sh sets it).
printf 'expect-viewport\n' > "$UI_OUT/scale.mitcad-ui"
QT_SCALE_FACTOR=1 MITCAD_TEST_INPUT=$UI_OUT/scale.mitcad-ui \
  ui_run_app scale --ui=qt --no-recovery --no-mcp
ui_expect_log 'TestDriver: done' 'viewport ratio discovered'
base=$(sed -n 's/.*framebuffer [0-9]*x[0-9]*, scale \([0-9.]*\);.*/\1/p' "$UI_LOG_FILE" | tail -1)
[ -n "$base" ] || { echo 'FAIL: no viewport scale'; exit 1; }
one=$(awk -v base="$base" 'BEGIN { print 1/base }')

# run <script> <design> <chrome> <QT_SCALE_FACTOR>: the shared steps in that
# layout, on a design of their own (the view script saves it).
run() {
  local name=$1-$3
  local work=$UI_OUT/files-$1-$3
  echo "--- $name"
  mkdir -p "$work"
  "$cli" run "$here/ui-scripts/$1.json" --save "$work/$2.mitcad" > "$UI_OUT/setup-$name.log" 2>&1 || {
    cat "$UI_OUT/setup-$name.log" >&2
    echo "FAIL: mitcad-cli: the design ($name)"
    exit 1
  }
  MITCAD_TEST_WORK=$work MITCAD_TEST_INPUT=$here/ui-scripts/$1.mitcad-ui QT_SCALE_FACTOR=$4 \
    ui_run_app "$name" --ui=qt --no-recovery --no-mcp "--chrome=$3" --open "$work/$2.mitcad"
  ui_expect_log 'TestDriver: done' "every step passed ($name)"
  ui_expect_no_log '^TestDriver: FAIL' "no failed assertion ($name)"
  ui_expect_no_log 'OCCT view event failed' "no failed view event ($name)"
}

for chrome in floating docked; do
  run sketch-tangent-pairs tangent-pairs "$chrome" 1
  ui_expect_log 'Sketch symbol hover: k12 shows c4 c10 in #' "the arc's second Tangent symbol shows its own pair ($chrome)"
  ui_expect_log 'Sketch hover reveals c4: constraints k11 k12; ' "a rest on the arc reveals both Tangents ($chrome)"
  run sketch-tangent-pairs-view tangent-pairs-view "$chrome" "$one"
  ui_expect_log 'Sketch symbol filter: on; hidden: tangent; ' "the Filter left Tangent out and took it back ($chrome)"
  ui_expect_log 'Sketch compact row of c4 unfolded: k11 k12' "the arc's compact mark shows both Tangents ($chrome)"
  ui_expect_log ' on c16, c21' "a third Tangent between two circles that each show another's symbol ($chrome)"
done
if [ "$UI_FAILURES" -gt 0 ]; then
  echo "FAIL: sketch tangent pairs; evidence in $UI_OUT"
  exit 1
fi
echo "PASS: sketch tangent pairs; evidence in $UI_OUT"

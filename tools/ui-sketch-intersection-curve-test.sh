#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SweepCommands.cpp app/MainWindow.cpp app/framework/Command.hpp
# check-all sources: app/resources/layout/default.json app/framework/Ribbon.cpp app/framework/TestDriver.cpp
# check-all sources: core/model/src/features/intersection_curve.rs geometry/src/intersection_curve.cpp tools/cli
# check-all sources: tools/ui-scripts/sketch-intersection-curve.mitcad-ui tools/ui-scripts/sketch-intersection-curve.json
# check-all sources: tools/ui-scripts/sketch-intersection-curve-cancel.mitcad-ui
# check-all sources: tools/ui-scripts/sketch-intersection-curve-cancel.json
# Intersection Curve from the Sketch tab (mitcad#4713, GitHub
# mitcad/Mitcad#1621) through the real UI, the input script
# tools/ui-scripts/sketch-intersection-curve.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/sketch-intersection-curve.json: a half
# circle on XZ, a line on XY that crosses its reach and one that does not,
# a small circle on YZ), in the Floating and the Docked layout: in a narrow
# window (the toolbar's groups collapsed) only Intersection Curve of the
# features without profiles is available in the sketch, and Sketch ›
# Create › Project / Intersect › Intersection Curve finishes the sketch and
# opens the panel; curves that do not cross are refused in the model's
# words; the arc and the line make the linked curve of Sketch1 and Sketch2,
# drawn under Browser › Construction, a Sweep's path, following a move of
# the line. Then tools/ui-scripts/sketch-intersection-curve-cancel.mitcad-ui
# (Floating) on a design with the curve already made: Finish Sketch, slowed
# by MITCAD_TEST_RECOMPUTE_DELAY_MS, cancelled in its progress dialog keeps
# the sketch open and opens no panel.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-intersection-curve-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-sketch-intersection-curve.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
ui_start_display

# run NAME SCRIPT DESIGN [app arguments]: the script's steps in one layout,
# on a new copy of the design in a folder of its own.
run() {
  local name=$1 script=$2 design=$3
  shift 3
  echo "=== Sketch Intersection Curve, $name"
  local files=$work/$name
  mkdir -p "$files"
  export MITCAD_TEST_WORK=$files
  export MITCAD_TEST_INPUT=$here/ui-scripts/$script
  "$cli" run "$here/ui-scripts/$design" --save "$files/curve.mitcad" || exit 1
  ui_start_app --ui=qt --no-mcp "$@" --open "$files/curve.mitcad"
  for _ in $(seq 1 1500); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$name: the script's steps all passed"
}

# Not in the Docked twin, whose pass uses nothing this one leaves (mitcad#7779).
if ui_layout_pass floating; then
  run "Floating" sketch-intersection-curve.mitcad-ui sketch-intersection-curve.json --chrome=floating
  ui_expect_log 'Added intersection curve of 1 and 1 curve(s)' "Floating: the curve added from the Sketch entry"
fi
if ui_layout_part docked; then
  run "Docked" sketch-intersection-curve.mitcad-ui sketch-intersection-curve.json --chrome=docked
  ui_expect_log 'Added intersection curve of 1 and 1 curve(s)' "Docked: the curve added from the Sketch entry"
fi
# Not in the Docked twin, whose pass uses nothing these steps leave (mitcad#7779).
if ui_layout_pass floating; then
  # Each feature the timeline's move after the edited sketch computes takes
  # 8 s, so Finish Sketch shows its progress dialog to cancel. The move
  # evaluates one feature; with 2 s a loaded check's frame held the UI thread
  # until the job had ended, and the dialog had nothing left to cancel
  # (mitcad#5991). The cancel ends the delay at once.
  export MITCAD_TEST_RECOMPUTE_DELAY_MS=0,set_marker=8000
  run "Cancelled" sketch-intersection-curve-cancel.mitcad-ui sketch-intersection-curve-cancel.json --chrome=floating
  unset MITCAD_TEST_RECOMPUTE_DELAY_MS
  ui_expect_log 'Finish Sketch cancelled: Sketch1 stays open' "Cancelled: the sketch stays open, no panel"
fi
ui_finish 'UI sketch Intersection Curve'

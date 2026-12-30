#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/MainWindow.cpp app/MainWindowVisibility.cpp
# check-all sources: app/MainWindowSelection.cpp app/MainWindowOrigin.cpp app/PickContext.cpp
# check-all sources: app/framework/TestDriverViewPixels.cpp tools/cli
# check-all sources: tools/ui-scripts/sketch-plane-hover.mitcad-ui tools/ui-scripts/sketch-plane-hover.json
# Create Sketch marks the plane a click would take under the pointer
# (mitcad#3231, GitHub mitcad/Mitcad#820) through the real UI, the input
# script tools/ui-scripts/sketch-plane-hover.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/sketch-plane-hover.json), in the
# Floating and the Docked layout: with the origin planes at a size on the
# screen in the Corner style (as reported) XY, YZ and XZ are each marked
# under the pointer and a click there starts the sketch on the marked
# plane; at 60 mm the mark is drawn in the hover's colour in the view's
# frame; a face of the box beside the planes' squares, which are drawn over
# the bodies while the pick lasts (mitcad#4299), takes the hover with no
# plane marked; a ball the XZ plane runs through beside its square marks
# nothing and its click is refused; Esc ends the pick and the mark.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-plane-hover-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-sketch-plane-hover.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_LOG_PICKS=1
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-plane-hover.mitcad-ui
"$cli" run "$here/ui-scripts/sketch-plane-hover.json" --save "$work/plane-hover.mitcad" || exit 1
ui_start_display

# run_layout <layout>: the steps on a fresh copy of the design.
run_layout() {
  cp "$work/plane-hover.mitcad" "$work/plane-hover-$1.mitcad"
  ui_start_app --ui=qt --no-mcp "--chrome=$1" --open "$work/plane-hover-$1.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "sketch plane hover driver timed out ($1)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'View plane hover cue: plane xy' "XY marked under the pointer ($1)"
  ui_expect_log 'Sketch started on xz' "a click where XZ was marked starts the sketch on XZ ($1)"
  ui_expect_log 'Create Sketch: refused pick face ' "the ball over XZ refused, no plane through it ($1)"
  ui_expect_log 'TestDriver: done' "the plane Create Sketch takes is marked under the pointer ($1)"
}

run_layout floating
if ui_layout_part docked; then
  run_layout docked
fi
ui_finish 'UI Create Sketch plane hover'

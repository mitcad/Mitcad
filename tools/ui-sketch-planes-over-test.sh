#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/MainWindow.cpp app/MainWindowVisibility.cpp
# check-all sources: app/PickContext.cpp app/view/PickListView.cpp app/framework/TestDriverViewPixels.cpp tools/cli
# check-all sources: tools/ui-scripts/sketch-planes-over.mitcad-ui tools/ui-scripts/sketch-planes-over.json
# The origin planes drawn over the bodies while Create Sketch waits for a
# plane (mitcad#4299, GitHub mitcad/Mitcad#1376) through the real UI, the
# input script tools/ui-scripts/sketch-planes-over.mitcad-ui on the
# reported square tube that mitcad-cli makes
# (tools/ui-scripts/sketch-planes-over.json), in the Floating and the Docked
# layout, with the origin planes at their size on the screen in the Corner
# style (as reported): in the Home view XY, XZ and YZ are drawn in the
# layer over the tube and XY's mark shows over it; a click inside XY's
# square, where the tube's walls lie in front of it, starts the sketch on
# XY; a click on a face of the tube beside the squares starts it on that
# face; the pick list still offers a face under XY's square; Esc ends the
# pick and the planes are drawn as before.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-planes-over-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-sketch-planes-over.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_LOG_PICKS=1
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-planes-over.mitcad-ui
"$cli" run "$here/ui-scripts/sketch-planes-over.json" --save "$work/planes-over.mitcad" || exit 1
ui_start_display

# run_layout <layout>: the steps on a fresh copy of the design.
run_layout() {
  cp "$work/planes-over.mitcad" "$work/planes-over-$1.mitcad"
  ui_start_app --ui=qt --no-mcp "--chrome=$1" --open "$work/planes-over-$1.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "sketch planes over driver timed out ($1)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'View origin planes over the bodies: xy, xz, yz' "the origin planes drawn over the tube ($1)"
  ui_expect_log 'Pick priority: origin plane xy before a nearer item' "XY taken through the tube's walls ($1)"
  ui_expect_log 'Sketch started on xy' "a click inside XY's square starts the sketch on XY ($1)"
  ui_expect_log 'Sketch started on {"body":"F1.b0","face":"F1:' "a face beside the squares takes the sketch ($1)"
  ui_expect_log 'View origin planes over the bodies: off' "the planes drawn as before after the pick ($1)"
  ui_expect_log 'TestDriver: done' "the origin planes are drawn over the bodies for the pick ($1)"
}

run_layout floating
if ui_layout_part docked; then
  run_layout docked
fi
ui_finish 'UI Create Sketch origin planes over the bodies'

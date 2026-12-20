#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/PickContext.cpp app/PickContext.hpp app/OcctViewer.cpp app/framework/CommandSessionPreviewPicks.cpp
# check-all sources: app/commands/FilletCommands.cpp tools/cli
# check-all sources: tools/ui-scripts/pick-short-edges.mitcad-ui tools/ui-scripts/pick-short-edges.json
# check-all sources: tools/ui-scripts/pick-narrow-face.mitcad-ui tools/ui-scripts/pick-narrow-face.json
# Short thickness edges of a thin plate are picked one after another into
# Chamfer's and Fillet's Edges (mitcad#5463): a 2 mm plate with a notch
# (tools/ui-scripts/pick-short-edges.json, through mitcad-cli) in the
# isometric view zoomed so that a thickness edge is about 8 logical
# pixels long. A click 2 pixels beside each of three such edges, on the
# side face that runs from it, takes the edge, not the side face, whose
# long edges end within the same pixels; a click in the middle of a side
# face's strip still takes the face; OK chamfers and rounds the three
# (tools/ui-scripts/pick-short-edges.mitcad-ui). Then the narrow-face
# script tools/ui-scripts/pick-narrow-face.mitcad-ui (mitcad#29: the middle
# of a half-millimetre strip picks the face, also after it is selected) on
# tools/ui-scripts/pick-narrow-face.json. Both in the Floating layout, at
# device pixel ratio 1 and again at 1.5 (the reporter's).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-pick-short-edges-test.sh
set -uo pipefail
if [ -z "${PICK_SHORT_EDGES_RATIO:-}" ]; then
  PICK_SHORT_EDGES_RATIO=1 bash "$0" "$@" || exit 1
  PICK_SHORT_EDGES_RATIO=1.5 bash "$0" "$@"
  exit
fi
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
ratio=$PICK_SHORT_EDGES_RATIO
if [ "$ratio" != 1 ]; then
  # Not a whole number, so not UI_SCALE: the screen 1.5 times as large in
  # device pixels, the same 1600 x 1000 logical pixels. The clicks are the
  # test driver's own, in logical pixels.
  export QT_SCALE_FACTOR=$ratio UI_SCREEN_WIDTH=2400 UI_SCREEN_HEIGHT=1500
fi
# 0.2 mm per logical pixel, given to view-scale per device pixel.
MITCAD_TEST_EDGE_MM=$(awk -v ratio="$ratio" 'BEGIN { printf "%.6f", 0.2 / ratio }')
export MITCAD_TEST_EDGE_MM
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-pick-short-edges.XXXXXX") || exit 1
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
"$cli" run "$here/ui-scripts/pick-short-edges.json" --save "$work/pick-short-edges.mitcad" > "$work/setup.log" 2>&1 ||
  { cat "$work/setup.log" >&2; exit 1; }
"$cli" run "$here/ui-scripts/pick-narrow-face.json" --save "$work/narrow.mitcad" > "$work/narrow-setup.log" 2>&1 ||
  { cat "$work/narrow-setup.log" >&2; exit 1; }
ui_start_display

# run_script script design what: the input script on the design, waited for.
run_script() {
  export MITCAD_TEST_INPUT=$here/ui-scripts/$1
  ui_start_app --ui=qt --no-mcp --chrome=floating --open "$work/$2"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the $1 driver timed out (ratio $ratio)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  ui_expect_log 'TestDriver: done' "$3 (ratio $ratio)"
}

echo "--- short thickness edges, ratio $ratio"
run_script pick-short-edges.mitcad-ui pick-short-edges.mitcad \
  "three short thickness edges picked one after another into Chamfer and Fillet"
echo "--- narrow face, ratio $ratio"
run_script pick-narrow-face.mitcad-ui narrow.mitcad "the middle of a narrow face still picks the face"
ui_finish "UI short thickness edges before their side faces, narrow faces kept (ratio $ratio)"

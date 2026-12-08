#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/view/PickCloseUp.cpp app/view/PickCloseUpPlace.cpp app/view/PointPickCueView.cpp
# check-all sources: app/view/PickList.cpp app/view/PickListView.cpp app/view/Snapshot.cpp app/OcctViewer.cpp
# check-all sources: app/commands/MoveCommands.cpp app/framework/CommandSession.cpp
# check-all sources: app/framework/TestDriverOrbitCenter.cpp tools/cli
# check-all sources: tools/ui-scripts/move-point-close-up.mitcad-ui tools/ui-scripts/move-point-close-up.json
# check-all sources: tools/ui-scripts/move-point-close-up-look.mitcad-ui
# Move/Copy's point picks made visible on a converted mesh (mitcad#3544,
# mitcad#3738) on macOS, the shared scripts of
# tools/ui-move-point-close-up-test.sh in the Qt frontend:
# move-point-close-up.mitcad-ui in the Floating and the Docked layout (the
# point a click takes marked, the close-up's mark filling Origin Point, Esc
# closing both, the tip's corner moved onto the origin), then
# move-point-close-up-look.mitcad-ui on a light and on a dark view at the
# Mac's own device pixel ratio: the close-up's picture its size times the
# ratio, its marks at least 3:1 on the background; the pictures stay in
# <output>/files/look-<background>.
# Usage: tools/ui-macos-move-point-close-up-test.sh <app> <mitcad-cli> <output directory>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-move-point-close-up-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=300
work=$UI_OUT/files
mkdir -p "$work"
design=$work/move-point-close-up.mitcad
# In the work folder: the design's commands write and read tip.stl there.
(cd "$work" && "$cli" run "$here/ui-scripts/move-point-close-up.json" --save "$design") > "$UI_OUT/setup.log" 2>&1 || {
  cat "$UI_OUT/setup.log" >&2
  echo 'FAIL: the design was not made'
  exit 1
}

# run name script arguments...: one start of MitCad with a shared script.
run() {
  local name=$1 script=$2
  shift 2
  MITCAD_TEST_INPUT=$here/ui-scripts/$script MITCAD_TEST_STEP_MS=100 \
    ui_run_app "$name" --ui=qt --no-recovery --no-mcp "$@" --open "$design"
  ui_expect_log '^TestDriver: done' "$name: every step of the script"
  ui_expect_no_log 'TestDriver: FAIL' "$name: no failed step"
}

for layout in floating docked; do
  export MITCAD_TEST_WORK=$work/$layout
  mkdir -p "$MITCAD_TEST_WORK"
  run "move-point-close-up-$layout" move-point-close-up.mitcad-ui "--chrome=$layout"
done

for background in light dark; do
  export MITCAD_CLOSE_UP_BACKGROUND=$background
  export MITCAD_TEST_WORK=$work/look-$background
  mkdir -p "$MITCAD_TEST_WORK"
  run "move-point-close-up-look-$background" move-point-close-up-look.mitcad-ui --chrome=floating
  # The close-up's picture: its size times the run's ratio (one pixel of
  # rounding).
  line=$(grep -E '^Pick close-up picture: ' "$UI_LOG_FILE" | tail -n 1)
  if [[ $line =~ ^Pick\ close-up\ picture:\ ([0-9]+)x([0-9]+)\ px\ at\ ratio\ ([0-9.]+)\ for\ ([0-9]+)x([0-9]+),\ marks\ (#[0-9a-f]{6})\ at\ ([0-9.]+):1 ]]; then
    if awk -v pw="${BASH_REMATCH[1]}" -v ph="${BASH_REMATCH[2]}" -v r="${BASH_REMATCH[3]}" \
      -v cw="${BASH_REMATCH[4]}" -v ch="${BASH_REMATCH[5]}" \
      'BEGIN { d1 = pw - cw * r; d2 = ph - ch * r; exit !(d1 * d1 <= 1 && d2 * d2 <= 1) }'; then
      ui_pass "$background view: the close-up ${BASH_REMATCH[4]} px drawn from ${BASH_REMATCH[1]} px at ratio ${BASH_REMATCH[3]}, marks ${BASH_REMATCH[6]} at ${BASH_REMATCH[7]}:1"
    else
      ui_fail "$background view: the close-up's picture is not its size times the ratio: $line"
    fi
  else
    ui_fail "$background view: no close-up picture line"
  fi
  for shot in "close-up-$background-cue.png" "close-up-$background.png"; do
    if [ -s "$MITCAD_TEST_WORK/$shot" ]; then
      ui_pass "$background view: the picture $shot"
    else
      ui_fail "$background view: no picture $shot"
    fi
  done
done
[ "$UI_FAILURES" = 0 ] || exit 1
echo "PASS: Qt point picks in close-up (mitcad#3544, mitcad#3738); the pictures in $work"

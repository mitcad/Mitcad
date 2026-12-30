#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/view/PickCloseUp.cpp app/view/PickCloseUpPlace.cpp app/view/PointPickCueView.cpp
# check-all sources: app/view/PickList.cpp app/view/PickListView.cpp app/view/Snapshot.cpp app/OcctViewer.cpp
# check-all sources: app/commands/MoveCommands.cpp app/framework/CommandSession.cpp
# check-all sources: app/framework/TestDriverOrbitCenter.cpp tools/cli
# check-all sources: tools/ui-scripts/move-point-close-up.mitcad-ui tools/ui-scripts/move-point-close-up.json
# check-all sources: tools/ui-scripts/move-point-close-up-look.mitcad-ui
# Move/Copy's point picks made visible on a converted mesh (mitcad#3544,
# GitHub mitcad/Mitcad#1191) through the real UI: the input script
# tools/ui-scripts/move-point-close-up.mitcad-ui on the design mitcad-cli makes
# (tools/ui-scripts/move-point-close-up.json, run in the work folder, where it
# writes its STL file): a faceted solid whose corners at a tip lie a few
# pixels apart. Origin Point marks the point a click takes; a press held
# still shows the close-up beside the pick list, whose marks and rows mark
# the same point and whose mark fills Origin Point; Esc closes both; the
# origin as Target Point moves the tip's corner there. In the Floating
# layout and in the Docked one, on a light view.
# Then the look (mitcad#3738): tools/ui-scripts/move-point-close-up-look.mitcad-ui
# on a dark view at device pixel ratio 1 and on a light one at 2 (UI_SCALE,
# QT_SCALE_FACTOR); the marks' contrast comes from the background, the
# picture's size from the ratio, so that the other two pairs would show
# nothing more. In every run the close-up's picture has its pixels times the
# ratio and its marks are at least 3:1 on the background; the look's
# pictures of the cue and the close-up are kept in
# ${MITCAD_UI_SHOTS_DIR:-build/ui-shots}/move-point-close-up/ratio-<n>/.
# The look starts Floating, so only the test's own run takes it: the Docked
# run would make the same starts and pictures again (mitcad#7569).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-move-point-close-up-test.sh
set -uo pipefail
if [ -z "${UI_SCALE:-}" ]; then
  UI_SCALE=1 bash "$0" "$@" || exit 1
  UI_SCALE=2 bash "$0" "$@"
  exit
fi
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
if [ "$UI_SCALE" != 1 ] && ! ui_layout_pass floating; then
  echo "ok   nothing at device pixel ratio $UI_SCALE in the Docked run: the look is the Floating run's"
  exit 0
fi
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-move-point-close-up.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
shots=${MITCAD_UI_SHOTS_DIR:-$root/build/ui-shots}/move-point-close-up/ratio-$UI_SCALE
(cd "$work" && "$cli" run "$here/ui-scripts/move-point-close-up.json" --save "$work/move-point-close-up.mitcad") || exit 1
echo "=== Device pixel ratio $UI_SCALE"
ui_start_display

# wait_driver name: the app's run of its input script ended, and well.
wait_driver() {
  for _ in $(seq 1 1500); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$1: the driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
}

# expect_picture name: the close-up's picture has the close-up's pixels times
# this run's ratio (one pixel of rounding), at the ratio of the run, and its
# marks are at least 3:1 on the background.
expect_picture() {
  local line
  line=$(grep -E '^Pick close-up picture: ' "$UI_LOG" | tail -n 1)
  if [[ $line =~ ^Pick\ close-up\ picture:\ ([0-9]+)x([0-9]+)\ px\ at\ ratio\ ([0-9.]+)\ for\ ([0-9]+)x([0-9]+),\ marks\ (#[0-9a-f]{6})\ at\ ([0-9.]+):1 ]]; then
    awk -v pw="${BASH_REMATCH[1]}" -v ph="${BASH_REMATCH[2]}" -v r="${BASH_REMATCH[3]}" \
      -v cw="${BASH_REMATCH[4]}" -v ch="${BASH_REMATCH[5]}" -v s="$UI_SCALE" \
      'BEGIN { d1 = pw - cw * r; d2 = ph - ch * r; exit !(d1 * d1 <= 1 && d2 * d2 <= 1 && (r - s) ^ 2 < 1e-6) }' ||
      ui_fail "$1: the close-up's picture is not its size times the ratio $UI_SCALE: $line"
    awk -v c="${BASH_REMATCH[7]}" 'BEGIN { exit !(c >= 3) }' ||
      ui_fail "$1: the close-up's marks are under 3:1 on the background: $line"
    echo "ok   $1: the close-up ${BASH_REMATCH[4]} px drawn from ${BASH_REMATCH[1]} px at ratio ${BASH_REMATCH[3]}, marks ${BASH_REMATCH[6]} at ${BASH_REMATCH[7]}:1"
  else
    ui_fail "$1: no close-up picture line"
  fi
}

# The picks themselves at ratio 1; the look at both, in the Floating run.
layouts="floating docked"
[ "$UI_SCALE" = 1 ] || layouts=""
export MITCAD_TEST_INPUT=$here/ui-scripts/move-point-close-up.mitcad-ui
for layout in $layouts; do
  ui_layout_pass "$layout" || continue
  echo "=== $layout"
  export MITCAD_TEST_WORK=$work/$layout
  mkdir -p "$MITCAD_TEST_WORK"
  ui_start_app --ui=qt --no-mcp "--chrome=$layout" --open "$work/move-point-close-up.mitcad"
  wait_driver "move point close-up ($layout)"
  ui_expect_log 'TestDriver: done' \
    "$layout: the point a click takes marked; the close-up's mark chose Origin Point; the tip moved to the origin"
  expect_picture "$layout, light view"
done

export MITCAD_TEST_INPUT=$here/ui-scripts/move-point-close-up-look.mitcad-ui
mkdir -p "$shots"
looks=dark
[ "$UI_SCALE" = 1 ] || looks=light
ui_layout_pass floating || looks=""
for background in $looks; do
  echo "=== the look on a $background view"
  export MITCAD_CLOSE_UP_BACKGROUND=$background
  export MITCAD_TEST_WORK=$work/look-$background
  mkdir -p "$MITCAD_TEST_WORK"
  ui_start_app --ui=qt --no-mcp --chrome=floating --open "$work/move-point-close-up.mitcad"
  wait_driver "close-up look ($background)"
  ui_expect_log 'TestDriver: done' "$background view: the cue and the close-up shown, Esc closed them"
  expect_picture "$background view"
  for shot in "$MITCAD_TEST_WORK"/close-up-*.png; do
    [ -s "$shot" ] || ui_fail "$background view: no picture $(basename "$shot")"
    cp -f "$shot" "$shots/"
  done
  echo "ok   $background view: the pictures in $shots"
done
ui_finish "UI move point close-up (ratio $UI_SCALE)"

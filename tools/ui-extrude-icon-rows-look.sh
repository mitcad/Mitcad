#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Look pictures of Extrude's Extent, Direction and Start as rows of icon
# buttons (mitcad#4784): a one-off visual check, not a recurring test (its
# name is not ui-*-test.sh, so no check picks it up). It runs the input
# script of tools/ui-extrude-icon-rows-test.sh
# (tools/ui-scripts/extrude-icon-rows.mitcad-ui) in the Floating and the
# Docked layout, each on the light and the dark theme, and keeps the
# pictures that script takes of the main window:
#   <dir>/<layout>-<theme>/extrude-icon-rows-sketch.png     a sketch
#       profile: Start with Profile Plane, Offset and Object
#   <dir>/<layout>-<theme>/extrude-icon-rows-two-sides.png  Two Sides,
#       Extent 2 with All
#   <dir>/<layout>-<theme>/extrude-icon-rows-face.png       a body face:
#       Start with Profile Plane and Offset only
# and, by the input script of tools/ui-extrude-type-icons-test.sh
# (tools/ui-scripts/extrude-type-icons.mitcad-ui, mitcad#6089), in a window
# high enough for the whole card:
#   <dir>/<layout>-<theme>/extrude-type-solid.png  Type Extrude, Along shown
#   <dir>/<layout>-<theme>/extrude-type-thin.png   Type Thin Extrude
# and each run's log as <dir>/<layout>-<theme>/look.log and type-look.log.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-extrude-icon-rows-look.sh <dir>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"

DIR=${1:?usage: tools/ui-extrude-icon-rows-look.sh <dir>}
mkdir -p "$DIR"
DIR=$(cd "$DIR" && pwd)
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
trap 'ui_cleanup' EXIT
unset QT_QPA_PLATFORMTHEME QT_STYLE_OVERRIDE GTK_THEME MITCAD_TEST_COLOR_SCHEME
export MITCAD_LOG_PICKS=1

"$cli" run "$here/ui-scripts/extrude-icon-rows.json" --save "$DIR/block.mitcad" > "$DIR/cli.log" 2>&1 ||
  { cat "$DIR/cli.log"; ui_fail 'mitcad-cli: the block'; }

"$cli" run "$here/ui-scripts/extrude-thin-open-curve.json" --save "$DIR/open-curve.mitcad" > "$DIR/cli.log" 2>&1 ||
  { cat "$DIR/cli.log"; ui_fail 'mitcad-cli: the open curve'; }

# look <script> <design> <log>: the app on the design with the input script
# until it ends, its log kept.
look() {
  export MITCAD_TEST_INPUT=$here/ui-scripts/$1
  ui_start_app --ui=qt --no-mcp --open "$DIR/$2" --chrome=$layout
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the look driver timed out ($layout, $theme)"; exit 1; }
  wait "$UI_RUNNER" || { cp -f "$UI_LOG" "$MITCAD_TEST_WORK/$3"; cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  cp -f "$UI_LOG" "$MITCAD_TEST_WORK/$3"
  ui_expect_log "Theme: $theme (preference" "the $theme theme"
}

UI_SCREEN_HEIGHT=1250 # the Type script's window is 1150 high
ui_start_display
for layout in floating docked; do
  for theme in light dark; do
    echo "--- The $layout layout, the $theme theme"
    export MITCAD_TEST_WORK=$DIR/$layout-$theme
    mkdir -p "$MITCAD_TEST_WORK"
    # The Theme preference, written over the settings before each start.
    mkdir -p "$UI_CONFIG/Mitcad"
    printf '[appearance]\ntheme=%s\n' "$theme" > "$UI_CONFIG/Mitcad/Mitcad.conf"
    look extrude-icon-rows.mitcad-ui block.mitcad look.log
    look extrude-type-icons.mitcad-ui open-curve.mitcad type-look.log
    for shot in icon-rows-sketch icon-rows-two-sides icon-rows-face type-solid type-thin; do
      [ -s "$MITCAD_TEST_WORK/extrude-$shot.png" ] || ui_fail "no picture $layout-$theme/extrude-$shot.png"
      echo "ok   $MITCAD_TEST_WORK/extrude-$shot.png"
    done
  done
done

ui_finish "Extrude icon rows look pictures in $DIR"

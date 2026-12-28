#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Look pictures of Piping's panel (mitcad#7161): a one-off visual check, not
# a recurring test (its name is not ui-*-test.sh, so no check picks it up).
# It runs tools/ui-scripts/build-piping-look.mitcad-ui with the test library
# of tools/ui-scripts/piping in the Floating and the Docked layout, each on
# the light and the dark theme, and in both layouts with the system's text
# at 150 %, and keeps its pictures of the main window:
#   <dir>/<layout>-<theme>/piping-1-opened.png      the panel as it opens
#   <dir>/<layout>-<theme>/piping-2-components.png  Component, Supplier, Standard
#   <dir>/<layout>-<theme>/piping-3-elbow.png       an elbow on a pipe's end
#   <dir>/<layout>-<theme>/piping-4-pipe.png        a pipe: To and Length
#   <dir>/<layout>-<theme>/piping-5-refused.png     why it cannot be placed
#   <dir>/<layout>-<theme>/piping-6-flange.png      a flange's check boxes
#   <dir>/<layout>-<theme>/piping-7-placed.png      the line as placed
#   <dir>/<layout>-<theme>/piping-8-edit.png        Edit Piping
# and <dir>/<layout>-large/ the same with large text; each run's log is
# look.log beside them.
#
# What to look for: the group Piping in the Build tab with its icon; the
# tiles of Joint and Shape of one size, their names whole, the chosen one
# marked, those the libraries lack dimmed but readable; fields in one
# column; the free ends' marks in the view, the ring and the arrow on the
# component; nothing cut off with large text.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-build-piping-look.sh <dir>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
. "$here/ui-piping-lib.sh"

DIR=${1:?usage: tools/ui-build-piping-look.sh <dir>}
mkdir -p "$DIR"
DIR=$(cd "$DIR" && pwd)
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
trap 'ui_cleanup' EXIT
unset QT_QPA_PLATFORMTHEME QT_STYLE_OVERRIDE GTK_THEME MITCAD_TEST_COLOR_SCHEME MITCAD_TEST_SYSTEM_TEXT_SIZE
export MITCAD_LOG_PICKS=1

if [ ! -f "$DIR/build-piping.mitcad" ]; then
  piping_design "$cli" "$here/ui-scripts" "$DIR" > "$DIR/make.log" 2>&1 ||
    { cat "$DIR/make.log"; ui_fail 'the test library and the design were not made'; exit 1; }
fi
export MITCAD_LIBRARIES_DIR=$DIR/cli-cache
export MITCAD_TEST_INPUT=$here/ui-scripts/build-piping-look.mitcad-ui

UI_SCREEN_HEIGHT=1250 # the script's window is 1150 high
ui_start_display
for look in floating-light floating-dark docked-light docked-dark floating-large docked-large; do
  layout=${look%-*}
  theme=${look#*-}
  unset MITCAD_TEST_SYSTEM_TEXT_SIZE
  if [ "$theme" = large ]; then
    theme=light
    export MITCAD_TEST_SYSTEM_TEXT_SIZE=150
  fi
  echo "--- $look"
  export MITCAD_TEST_WORK=$DIR/$look
  mkdir -p "$MITCAD_TEST_WORK" "$UI_CONFIG/Mitcad"
  # The Theme preference, written over the settings before each start.
  printf '[appearance]\ntheme=%s\n' "$theme" > "$UI_CONFIG/Mitcad/Mitcad.conf"
  ui_start_app --ui=qt --no-mcp --no-native-dialogs --open "$DIR/build-piping.mitcad" "--chrome=$layout"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the look driver timed out ($look)"; exit 1; }
  wait "$UI_RUNNER" || { cp -f "$UI_LOG" "$MITCAD_TEST_WORK/look.log"; cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  cp -f "$UI_LOG" "$MITCAD_TEST_WORK/look.log"
  for shot in 1-opened 2-components 3-elbow 4-pipe 5-refused 6-flange 7-placed 8-edit; do
    [ -s "$MITCAD_TEST_WORK/piping-$shot.png" ] || ui_fail "no picture $look/piping-$shot.png"
    echo "ok   $MITCAD_TEST_WORK/piping-$shot.png"
  done
done

ui_finish "Piping look pictures in $DIR"

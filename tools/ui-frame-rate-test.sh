#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/view/FrameRate.hpp app/view/FrameRateLine.cpp
# check-all sources: app/view/FrameRateLine.hpp app/view/NavigationTiming.hpp app/view/Snapshot.cpp app/view/ViewCard.cpp
# check-all sources: app/view/ViewController.cpp tools/ui-scripts/frame-rate.mitcad-ui
# check-all sources: tools/ui-scripts/frame-rate-restart.mitcad-ui tools/ui-scripts/turntable-playback.json tools/cli
# Preferences › Diagnostics › Show frame rate (mitcad#7962) through the real
# UI, in the Floating and in the Docked layout: off by default; on, the line
# in the view's free area, moved aside by the orientation cube; an orbit's
# numbers as the log's "View navigation timing:" line has them, a joint's
# motion in a still view, no frame at rest, another design's view with its
# own; not in a snapshot nor in the picture an assistant gets; gone when off;
# and kept over a restart. The steps are in
# tools/ui-scripts/frame-rate.mitcad-ui and frame-rate-restart.mitcad-ui.
#
# With MITCAD_UI_LOG_DIR the look on a light, a dark and a picture background
# is kept there, in ui-frame-rate-look-<layout>.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-frame-rate-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-frame-rate.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_PREFERENCES_DONE=Return # OK of the Preferences dialog
export MITCAD_LOG_TIMING=1                 # a line for each frame
export MITCAD_LOG_ORIENTATION_CUBE=1       # where the cube's handle is

# run_script LAYOUT SCRIPT WHAT: the app on the design with the script.
run_script() {
  export MITCAD_TEST_INPUT=$here/ui-scripts/$2
  ui_start_app --ui=qt --no-mcp --chrome="$1" --open "$MITCAD_TEST_WORK/frame-rate.mitcad"
  for _ in $(seq 1 600); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$1: the driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$1: the driver failed"; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$1: $3"
}

ui_start_display
for layout in floating docked; do
  ui_layout_pass "$layout" || continue
  echo "=== Show frame rate ($layout)"
  export MITCAD_TEST_WORK=$work/$layout
  mkdir -p "$MITCAD_TEST_WORK"
  "$cli" run "$here/ui-scripts/turntable-playback.json" --save "$MITCAD_TEST_WORK/frame-rate.mitcad" ||
    { ui_fail 'mitcad-cli: the design'; exit 1; }
  run_script "$layout" frame-rate.mitcad-ui 'the line, its numbers and the pictures without it'
  # Beside the Browser's rows where they lie over the view.
  line=$(sed -nE 's/^View frame rate line: – fps at ([0-9]+),.*/\1/p' "$UI_LOG" | head -1)
  row=$(sed -nE 's/^Browser Root\/Base:1 at ([0-9]+),.*/\1/p' "$UI_LOG" | head -1)
  if [ "$layout" = floating ]; then
    [ "${line:-0}" -gt "${row:-9999}" ] || { ui_fail "the line at x $line is under the Browser (a row at $row)"; exit 1; }
  else
    [ "${line:-0}" = 12 ] || { ui_fail "the line at x $line is not at the view's edge"; exit 1; }
  fi
  echo "ok   $layout: the line stands in the free area, at x $line"
  if [ -n "${MITCAD_UI_LOG_DIR:-}" ]; then
    export MITCAD_TEST_LOOK_DIR=$MITCAD_UI_LOG_DIR/ui-frame-rate-look-$layout
  fi
  run_script "$layout" frame-rate-restart.mitcad-ui 'the setting kept over a restart'
done
ui_finish 'UI frame rate line'

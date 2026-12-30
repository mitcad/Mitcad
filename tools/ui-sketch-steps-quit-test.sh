#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/MainWindowSketchSteps.cpp app/MainWindow.cpp app/MainWindow.hpp
# check-all sources: app/browser/TimelineWidget.cpp app/browser/TimelineWindow.cpp
# check-all sources: app/framework/PlaceWatcher.hpp app/framework/GlassCard.cpp
# check-all sources: tools/ui-scripts/sketch-steps-quit.mitcad-ui
# check-all sources: tools/ui-scripts/sketch-steps-quit-window.mitcad-ui
# check-all sources: tools/ui-scripts/sketch-steps-above.json
# MitCad quits cleanly while a sketch's steps show in their card above its
# timeline cell (mitcad#5371): the sketch steps' watches on the timeline and
# the card, which may live in the Timeline's own window, called into the
# design window's freed members when the timeline was hidden during the
# shutdown (a crash at the exit). In the Floating and the Docked layout,
# each with a fresh profile, on the design of
# tools/ui-scripts/sketch-steps-above.json:
#   1. tools/ui-scripts/sketch-steps-quit.mitcad-ui: the Timeline in the
#      design window, the card opened by the pointer resting on Sketch1's
#      cell; the app quits with it shown.
#   2. tools/ui-scripts/sketch-steps-quit-window.mitcad-ui: Timeline in
#      Separate Window, the card opened by selecting Sketch1 in the Browser;
#      the app quits with the card shown in the Timeline's window.
# Each start must end with status 0 (a crash at the exit fails it).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-steps-quit-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
# Its driver scripts read no pixels and save no picture (mitcad#7633); the
# library cannot tell, as a variable names them.
UI_VIEW_SAMPLES=${UI_VIEW_SAMPLES:-half}
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-sketch-steps-quit.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
"$cli" run "$here/ui-scripts/sketch-steps-above.json" --save "$work/sketch-steps-quit.mitcad" || exit 1
ui_start_display

# run_script <script> <layout>: a fresh profile, the script in that layout
# on the design until its end, then the app's exit.
run_script() {
  echo "--- $2: $1"
  mkdir -p "$UI_CONFIG/Mitcad"
  : > "$UI_CONFIG/Mitcad/Mitcad.conf"
  export MITCAD_TEST_INPUT=$here/ui-scripts/$1.mitcad-ui
  ui_start_app --ui=qt --no-mcp "--chrome=$2" --open "$work/sketch-steps-quit.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$2: $1: the driver timed out"; exit 1; }
  local status=0
  wait "$UI_RUNNER" || status=$?
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$2: $1 ran to its end"
  if [ "$status" -ne 0 ]; then
    grep -n "TestDriver\|Shutdown" "$UI_LOG" | tail -20 >&2
    ui_fail "$2: $1: the app did not exit cleanly (status $status)"
    exit 1
  fi
  echo "ok   $2: $1: the app exited cleanly with the card shown"
}

for layout in floating docked; do
  ui_layout_pass "$layout" || continue
  run_script sketch-steps-quit "$layout"
  ui_expect_log 'Sketch steps of Sketch1 above the timeline (hover)' "$layout: the card above the hovered sketch"
  run_script sketch-steps-quit-window "$layout"
  ui_expect_log 'Timeline in its own window: ' "$layout: the Timeline in its own window"
  ui_expect_log 'Sketch steps of Sketch1 above the timeline (selected)' "$layout: the card above the selected sketch"
done

ui_finish 'UI sketch steps quit'

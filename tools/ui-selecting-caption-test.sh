#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/CommandPanel.cpp app/framework/CommandPanel.hpp app/framework/CommandSession.cpp
# check-all sources: app/commands/SketchCommands.cpp tools/cli
# check-all sources: tools/ui-scripts/selecting-caption.mitcad-ui tools/ui-scripts/sketch-blend-curve.json
# The selection button that takes the picks says Selecting… (mitcad#3541,
# GitHub mitcad/Mitcad#1181), through the input script
# tools/ui-scripts/selecting-caption.mitcad-ui on the design of
# tools/ui-scripts/sketch-blend-curve.json: Blend Curve's Curve 1 and
# Curve 2 after a selection made before the command, after ✕ and after a
# click on the other button, and Circular Pattern's Objects (several picks,
# its count kept) and optional Center Point. Run in the Floating layout in
# the light theme, in the Floating layout in the dark theme at a system text
# size of 175 %, in the Docked layout in the dark theme at 175 % and in the
# Docked layout in the light theme (mitcad#5767: the button taking the picks
# in both layouts and both themes, mitcad#5732); the panel's inputs whole in
# each. The screenshots stay in build/ui-selecting-caption, named by the
# run (selecting-*-<layout>-<theme>-<size>.png).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-selecting-caption-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
trap 'ui_cleanup' EXIT
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# The design and the screenshots, written again by each run.
work=$root/build/ui-selecting-caption
mkdir -p "$work"
# Without the design locks of a run stopped while its design was open (mitcad#6030).
ui_clear_design_locks "$work"
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/selecting-caption.mitcad-ui
"$cli" run "$here/ui-scripts/sketch-blend-curve.json" --save "$work/selecting.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail "mitcad-cli"; }

ui_start_display
for run in floating:light:100 floating:dark:175 docked:dark:175 docked:light:100; do
  IFS=: read -r layout scheme size <<< "$run"
  export MITCAD_TEST_LAYOUT=$layout-$scheme-$size MITCAD_TEST_COLOR_SCHEME=$scheme
  if [ "$size" = 100 ]; then
    unset MITCAD_TEST_SYSTEM_TEXT_SIZE
  else
    export MITCAD_TEST_SYSTEM_TEXT_SIZE=$size
  fi
  echo "--- $layout, $scheme, system text size $size%"
  ui_start_app --ui=qt --no-mcp "--chrome=$layout" --open "$work/selecting.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "$MITCAD_TEST_LAYOUT: the selecting caption driver timed out"
  wait "$UI_RUNNER" ||
    ui_fail "$MITCAD_TEST_LAYOUT: the selecting caption driver failed: $(grep -E 'TestDriver|^Panel (Blend Curve|Circular Pattern) (selecting|inputs)' "$UI_LOG" | tail -16)"
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$MITCAD_TEST_LAYOUT: only the input taking the picks says Selecting…, counts kept"
done

ui_finish 'UI the selection button taking the picks says Selecting…'

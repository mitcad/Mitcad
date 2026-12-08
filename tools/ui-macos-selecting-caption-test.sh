#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/CommandPanel.cpp app/framework/CommandPanel.hpp app/framework/CommandSession.cpp
# check-all sources: app/commands/SketchCommands.cpp tools/cli
# check-all sources: tools/ui-scripts/selecting-caption.mitcad-ui tools/ui-scripts/sketch-blend-curve.json
# The selection button that takes the picks says Selecting… (mitcad#3541)
# in the Qt frontend on macOS, as tools/ui-selecting-caption-test.sh on
# Linux: the shared steps tools/ui-scripts/selecting-caption.mitcad-ui on
# the design of tools/ui-scripts/sketch-blend-curve.json, in the Floating
# layout in the light theme, in the Floating layout in the dark theme at a
# system text size of 175 %, and in the Docked layout in the dark theme at
# 175 %; the panel's inputs whole in each.
# Usage: bash tools/ui-macos-selecting-caption-test.sh <app> <mitcad-cli> <output>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-selecting-caption-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=180
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/sketch-blend-curve.json" --save "$MITCAD_TEST_WORK/selecting.mitcad" \
  > "$UI_OUT/setup.log" 2>&1 || { cat "$UI_OUT/setup.log" >&2; exit 1; }
for run in floating:light:100 floating:dark:175 docked:dark:175; do
  IFS=: read -r layout scheme size <<< "$run"
  name=selecting-caption-$layout-$scheme-$size
  export MITCAD_TEST_LAYOUT=$layout-$scheme-$size MITCAD_TEST_COLOR_SCHEME=$scheme
  if [ "$size" = 100 ]; then
    unset MITCAD_TEST_SYSTEM_TEXT_SIZE
  else
    export MITCAD_TEST_SYSTEM_TEXT_SIZE=$size
  fi
  echo "--- $layout, $scheme, system text size $size%"
  MITCAD_TEST_INPUT=$here/ui-scripts/selecting-caption.mitcad-ui MITCAD_TEST_STEP_MS=100 \
    ui_run_app "$name" --ui=qt --no-recovery --no-mcp "--chrome=$layout" --open "$MITCAD_TEST_WORK/selecting.mitcad"
  ui_expect_log '^TestDriver: done' "$name: only the input taking the picks says Selecting…, counts kept"
  ui_expect_no_log 'TestDriver: FAIL' "$name: no failed assertion"
done
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: the selection button taking the picks says Selecting…'

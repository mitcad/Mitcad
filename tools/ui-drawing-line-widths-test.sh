#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverWidgets.cpp tools/cli
# check-all sources: core/model-api/src/drawings.rs core/model/src/drawing core/model-leaves/src/drawing core/model-drawing/src
# check-all sources: tools/ui-scripts/drawing-line-widths.mitcad-ui tools/ui-scripts/drawing-line-widths.json
# A drawing's Line Widths (mitcad#4683, mitcad#4870) through the real UI,
# the input script tools/ui-scripts/drawing-line-widths.mitcad-ui on a
# design that mitcad-cli makes (tools/ui-scripts/drawing-line-widths.json:
# a drawing with a front view and ISO 128's widths): Drawing settings
# folded and opened, ASME Y14.2 drawing the sheet with 0.3, 0.6 and 1.2 mm
# pens and one Ctrl+Z giving ISO 128 back, Custom showing its Thin, Thick
# and Extra Thick Line Width rows (and only Custom), a thin width typed
# changing the thin pen alone, and each step undone on its own back to ISO
# 128. Once in the Floating layout and once in the Docked one.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-line-widths-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drawing-line-widths.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_INPUT=$here/ui-scripts/drawing-line-widths.mitcad-ui
ui_start_display

# widths NAME [app arguments]: the script's steps in one layout, on a new
# copy of the design in a folder of its own.
widths() {
  local name=$1
  shift
  echo "=== Drawing line widths, $name"
  local files=$work/$name
  mkdir -p "$files"
  export MITCAD_TEST_WORK=$files
  "$cli" run "$here/ui-scripts/drawing-line-widths.json" --save "$files/line-widths.mitcad" || exit 1
  ui_start_app --ui=qt --no-mcp --no-recovery "$@" --open "$files/line-widths.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the drawing line widths driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Drawing pen widths: thin 0.18, thick 0.35, extra_thick 0.7' "$name: the sheet drew with ISO 128's widths"
  ui_expect_log '"line_widths":"asme_y14_2"' "$name: ASME Y14.2 sent the drawing edit"
  ui_expect_log 'Drawing pen widths: thin 0.3, thick 0.6, extra_thick 1.2' "$name: the sheet drew with ASME Y14.2's widths"
  ui_expect_log '"line_widths":"custom"' "$name: Custom sent the drawing edit"
  ui_expect_log 'Drawing pen widths: thin 0.25, thick 0.35, extra_thick 0.7' "$name: the typed thin width changed the thin pen"
  ui_expect_log 'TestDriver: done' "$name: the pens followed Line Widths and each step undid on its own"
}

widths "Floating" --chrome=floating
if ui_layout_part docked; then
  widths "Docked" --chrome=docked
fi
ui_finish 'UI drawing line widths'

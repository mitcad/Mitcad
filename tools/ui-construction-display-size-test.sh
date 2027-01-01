#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/ConstructCommands.cpp app/framework/CommandSession.cpp app/MainWindowOrigin.cpp
# check-all sources: app/view/DatumHandles.cpp app/view/DatumHandles.hpp
# check-all sources: app/MainWindow.cpp app/MainWindowContextMenu.cpp app/browser/BrowserController.cpp app/OcctViewer.cpp
# check-all sources: core/model/src/document/browser.rs core/model/src/document/datums.rs core/model-api/src/lib.rs
# check-all sources: tools/ui-scripts/construction-display-size.mitcad-ui tools/ui-scripts/construction-display-size.json
# A construction plane's and axis's Display Size and Keep Screen Size
# (mitcad#4634) through the real UI, the input script
# tools/ui-scripts/construction-display-size.mitcad-ui, on a design that
# mitcad-cli makes (tools/ui-scripts/construction-display-size.json): an
# edit sets a plane's Display Size to 5 m and clears it again, one undo
# step each; Keep Screen Size in the Browser rows draws a plane and an axis
# at a size on the screen while another plane stays in millimetres, the
# plane is picked where it is drawn after a zoom, undo and switching off
# bring the drawing in millimetres back. Then (mitcad#4768) a placed and
# turned component's plane and axis at a size on the screen, picked where
# the occurrence places them, also after a zoom; Fit counting only where a
# screen-sized plane is drawn; the switches and the Display Size saved,
# opened again and switched off. Then (mitcad#8084) a plane fitted to a face:
# a corner's drag gives a rectangle, the handle in its middle moves it, Keep
# Screen Size is checked in its panel, and Reset Size and Position in its
# Browser row brings the fitted rectangle back.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-construction-display-size-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-construction-display-size.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=50 MITCAD_LOG_PICKS=1
export MITCAD_TEST_INPUT=$here/ui-scripts/construction-display-size.mitcad-ui
"$cli" run "$here/ui-scripts/construction-display-size.json" --save "$work/construction-display-size.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail "mitcad-cli run construction-display-size.json failed"; exit 1; }
ui_start_display

# run_layout <layout>: the steps on a fresh copy of the design, in a
# folder of the layout's own: the script saves the design and opens it
# again from ${MITCAD_TEST_WORK}/construction-display-size.mitcad.
run_layout() {
  mkdir -p "$work/$1"
  cp "$work/construction-display-size.mitcad" "$work/$1/construction-display-size.mitcad"
  export MITCAD_TEST_WORK=$work/$1
  ui_start_app --ui=qt --no-mcp --no-native-dialogs "--chrome=$1" --open "$work/$1/construction-display-size.mitcad"
  for _ in $(seq 1 1500); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "construction display size driver timed out ($1)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Datum F2 drawn 5000 x 5000 mm (display_size)' "the panel's Display Size set the plane's size ($1)"
  ui_expect_log 'Keep Screen Size of Plane1: on' "Keep Screen Size in the Browser row ($1)"
  ui_expect_log 'Datum F2 drawn 80 px on the screen' "the plane drawn at a size on the screen ($1)"
  ui_expect_log 'Keep Screen Size of Plane1: off' "Keep Screen Size switched off ($1)"
  ui_expect_log 'Keep Screen Size of Bracket Plane: on' "Keep Screen Size on a placed component's plane ($1)"
  ui_expect_log 'Datum F6 drawn 80 px on the screen' "a placed component's axis drawn at a size on the screen ($1)"
  ui_expect_log 'Datum F2 drawn 80 px on the screen (Keep Screen Size; 50000 mm when off)' "Keep Screen Size with a Display Size ($1)"
  ui_expect_log 'Datum F2 drawn 50000 x 50000 mm (display_size)' "the saved Display Size after reopening and switching off ($1)"
  ui_expect_log 'Datum handle F7 resized to ' "a corner's drag resized a fitted plane ($1)"
  ui_expect_log 'Datum handle F7 moved to ' "the middle handle's drag moved it ($1)"
  ui_expect_log 'Datum F7 drawn 80 px on the screen' "Keep Screen Size checked in the panel ($1)"
  ui_expect_log 'Size and position of Side Plane reset' "Reset Size and Position in the Browser row ($1)"
  ui_expect_log 'TestDriver: done' "Display Size and Keep Screen Size ($1)"
}

run_layout floating
if ui_layout_part docked; then
  run_layout docked
fi
ui_finish 'UI construction display size'

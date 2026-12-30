#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindow.cpp app/MainWindowContextMenu.cpp app/MainWindow.hpp
# check-all sources: app/sketch/SketchController.cpp app/sketch/SketchController.hpp app/framework/MenuSort.cpp
# check-all sources: app/framework/TestDriverDocks.cpp app/framework/TestDriverSketch.cpp tools/cli
# check-all sources: tools/ui-scripts/sketch-context-menu-focus.mitcad-ui
# check-all sources: tools/ui-scripts/sketch-context-menu-focus.json
# The sketch's context menu of a lone line or a placed dimension
# (mitcad#5781, GitHub mitcad/Mitcad#1812 and #1815; app/COMMANDS.md, "A
# lone line's or dimension's context menu in a sketch") through the real
# UI, on a design that mitcad-cli makes
# (tools/ui-scripts/sketch-context-menu-focus.json), in a 1280 x 800 window
# on a 1920 x 1080 screen, in the Floating and the Docked layout, with Sort
# menus off and on: an ordinary, a construction, a pattern's and a
# projected line each get only what applies to that line (no drawing tool,
# no Equal Spacing, Convert to Curve…, Set Orbit Center Here or other
# common entry; Add Annotation… once, the sketch repair commands in one
# Repair submenu, mitcad#5935), and each kind of dimension (active, inactive, driven,
# driving, a signed distance's, a radius, a diameter whose value lies on a
# line, a named parameter's) only its own entries, which work; empty space,
# two lines selected and Sketch Dimension's own menu keep their menus; each
# focused menu in one column of at most 36 rows (the test driver's
# expect-popup-fits). The steps are
# tools/ui-scripts/sketch-context-menu-focus.mitcad-ui.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-context-menu-focus-test.sh
set -uo pipefail
export UI_SCREEN_WIDTH=1920 UI_SCREEN_HEIGHT=1080
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-sketch-context-menu-focus.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-context-menu-focus.mitcad-ui
"$cli" run "$here/ui-scripts/sketch-context-menu-focus.json" --save "$work/focus.mitcad" || exit 1
ui_start_display
for layout in floating docked; do
  ui_layout_pass "$layout" || continue
  echo "--- $layout"
  ui_start_app --ui=qt --no-mcp --chrome="$layout" --open "$work/focus.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "sketch context menus ($layout): the driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "sketch context menus ($layout): the driver failed"; exit 1; }
  ui_expect_log 'Context menu for line c1 alone' "a lone line's menu ($layout)"
  ui_expect_log 'Construction on: ["c1"]' "Construction from a line's menu ($layout)"
  ui_expect_log 'Repeat Line left out: it does not apply to c1 alone' "no Repeat Line on a line ($layout)"
  ui_expect_log 'Context menu for dimension k5 alone' "a dimension's value on a line gets its menu ($layout)"
  ui_expect_log 'Dimension k2 made driving: ' "Make Driving from a dimension's menu ($layout)"
  ui_expect_log 'Sketch items activated: k3' "Activate from an inactive dimension's menu ($layout)"
  ui_expect_log 'TestDriver: done' "lines' and dimensions' menus, sorted and not ($layout)"
  grep -F 'TestDriver: popup fits: ' "$UI_LOG"
  UI_RUNNER=""
done
ui_finish "UI sketch context menus of a lone line or dimension"

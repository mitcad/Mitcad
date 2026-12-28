#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/ExtrudeCommands.cpp app/framework/Command.hpp app/framework/CommandPanel.cpp
# check-all sources: app/framework/ListLineLayout.cpp app/framework/TestDriverWidgets.cpp tools/cli
# check-all sources: tools/ui-scripts/extrude-type-icons.mitcad-ui tools/ui-scripts/extrude-thin-open-curve.json
# Extrude's Type as two icon buttons, Extrude and Thin Extrude, and the
# card's rows on their labels' rows (mitcad#6089) through the real UI, the
# input script tools/ui-scripts/extrude-type-icons.mitcad-ui, in the Docked
# (300 px) and the Floating layout, on the sketch with an open spline and a
# rectangle of tools/ui-scripts/extrude-thin-open-curve.json:
#   - each button chosen, the open spline clicked with Type Extrude sets
#     Thin Extrude on the buttons, and the drop-down with Preferences ›
#     Display › Use drop-down lists for Extrude options on;
#   - Sketch, Type, Profiles, Operation, Start, Start Object, Along,
#     Direction, Wrap Onto and Extent level with their labels, also while a
#     row takes the picks and as drop-downs.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-extrude-type-icons-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-extrude-type-icons.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/extrude-type-icons.mitcad-ui
"$cli" run "$here/ui-scripts/extrude-thin-open-curve.json" --save "$work/open-curve.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail 'mitcad-cli: the open curve'; }

UI_SCREEN_HEIGHT=1250 # the script's window is 1150 high
ui_start_display
for layout in docked floating; do
  ui_layout_pass "$layout" || continue
  echo "--- The $layout layout"
  ui_start_app --ui=qt --no-mcp --open "$work/open-curve.mitcad" --chrome=$layout
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "extrude type icons driver timed out ($layout)"; exit 1; }
  # The panel's widths and the rows that did not fit beside their labels,
  # each with the room it asks for and the room it had.
  grep -E '^Panel Extrude (width|rows under their labels)' "$UI_LOG" | sort | uniq -c | sed 's/^/     /'
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log "Chrome: $layout (--chrome" "the $layout layout"
  ui_expect_log 'Extrude Profiles: open sketch curve taken, Type set to Thin Extrude' 'the open spline sets Thin Extrude'
  ui_expect_log 'TestDriver: done' "Extrude's Type buttons and rows ($layout)"
done
ui_finish "UI Extrude's Type as icon buttons, its rows beside their labels"

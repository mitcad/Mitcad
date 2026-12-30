#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/CommandSession.cpp app/framework/CommandPanel.cpp
# check-all sources: app/framework/CommandPresenter.hpp app/framework/ManipulatorOverlay.cpp
# check-all sources: app/commands/ConstructCommands.cpp tools/cli
# check-all sources: tools/ui-scripts/value-editor-tab.mitcad-ui tools/ui-scripts/value-editor-tab.json
# Tab and Shift+Tab in the 3D View's value editor follow the panel's own
# order (mitcad#5623, a report on Points from Coordinates) through the real
# UI: the input script tools/ui-scripts/value-editor-tab.mitcad-ui on a
# design that mitcad-cli makes (tools/ui-scripts/value-editor-tab.json, one
# construction point). Points from Coordinates: X, Tab, Y, Tab, Z typed
# without a click, each value opening the editor at its arrow, Shift+Tab
# back to Y; a second row the same from its X arrow; OK adds both points
# at the typed coordinates. In the Floating and the Docked layout.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-value-editor-tab-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-value-editor-tab.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/value-editor-tab.mitcad-ui
"$cli" run "$here/ui-scripts/value-editor-tab.json" --save "$work/value-editor-tab.mitcad" || exit 1
ui_start_display

# run <layout> [app arguments...]: the input script in one layout, on a
# fresh copy of the design.
run() {
  local layout=$1
  shift
  echo "=== Value editor Tab, $layout"
  cp "$work/value-editor-tab.mitcad" "$work/value-editor-tab-$layout.mitcad" ||
    { ui_fail 'the design could not be copied'; exit 1; }
  ui_start_app --ui=qt --no-mcp "$@" --open "$work/value-editor-tab-$layout.mitcad"
  for _ in $(seq 1 1500); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the value editor Tab driver timed out ($layout)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "the driver failed or the application ended ($layout)"; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Value box Points from Coordinates Tab: points.0.x -> points.0.y (its panel field)' \
    "Tab in X's editor gives Y's field the keyboard ($layout)"
  ui_expect_log 'Value box Points from Coordinates points.0.y opened by typing: 2' \
    "Y typed after Tab opens the editor at Y's arrow ($layout)"
  ui_expect_log 'Value box Points from Coordinates Shift+Tab: points.0.z -> points.0.y (its panel field)' \
    "Shift+Tab goes back to Y ($layout)"
  ui_expect_log 'Value box Points from Coordinates Tab: points.1.y -> points.1.z (its panel field)' \
    "the second row the same ($layout)"
  ui_expect_log 'Points from Coordinates: 2 features added as one undo step' \
    "OK adds both points ($layout)"
  ui_expect_log 'TestDriver: done' "the points at the typed coordinates ($layout)"
}

# Not in the Docked twin, whose pass uses nothing this one leaves (mitcad#7777).
if ui_layout_pass floating; then
  run floating --chrome=floating
fi
if ui_layout_part docked; then
  run docked --chrome=docked
fi
ui_finish 'UI value editor Tab'

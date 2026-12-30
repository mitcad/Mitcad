#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/framework/Ribbon.cpp app/framework/CommandLayout.cpp app/resources/layout/default.json
# check-all sources: app/browser/BrowserPanel.cpp app/browser/BrowserController.cpp app/view/SimulationGlyphsOverlay.cpp
# check-all sources: tools/ui-scripts/simulate-workspace.mitcad-ui tools/ui-scripts/simulate.json
# The Simulate workspace (mitcad#5712, app/COMMANDS.md "The Simulate
# workspace"): the input script tools/ui-scripts/simulate-workspace.mitcad-ui
# in the Floating and the Docked layout: Simulate in the selector's list
# right after Design, its tabs the study types, Design without a Simulate
# tab; New Study of the tab's type; a study's Browser row showing its
# type's tab; the study's glyphs only in the workspace; the workspace
# opening on the tab shown last in it.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-simulate-workspace-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-simulate-workspace.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$here/ui-scripts/simulate-workspace.mitcad-ui
ui_start_display

run_layout() {
  local chrome=$1 design="$WORK/simulate-$1.mitcad"
  echo "--- $chrome"
  "$CLI" run "$here/ui-scripts/simulate.json" --save "$design" > "$WORK/cli-$chrome.log" 2>&1 ||
    { cat "$WORK/cli-$chrome.log"; ui_fail "mitcad-cli"; exit 1; }
  ui_start_app --ui=qt --no-mcp --chrome="$chrome" --open "$design"
  for _ in $(seq 1 600); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$chrome: the Simulate workspace driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$chrome: the Simulate workspace driver failed"; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' \
    "$chrome: the workspace chosen, a study of each tab's type, the Browser's rows showing their type's tab, the glyphs only in the workspace"
}

run_layout floating
if ui_layout_part docked; then
  run_layout docked
fi
ui_finish "UI Simulate workspace: the study types' tabs in both layouts"

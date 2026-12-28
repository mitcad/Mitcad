#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/browser/BrowserPanel.cpp app/framework/CommandPanel.cpp
# check-all sources: core/model/src/simulation core/model/src/document/simulation.rs
# check-all sources: core/model-api/src/simulation.rs core/model-api/src/simulation_bodies_off.rs
# check-all sources: tools/ui-scripts/simulate-bodies-off.mitcad-ui tools/ui-scripts/simulate-bodies-off.json
# A body taken off a study in Edit Study (mitcad#7014,
# app/command-notes/bodies-off-a-study.md), the input script
# tools/ui-scripts/simulate-bodies-off.mitcad-ui in the Floating and the
# Docked layout on tools/ui-scripts/simulate-bodies-off.json:
# a body with a study material and a mesh size of its own is taken off a static
# study in Edit Study: the panel says that they go, OK takes them off with it
# and one Undo brings the body and both back.
# One start of the application a layout.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-simulate-bodies-off-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
trap ui_cleanup EXIT
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# In the test's own cache folder, which ui_cleanup takes away.
WORK=$UI_CACHE/ui-simulate-bodies-off
mkdir -p "$WORK"
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$here/ui-scripts/simulate-bodies-off.mitcad-ui
"$CLI" run "$here/ui-scripts/simulate-bodies-off.json" --save "$WORK/bodies-off.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; exit 1; }
ui_start_display

run_layout() {
  local chrome=$1 design="$WORK/bodies-off-$1.mitcad"
  echo "--- $chrome"
  cp "$WORK/bodies-off.mitcad" "$design"
  ui_start_app --ui=qt --no-mcp --no-native-dialogs --chrome="$chrome" --open "$design"
  for _ in $(seq 1 500); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$chrome: the driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$chrome: the driver failed"; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' \
    "$chrome: a body leaves its study with its own settings, the panel says which, and Undo brings them back"
}

run_layout floating
if ui_layout_part docked; then
  run_layout docked
fi
ui_finish "UI Simulate: a body taken off a study in both layouts"

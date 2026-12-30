#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/simulate app/browser/BrowserPanel.cpp app/browser/BrowserController.cpp core/model-api/src/simulation.rs
# check-all sources: tools/ui-scripts/simulate-study-material.mitcad-ui tools/ui-scripts/simulate-study-material.json
# Study Material's body's own material and a study's override (mitcad#5925,
# app/COMMANDS.md "Study Material: the body's own material first"): the input
# script tools/ui-scripts/simulate-study-material.mitcad-ui in the Floating
# and the Docked layout on a block of steel with a static study
# (tools/ui-scripts/simulate-study-material.json): the Browser's row showing
# the steel unmarked, the panel defaulting to the body's own, an aluminum
# override said in the panel and marked in the Browser with the block's own
# material still steel, and the row's Edit taking the override off again.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-simulate-study-material-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-simulate-study-material.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$here/ui-scripts/simulate-study-material.mitcad-ui
ui_start_display

run_layout() {
  local chrome=$1 design="$WORK/study-material-$1.mitcad"
  echo "--- $chrome"
  "$CLI" run "$here/ui-scripts/simulate-study-material.json" --save "$design" > "$WORK/cli-$chrome.log" 2>&1 ||
    { cat "$WORK/cli-$chrome.log"; ui_fail "mitcad-cli"; exit 1; }
  ui_start_app --ui=qt --no-mcp --chrome="$chrome" --open "$design"
  for _ in $(seq 1 600); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$chrome: the Study Material driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$chrome: the Study Material driver failed"; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' \
    "$chrome: the body's own by default, an override said and marked, the body's own material unchanged, the override taken off"
}

run_layout floating
if ui_layout_part docked; then
  run_layout docked
fi
ui_finish "UI Simulate: Study Material's body's own material in both layouts"

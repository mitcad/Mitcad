#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/MaterialCommands.cpp app/commands/CommandSupport.cpp app/browser/BrowserPanel.cpp
# check-all sources: app/browser/DocumentSnapshot.cpp app/framework/Appearances.cpp app/MainWindow.cpp tools/cli
# check-all sources: core/model/src/document/body_grain.rs core/model/src/build/part_info.rs
# check-all sources: tools/ui-scripts/appearance-grain.mitcad-ui tools/ui-scripts/appearance-grain.json
# The Appearance tool's Grain (mitcad#4366) through the real UI, the input
# script tools/ui-scripts/appearance-grain.mitcad-ui on a design mitcad-cli
# makes (tools/ui-scripts/appearance-grain.json: a board in Wood - Pine in
# the root, another in a component whose occurrence is turned 90 degrees
# about X), in the Floating and the Docked layout: Grain Along an Edge or
# Axis with a 300 mm edge gives the body its own grain along it in one
# undo step, which the view follows; Undo and Redo; As Set when it has
# one, Along the Longer Side clears it; the design's Z origin axis picked
# for the turned board lays its grain along the design's z.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-appearance-grain-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-appearance-grain.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_LOG_PICKS=1
export MITCAD_TEST_INPUT=$here/ui-scripts/appearance-grain.mitcad-ui
"$cli" run "$here/ui-scripts/appearance-grain.json" --save "$work/appearance-grain.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail "mitcad-cli run appearance-grain.json failed"; exit 1; }
ui_start_display

# run_layout <layout>: the steps on a fresh copy of the design.
run_layout() {
  cp "$work/appearance-grain.mitcad" "$work/appearance-grain-$1.mitcad"
  ui_start_app --ui=qt --no-mcp --no-native-dialogs "--chrome=$1" --open "$work/appearance-grain-$1.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "appearance grain driver timed out ($1)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Appearance tool: grain line for 1 body(ies)' "Grain along a picked edge sent for the board ($1)"
  ui_expect_log 'Appearance tool: grain longer for 1 body(ies)' "Along the Longer Side clears it ($1)"
  ui_expect_log 'TestDriver: done' "the bodies' grain set along an edge or axis, cleared and undone ($1)"
}

run_layout floating
if ui_layout_part docked; then
  run_layout docked
fi
ui_finish 'UI appearance grain'

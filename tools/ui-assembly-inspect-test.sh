#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/Ribbon.cpp app/framework/RibbonFit.cpp app/framework/CommandLayout.cpp
# check-all sources: app/resources/layout/default.json app/MainWindowMotion.cpp app/commands/InspectCommands.cpp
# check-all sources: tools/ui-scripts/assembly-inspect.mitcad-ui tools/ui-scripts/assembly-inspect.json
# The Assembly tab's Inspect group (mitcad#7585) through the real UI, the
# shared input script tools/ui-scripts/assembly-inspect.mitcad-ui (also run
# by tools/ui-windows-assembly-inspect-test.ps1 and
# tools/ui-macos-assembly-inspect-test.sh) in the Floating and the Docked
# layout, on a block that slides on a plate, made by mitcad-cli of
# tools/ui-scripts/assembly-inspect.json: in a 1024 px wide window every
# group of the tab is in sight with its buttons; Motion Study and Measure
# start from their buttons, Interference from the group's menu; the group
# moved, hidden and brought back by Reset Toolbar.
# tools/ui-assembly-inspect-look-test.sh takes the tab's pictures.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-assembly-inspect-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
work=$root/build/ui-assembly-inspect
mkdir -p "$work"
ui_clear_design_locks "$work"
trap 'ui_cleanup' EXIT
file=$work/ui-assembly-inspect.mitcad
"$cli" run "$here/ui-scripts/assembly-inspect.json" --save "$file" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; echo "FAIL: mitcad-cli: the block on the plate"; exit 1; }
export MITCAD_TEST_INPUT=$here/ui-scripts/assembly-inspect.mitcad-ui
ui_start_display
for chrome in floating docked; do
  echo "--- $chrome"
  ui_start_app --ui=qt --no-mcp "--chrome=$chrome" --open "$file"
  for _ in $(seq 1 600); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the driver timed out ($chrome)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "the driver failed ($chrome)"; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "the Assembly tab's Inspect group at 1024 px ($chrome)"
done
ui_finish 'UI Assembly tab Inspect group test'

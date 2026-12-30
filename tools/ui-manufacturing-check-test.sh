#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/ManufacturingCheck.cpp app/commands/ManufacturingCheckCommand.cpp
# check-all sources: app/commands/ManufacturingCheckView.cpp app/MainWindowManufacturingCheck.cpp
# check-all sources: app/framework/CommandSession.cpp app/framework/CommandPanel.cpp app/MainWindowNoticeHover.cpp
# check-all sources: app/browser/BrowserPanel.cpp app/browser/BrowserController.cpp app/build/BuildLists.cpp
# check-all sources: core/model-api/src/manufacturing_check.rs core/model-api/src/manufacturing_check
# check-all sources: core/model-leaves/src/manufacturing core/model/src/document/manufacturing_method.rs
# check-all sources: core/model/src/document/manufacturing_analysis.rs tools/cli
# check-all sources: tools/ui-scripts/manufacturing-check.json tools/ui-scripts/manufacturing-check.mitcad-ui
# Manufacturing Check (mitcad#7292) through the real UI, the shared input
# script tools/ui-scripts/manufacturing-check.mitcad-ui (also run by
# tools/ui-windows-manufacturing-check-test.ps1 and
# tools/ui-macos-manufacturing-check-test.sh) on the three components
# mitcad-cli makes of tools/ui-scripts/manufacturing-check.json: a sheet
# part with a hole near its bend, a block of no method and a printed block.
# The finding pointed at and clicked, a method chosen in the panel and seen
# in the Bill of Materials, a limit changed and brought back, an edit that
# cures the finding, and the check kept and opened again; the saved file is
# checked here. The pictures stay in the work folder
# (build/ui-manufacturing-check, written again by the next run).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-manufacturing-check-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# Work folder in the build tree, read after the run: its pictures are for a person
# to look at.
work=$root/build/ui-manufacturing-check
mkdir -p "$work"
# Without the design locks of a run stopped while its design was open (mitcad#6030).
ui_clear_design_locks "$work"
trap 'ui_cleanup' EXIT
file=$work/manufacturing-check.mitcad
"$cli" run "$here/ui-scripts/manufacturing-check.json" --save "$file" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; echo "FAIL: mitcad-cli: the three components"; exit 1; }
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/manufacturing-check.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$file"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.1
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'the driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail 'the driver failed'; exit 1; }
UI_RUNNER=""
ui_expect_log 'TestDriver: done' 'the check, its findings, a method, a limit, an edit and the kept check'
kept=$(jq -c '[.analyses[] | [.name, .type, .limits.hole_to_bend == 3, .visible]]' "$file") || ui_fail "cannot read $file"
[ "$kept" = '[["Manufacturing1","manufacturing",true,false]]' ] || ui_fail "the saved check: $kept"
echo "ok   the check is in the saved file with its limit"
for picture in manufacturing-check.png manufacturing-check-pointed.png manufacturing-check-milled.png; do
  [ -s "$work/$picture" ] || ui_fail "no picture $picture"
done
ui_finish 'UI manufacturing check test'

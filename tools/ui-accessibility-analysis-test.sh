#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/AccessibilityAnalysis.cpp app/commands/AccessibilityAnalysis.hpp app/commands/InspectCommands.cpp
# check-all sources: app/commands/PrintAnalysis.cpp app/commands/PrintAnalysis.hpp app/MainWindowPrintAnalysis.cpp
# check-all sources: app/framework/ResultRows.cpp app/framework/CommandSession.cpp app/view/PrintOverlay.cpp app/browser
# check-all sources: core/model-leaves/src/accessibility.rs core/model/src/document/accessibility_analyses.rs
# check-all sources: core/model-api/src/accessibility.rs
# check-all sources: tools/ui-scripts/accessibility-analysis.mitcad-ui tools/ui-scripts/accessibility-analysis.json tools/cli
# Accessibility Analysis (mitcad#2638) through the real UI, the shared input
# script tools/ui-scripts/accessibility-analysis.mitcad-ui (also run by
# tools/ui-windows-accessibility-analysis-test.ps1 and
# tools/ui-macos-accessibility-analysis-test.sh) on the block with a pocket
# cut from its bottom that mitcad-cli makes of
# tools/ui-scripts/accessibility-analysis.json. Inspect > Accessibility
# Analysis reaches only the top from +Z, the bottom and the pocket's closed
# end from -Z, the sides too and the pocket partly with a 5 mm tool, the
# same from the XY plane; the result rows paint their faces and show them;
# OK keeps it as Accessibility1, which is computed again when the pocket's
# parameter changes, hidden, shown, edited, saved (checked in the file
# here), deleted and undone. The view's pictures stay in the work folder
# (build/ui-accessibility-analysis, overwritten by the next run; a picture
# is copied to the path given).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-accessibility-analysis-test.sh [screenshot.png]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
shot=${1:-}
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
work=$root/build/ui-accessibility-analysis
mkdir -p "$work"
# Without the design locks of a run stopped while its design was open (mitcad#6030).
ui_clear_design_locks "$work"
trap 'ui_cleanup' EXIT
file=$work/pocket-block.mitcad
"$cli" run "$here/ui-scripts/accessibility-analysis.json" --save "$file" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; echo "FAIL: mitcad-cli: the block with a pocket"; exit 1; }
export MITCAD_TEST_INPUT=$here/ui-scripts/accessibility-analysis.mitcad-ui
export MITCAD_TEST_WORK=$work
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$file"
for _ in $(seq 1 1500); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "accessibility analysis driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""
ui_expect_log 'Inspect Accessibility Analysis: direction (0, 0, 1), tool radius 0 mm' 'from +Z by a ray'
ui_expect_log 'tool radius 5 mm, 0 obstacle(s): Body1 accessible 4400.0 mm^2' 'a 5 mm tool'
ui_expect_log 'Panel Accessibility Analysis result Partly accessible hovered: 5 places' 'a row paints its faces'
ui_expect_log 'Accessibility Analysis: shows box:' 'a row shows its faces'
ui_expect_log 'Kept Accessibility Analysis as Accessibility1' 'kept in the document'
ui_expect_log 'partly 1600.0 mm^2 (22.2 %)' 'computed again after the parameter changed'
ui_expect_log 'Deleted analysis Accessibility1' 'deleted from its context menu'
ui_expect_log 'TestDriver: done' 'Accessibility Analysis through the UI'
grep -q '"type": "accessibility"' "$file" || ui_fail "no accessibility analysis in the saved file"
grep -q '"name": "Accessibility1"' "$file" || ui_fail "no Accessibility1 in the saved file"
echo "ok   the analysis is in the saved file"
for picture in accessibility-up.png accessibility-tool.png; do
  [ -s "$work/$picture" ] || ui_fail "no picture $picture"
done
echo "ok   pictures of the faces: $work/accessibility-up.png, $work/accessibility-tool.png"
[ -n "$shot" ] && cp "$work/accessibility-tool.png" "$shot"
ui_finish 'UI accessibility analysis test'

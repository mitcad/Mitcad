#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/ThicknessAnalysis.cpp app/commands/ThicknessAnalysis.hpp app/commands/InspectCommands.cpp
# check-all sources: app/commands/PrintAnalysis.cpp app/commands/PrintAnalysis.hpp app/MainWindowPrintAnalysis.cpp
# check-all sources: app/view/PrintOverlay.cpp app/view/PrintOverlay.hpp app/browser
# check-all sources: core/model/src/document/thickness_analysis.rs core/model-leaves/src/print_analysis.rs core/model-api/src/print.rs
# check-all sources: tools/ui-scripts/thickness-analysis.mitcad-ui tools/ui-scripts/thickness-analysis.json tools/cli
# Thickness Analysis (mitcad#2639) through the real UI, the shared input
# script tools/ui-scripts/thickness-analysis.mitcad-ui (also run by
# tools/ui-windows-thickness-analysis-test.ps1 and
# tools/ui-macos-thickness-analysis-test.sh) on the plate with a boss
# mitcad-cli makes of tools/ui-scripts/thickness-analysis.json. Inspect >
# Thickness Analysis colors the faces from the thinnest wall, 2 mm, to the
# thickest, 40 mm (along the plate from its side), both marked; its own
# limits of 2.5 and 4 mm mark the plate's top and bottom and the walls over
# 4 mm; the Color Scale between the limits; OK keeps it as Thickness1, which
# is hidden, shown, edited, saved (checked in the file here), deleted and
# undone. The view's pictures stay in the work folder
# (build/ui-thickness-analysis, overwritten by the next run; a picture is
# copied to the path given).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-thickness-analysis-test.sh [screenshot.png]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
shot=${1:-}
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
work=$root/build/ui-thickness-analysis
mkdir -p "$work"
# Without the design locks of a run stopped while its design was open (mitcad#6030).
ui_clear_design_locks "$work"
trap 'ui_cleanup' EXIT
file=$work/thickness-analysis-part.mitcad
"$cli" run "$here/ui-scripts/thickness-analysis.json" --save "$file" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; echo "FAIL: mitcad-cli: the plate with a boss"; exit 1; }
export MITCAD_TEST_INPUT=$here/ui-scripts/thickness-analysis.mitcad-ui
export MITCAD_TEST_WORK=$work
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$file"
for _ in $(seq 1 1500); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "thickness analysis driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""
ui_expect_log 'Inspect Thickness Analysis: thinnest 2.000 mm on Body1, thickest 40.000 mm on Body1' 'the thinnest and the thickest wall'
ui_expect_log 'over 4 mm: ' 'the walls over a maximum of 4 mm'
ui_expect_log 'Kept Thickness Analysis as Thickness1' 'kept in the document'
ui_expect_log 'Deleted analysis Thickness1' 'deleted from its context menu'
ui_expect_log 'TestDriver: done' 'Thickness Analysis through the UI'
grep -q '"type": "thickness"' "$file" || ui_fail "no thickness analysis in the saved file"
grep -q '"name": "Thickness1"' "$file" || ui_fail "no Thickness1 in the saved file"
echo "ok   the analysis is in the saved file"
for picture in thickness-found.png thickness-limits.png; do
  [ -s "$work/$picture" ] || ui_fail "no picture $picture"
done
echo "ok   pictures: $work/thickness-found.png, $work/thickness-limits.png"
[ -n "$shot" ] && cp "$work/thickness-limits.png" "$shot"
ui_finish 'UI thickness analysis test'

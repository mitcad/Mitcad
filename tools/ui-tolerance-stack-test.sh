#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/ToleranceStack.cpp app/commands/ToleranceStack.hpp app/commands/InspectCommands.cpp
# check-all sources: app/commands/ToleranceStackResult.cpp app/commands/ToleranceStackResult.hpp app/build/ListTables.cpp
# check-all sources: app/view/MeasurementWire.cpp app/view/MeasurementWire.hpp app/browser
# check-all sources: core/model/src/document/tolerance_stack.rs core/model/src/document/analyses.rs
# check-all sources: core/model-api/src/tolerance_stack.rs core/model-base/src/tolerance_stack.rs
# check-all sources: tools/ui-scripts/tolerance-stack.mitcad-ui tools/ui-scripts/tolerance-stack.json tools/cli
# Tolerance Stack (mitcad#7237) through the real UI, the shared input script
# tools/ui-scripts/tolerance-stack.mitcad-ui (also run by
# tools/ui-windows-tolerance-stack-test.ps1 and
# tools/ui-macos-tolerance-stack-test.sh) on the shaft and housing
# mitcad-cli makes of tools/ui-scripts/tolerance-stack.json, the user
# guide's example: the gap picked in the model, five dimensions picked and
# typed, -0.1 to 0.7 mm in the worst case and 0.1 to 0.5 by statistics; the
# table copied, saved as CSV and printed; kept, duplicated, a closer
# tolerance; saved (checked in the file here). The pictures, light in
# millimeters and dark in inches, stay in the work folder
# (build/ui-tolerance-stack, overwritten by the next run; the first is
# copied to the path given).
#
# Qt's GTK platform theme gives the palettes (QT_QPA_PLATFORMTHEME=gtk3):
# the generic one ignores the steps' color-scheme request.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-tolerance-stack-test.sh [screenshot.png]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
shot=${1:-}
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
work=$root/build/ui-tolerance-stack
mkdir -p "$work"
ui_clear_design_locks "$work"
trap 'ui_cleanup' EXIT
export QT_QPA_PLATFORMTHEME=gtk3
unset GTK_THEME MITCAD_TEST_COLOR_SCHEME
file=$work/tolerance-stack.mitcad
"$cli" run "$here/ui-scripts/tolerance-stack.json" --save "$file" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; echo "FAIL: mitcad-cli: the shaft and housing"; exit 1; }
# An earlier run's PDF says nothing about this one.
: > "$work/tolerance-stack.pdf"
# Nor its CSV, moved away: over a file that exists the save dialog asks.
[ ! -e "$work/tolerance-stack.csv" ] || mv -f -- "$work/tolerance-stack.csv" "$work/tolerance-stack.earlier.csv"
export MITCAD_TEST_INPUT=$here/ui-scripts/tolerance-stack.mitcad-ui
export MITCAD_TEST_WORK=$work
ui_start_display
ui_start_app --ui=qt --no-mcp --no-native-dialogs --open "$file"
for _ in $(seq 1 1500); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "tolerance stack driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""
ui_expect_log 'nominal 0.3; model 0.3 adds up; worst case -0.1 to 0.7 fails, under 0.15, over 0.1' 'the worst case'
ui_expect_log 'Tolerance stack saved as CSV: tolerance-stack.csv' 'the table saved as CSV'
ui_expect_log 'Printed tolerance stack: ' 'the table printed'
ui_expect_log 'Kept Tolerance Stack as ToleranceStack1' 'kept in the document'
ui_expect_log 'TestDriver: done' 'Tolerance Stack through the UI'
grep -q '"type": "tolerance_stack"' "$file" || ui_fail "no tolerance stack in the saved file"
grep -q '"name": "ToleranceStack1"' "$file" || ui_fail "no ToleranceStack1 in the saved file"
grep -q '"name": "ToleranceStack1 (2)"' "$file" || ui_fail "no copy of ToleranceStack1 in the saved file"
echo "ok   the stack and its copy are in the saved file"
[ "$(head -c 5 "$work/tolerance-stack.pdf")" = "%PDF-" ] || ui_fail "the printed table is no PDF"
echo "ok   the printed table: $work/tolerance-stack.pdf"
for picture in light dark-inch; do
  [ -s "$work/tolerance-stack-$picture.png" ] || ui_fail "no picture tolerance-stack-$picture.png"
done
echo "ok   pictures of the panel and the view: $work/tolerance-stack-light.png, $work/tolerance-stack-dark-inch.png"
[ -n "$shot" ] && cp "$work/tolerance-stack-light.png" "$shot"
ui_finish 'UI tolerance stack test'

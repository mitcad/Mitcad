#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SymmetryCheck.cpp app/commands/SymmetryCheck.hpp app/commands/InspectCommands.cpp
# check-all sources: app/commands/PrintAnalysis.cpp app/commands/PrintAnalysis.hpp app/MainWindowPrintAnalysis.cpp
# check-all sources: app/view/PrintOverlay.cpp app/view/PrintOverlay.hpp app/browser
# check-all sources: core/model/src/document/analyses.rs core/model-api/src/reference/construction-measure.md
# check-all sources: tools/ui-scripts/symmetry-check.mitcad-ui tools/ui-scripts/symmetry-check.json tools/cli
# Symmetry Check (mitcad#3867) through the real UI, the shared input script
# tools/ui-scripts/symmetry-check.mitcad-ui (also run by
# tools/ui-windows-symmetry-check-test.ps1 and
# tools/ui-macos-symmetry-check-test.sh) on the 20 mm box centered on the
# origin mitcad-cli makes of tools/ui-scripts/symmetry-check.json. Inspect >
# Symmetry Check waits for the plane; the origin's YZ plane makes every
# face symmetric and the body symmetric within 0.01 mm, the view's legend
# naming the three classes; a tolerance of 0.05 mm likewise; OK keeps it as
# Symmetry1, which is hidden, shown, edited, saved (checked in the file
# here), deleted and undone. The view's picture stays in the work folder
# (build/ui-symmetry-check, overwritten by the next run; it is copied to
# the path given).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-symmetry-check-test.sh [screenshot.png]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
shot=${1:-}
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
work=$root/build/ui-symmetry-check
mkdir -p "$work"
# Without the design locks of a run stopped while its design was open (mitcad#6030).
ui_clear_design_locks "$work"
trap 'ui_cleanup' EXIT
file=$work/symmetry-box.mitcad
"$cli" run "$here/ui-scripts/symmetry-check.json" --save "$file" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; echo "FAIL: mitcad-cli: the centered box"; exit 1; }
export MITCAD_TEST_INPUT=$here/ui-scripts/symmetry-check.mitcad-ui
export MITCAD_TEST_WORK=$work
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$file"
for _ in $(seq 1 1500); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "symmetry check driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""
ui_expect_log 'Inspect Symmetry Check: asks: Select the plane of symmetry' 'waits for the plane'
ui_expect_log 'Inspect Symmetry Check: plane (0, 0, 0) normal' 'the plane of the YZ reference'
ui_expect_log 'Body1 symmetric 6 face(s) 2400.0 mm^2 (100.0 %), asymmetric 0 face(s) 0.0 mm^2 (0.0 %), unique 0 face(s) 0.0 mm^2 (0.0 %), symmetric within 0.01 mm' 'every face symmetric within 0.01 mm'
ui_expect_log 'Kept Symmetry Check as Symmetry1' 'kept in the document'
ui_expect_log 'Deleted analysis Symmetry1' 'deleted from its context menu'
ui_expect_log 'TestDriver: done' 'Symmetry Check through the UI'
grep -q '"type": "symmetry"' "$file" || ui_fail "no symmetry analysis in the saved file"
grep -q '"name": "Symmetry1"' "$file" || ui_fail "no Symmetry1 in the saved file"
echo "ok   the analysis is in the saved file"
[ -s "$work/symmetry-yz.png" ] || ui_fail "no picture symmetry-yz.png"
echo "ok   picture: $work/symmetry-yz.png"
[ -n "$shot" ] && cp "$work/symmetry-yz.png" "$shot"
ui_finish 'UI symmetry check test'

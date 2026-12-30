#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/InspectCommands.cpp app/commands/InterferenceResult.cpp app/commands/AcceptOverlapDialog.cpp
# check-all sources: app/framework/ResultRows.cpp app/framework/CommandPanel.cpp app/framework/CommandSession.cpp app/framework/Command.hpp
# check-all sources: core/model/src/document/accepted_overlaps.rs core/model-leaves/src/overlap_extent.rs
# check-all sources: core/model-api/src/accepted_overlaps.rs core/model-api/src/analysis.rs
# check-all sources: app/MainWindowPanelHelp.cpp
# check-all sources: tools/ui-scripts/accepted-overlaps.json tools/ui-scripts/accepted-overlaps.mitcad-ui
# Overlaps accepted in the Interference panel (mitcad#7242), through the real
# UI: the steps tools/ui-scripts/accepted-overlaps.mitcad-ui on the four
# blocks mitcad-cli makes of tools/ui-scripts/accepted-overlaps.json. First a pair accepted and
# no longer accepted from the keyboard alone (mitcad#7579). Then a pin's
# overlap accepted with a note by the button under the rows, the group
# Accepted opened,
# another pair accepted by its context menu, the pin's pair listed again as
# Grown once it goes deeper, accepted by wider limits, and Stop Accepting;
# saved (checked in the file here). The pictures of the panel, light and
# dark, stay in the work folder (build/ui-accepted-overlaps, overwritten by
# the next run; one is copied to the path given).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-accepted-overlaps-test.sh [screenshot.png]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
shot=${1:-}
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# Work folder in the build tree, read after the run: its pictures are for a person
# to look at.
work=$root/build/ui-accepted-overlaps
mkdir -p "$work"
# Without the design locks of a run stopped while its design was open (mitcad#6030).
ui_clear_design_locks "$work"
trap 'ui_cleanup' EXIT
file=$work/accepted-overlaps.mitcad
"$cli" run "$here/ui-scripts/accepted-overlaps.json" --save "$file" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; echo "FAIL: mitcad-cli: the four blocks"; exit 1; }
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/accepted-overlaps.mitcad-ui
# Qt's GTK platform theme gives the palettes: the generic one has no dark
# scheme and ignores the script's color-scheme request (the dark pictures).
export QT_QPA_PLATFORMTHEME=gtk3
unset GTK_THEME MITCAD_TEST_COLOR_SCHEME
ui_start_display
ui_start_app --ui=qt --no-mcp --chrome=floating --open "$file"
for _ in $(seq 1 1500); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "the driver failed"; exit 1; }
UI_RUNNER=""
ui_expect_log 'TestDriver: done' 'the shared steps'
ui_expect_log 'Panel Interference result command Accept Overlap…: Body1 × Body2' 'accepted by the button'
ui_expect_log 'Panel Interference result command Stop Accepting: 1 Body1 × Body2' 'no longer accepted, from the keyboard'
ui_expect_log 'Inspect Interference: Body1 x Body2: 600 (grown, accepted 400)' 'the pin deeper: grown'
ui_expect_log 'Panel Interference result command Stop Accepting: 1 Body3 × Body4' 'no longer accepted'
jq -e '.accepted_overlaps | length == 1 and .[0].note == "H7/p6 press fit"
       and ((.[0].extent.volume - 400) | fabs) < 0.001 and ((.[0].extent.depth - 2) | fabs) < 0.001
       and .[0].limits.volume == 60 and .[0].limits.depth == 1.5' "$file" > /dev/null ||
  ui_fail "the saved accepted overlaps: $(jq -c .accepted_overlaps "$file")"
echo "ok   the accepted overlap is in the saved file"
for picture in dialog light dark grown-light grown-dark; do
  [ -s "$work/accepted-overlaps-$picture.png" ] || ui_fail "no picture accepted-overlaps-$picture.png"
done
echo "ok   pictures: $work/accepted-overlaps-light.png, $work/accepted-overlaps-grown-dark.png"
[ -n "$shot" ] && cp "$work/accepted-overlaps-grown-light.png" "$shot"
ui_finish 'UI accepted overlaps test'

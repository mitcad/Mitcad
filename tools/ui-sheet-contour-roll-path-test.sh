#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SheetCommands.cpp app/commands/CommandSupport.cpp
# check-all sources: app/framework/CommandSession.cpp app/framework/CommandPanel.cpp
# check-all sources: app/framework/TestDriver.cpp core/model/src/sheet core/model-leaves/src/sheet core/model/src/features/sheet_contour_roll.rs
# check-all sources: core/model-base/src/sheet_rolled.rs tools/cli
# check-all sources: tools/ui-scripts/sheet-contour-roll-path.mitcad-ui tools/ui-scripts/sheet-contour-roll-path.json
# Contour Roll along a path through the real UI (mitcad#5270, the inputs of
# mitcad#5243) in the Floating layout: the input script
# tools/ui-scripts/sheet-contour-roll-path.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/sheet-contour-roll-path.json: sheet
# rules, the profile of a U channel and a path of a line, an arc and a
# line). Roll Along (Axis, Path) shows Path in place of Axis and hides
# Rolled Angle, Reverse and Operation; the path's curves picked into Path;
# the status line says the blank's size and the arc's neutral radius for
# the K-factor, Section K-Factor 0.85 and 0.5 typed; OK builds the sheet,
# and the roll edited loads Roll Along, the path and the method's value.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sheet-contour-roll-path-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-sheet-contour-roll-path.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/sheet-contour-roll-path.mitcad-ui
design=$work/sheet-contour-roll-path.mitcad
"$cli" run "$here/ui-scripts/sheet-contour-roll-path.json" --save "$design" || exit 1
ui_start_display

echo "=== Contour Roll along a path, Floating"
ui_start_app --ui=qt --no-mcp --open "$design" --chrome=floating
for _ in $(seq 1 1500); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the Contour Roll path driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""
ui_expect_log 'Command Contour Roll started' "the command started"
ui_expect_log 'the blank is 543.533 mm long and 70.566 mm wide' "the status line at Section K-Factor 0.85"
ui_expect_log 'Added contour roll along a path, section K-factor 0.5' "the roll along the path added"
ui_expect_log 'TestDriver: done' "the roll made through the panel"
ui_finish 'UI sheet contour roll path'

#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/PatternCommands.cpp app/commands/PatternOptions.cpp app/commands/MoveTarget.cpp
# check-all sources: core/model/src/features/component_pattern.rs core/model/src/features/pattern.rs tools/cli
# check-all sources: tools/ui-scripts/component-to-object.mitcad-ui tools/ui-scripts/component-to-object.json
# check-all sources: tools/ui-scripts/component-to-object-check.json
# Rectangular Pattern, Pattern Type Components, Distance Type To Object
# (mitcad#6559, GitHub mitcad/Mitcad#1914) through the real UI: the input
# script tools/ui-scripts/component-to-object.mitcad-ui on the design
# mitcad-cli makes (tools/ui-scripts/component-to-object.json). Part:1 up to
# a construction plane of Rail:1, 4 with an offset of 2 mm, From its own
# side picked in the view; the pattern made, edited to Symmetric with its
# picks loaded, saved. mitcad-cli then checks the copies' places and that
# they follow the plane when it moves
# (tools/ui-scripts/component-to-object-check.json).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-component-to-object-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# Work folder in the build tree, read after the run: its pictures are for a person
# to look at.
work=$root/build/ui-component-to-object
mkdir -p "$work"
# Without the design locks of a run stopped while its design was open (mitcad#6030).
ui_clear_design_locks "$work"
trap 'ui_cleanup' EXIT
design=$work/component-to-object.mitcad
"$cli" run "$here/ui-scripts/component-to-object.json" --save "$design" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; echo "FAIL: mitcad-cli: the design"; exit 1; }
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/component-to-object.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$design"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'the driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail 'the driver failed or the application ended'; exit 1; }
UI_RUNNER=""
# (ui_expect_log takes the text as it stands, not a pattern.)
ui_expect_log 'Added rectangular pattern of 1 components: direction 1 one direction, quantity 4, to object, offset 2 mm' \
  'Part:1 patterned to the plane of Rail:1'
ui_expect_log 'Editing F3 with Rectangular Pattern' 'the pattern edited'
ui_expect_log 'TestDriver: done' 'To Object for Components'
"$cli" run "$here/ui-scripts/component-to-object-check.json" --open "$design" > "$work/check.log" 2>&1 ||
  { cat "$work/check.log"; ui_fail 'the copies are not spread up to the plane'; exit 1; }
echo "ok   the copies spread up to the plane and follow it"
ui_finish 'UI Rectangular Pattern of components To Object'

#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/InspectCommands.cpp app/commands/MeasuredParameterCommand.cpp
# check-all sources: app/framework/CommandSession.cpp app/framework/ResultRows.cpp app/framework/Command.hpp
# check-all sources: app/view/MeasureReadoutOverlay.cpp core/model/src/features/measured_parameter.rs
# check-all sources: tools/ui-scripts/measured-parameter.mitcad-ui tools/ui-scripts/measured-parameter.json
# Make Parameter… in Measure (mitcad#4708, GitHub mitcad/Mitcad#1590)
# through the real UI: the input script
# tools/ui-scripts/measured-parameter.mitcad-ui on the design mitcad-cli
# makes of tools/ui-scripts/measured-parameter.json. Three top edges of a
# box by Ctrl + click (Total length 100 mm); the row's context menu offers
# Copy and Make Parameter…, which asks for the name (total_length1
# proposed) and adds MeasuredParameter1, listed in Edit Parameters with its
# value; Edit Feature opens its panel with its edges; one Undo takes it and
# its parameter away; Measure opened over another command's panel offers
# Copy alone.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-measured-parameter-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# The design and the log, written again by each run.
work=$root/build/ui-measured-parameter
mkdir -p "$work"
# Without the design locks of a run stopped while its design was open (mitcad#6030).
ui_clear_design_locks "$work"
trap 'ui_cleanup' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/measured-parameter.mitcad-ui
"$cli" run "$here/ui-scripts/measured-parameter.json" --save "$work/box.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail "mitcad-cli"; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/box.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail 'the Make Parameter driver timed out'
wait "$UI_RUNNER" ||
  ui_fail "the Make Parameter driver failed: $(grep -E 'TestDriver|^Make Parameter|^Panel Measure result|^Context menu' "$UI_LOG" | tail -12)"
UI_RUNNER=""
ui_expect_log 'TestDriver: done' 'Make Parameter… adds a measured parameter, edited and undone; not offered over a command'
ui_expect_log 'Make Parameter: total_length1 = ' 'the Total length kept as total_length1'
ui_finish 'UI Measure Make Parameter'

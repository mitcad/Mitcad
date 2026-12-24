#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/InspectCommands.cpp app/commands/MeasuredParameterCommand.cpp
# check-all sources: app/commands/CommandSupport.cpp app/framework/CommandSession.cpp
# check-all sources: core/model/src/features/measured_parameter.rs core/model/src/features/bound_length.rs
# check-all sources: tools/ui-scripts/measured-parameter-active.mitcad-ui tools/ui-scripts/measured-parameter-active.json
# Make Parameter… in Measure while a sub-component is active (mitcad#4787)
# through the real UI: the input script
# tools/ui-scripts/measured-parameter-active.mitcad-ui on the design
# mitcad-cli makes of tools/ui-scripts/measured-parameter-active.json. With
# Frame active, a Total length of its box's edges and the Length of an edge
# of Pin's box (placed in Frame) become measured parameters in Frame's
# timeline whose picks Frame reads (no path for its own box, Pin's
# occurrence for Pin's); both hold and follow their boxes' lengths; Edit
# Feature keeps the picks; an edge of the root's box, which Frame cannot
# reach, is refused with the reason.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-measured-parameter-active-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# The design and the log, written again by each run.
work=$root/build/ui-measured-parameter-active
mkdir -p "$work"
# Without the design locks of a run stopped while its design was open (mitcad#6030).
ui_clear_design_locks "$work"
trap 'ui_cleanup' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/measured-parameter-active.mitcad-ui
"$cli" run "$here/ui-scripts/measured-parameter-active.json" --save "$work/assembly.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail "mitcad-cli"; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/assembly.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail 'the Make Parameter driver timed out'
wait "$UI_RUNNER" ||
  ui_fail "the Make Parameter driver failed: $(grep -E 'TestDriver|^Make Parameter|^Panel Measure result|^Context menu' "$UI_LOG" | tail -12)"
UI_RUNNER=""
ui_expect_log 'TestDriver: done' 'Make Parameter… in an active sub-component: its picks read from there, outside picks refused'
ui_expect_log 'Make Parameter: total_length1 = ' "the Total length of Frame's edges kept as total_length1"
ui_expect_log 'Make Parameter: length1 = ' "the Length of Pin's edge kept as length1"
ui_expect_log 'Make Parameter: refused: ' "the root's edge refused"
ui_finish 'UI Measure Make Parameter in a sub-component'

#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/ParameterNameDialog.cpp app/framework/ParameterSuggest.cpp
# check-all sources: app/framework/CommandSession.cpp app/browser/ParametersDialog.cpp
# check-all sources: core/expr/src/names.rs core/model-api/src/evaluate.rs
# check-all sources: tools/ui-scripts/make-parameter-name.mitcad-ui tools/ui-scripts/measured-parameter.json
# A parameter's name checked where it is typed (mitcad#6560, GitHub
# mitcad/Mitcad#1916) through the real UI: the input script
# tools/ui-scripts/make-parameter-name.mitcad-ui on the design mitcad-cli
# makes of tools/ui-scripts/measured-parameter.json. Measure's Make
# Parameter… refuses Pattern Extent, mm, 1a and a taken name in its dialog,
# each with its reason and OK disabled, and takes PatternExtent; Edit
# Parameters' empty row and rename and a panel's value field give the same
# reason for a b.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-make-parameter-name-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# The design and the log, written again by each run.
work=$root/build/ui-make-parameter-name
mkdir -p "$work"
# Without the design locks of a run stopped while its design was open (mitcad#6030).
ui_clear_design_locks "$work"
trap 'ui_cleanup' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/make-parameter-name.mitcad-ui
"$cli" run "$here/ui-scripts/measured-parameter.json" --save "$work/box.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail "mitcad-cli"; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/box.mitcad"
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail 'the parameter name driver timed out'
wait "$UI_RUNNER" ||
  ui_fail "the parameter name driver failed: $(grep -E 'TestDriver|^Parameter name|^Make Parameter|^New user parameter|^Parameter gap|^Box Height' "$UI_LOG" | tail -12)"
UI_RUNNER=""
ui_expect_log 'TestDriver: done' 'a bad parameter name is refused where it is typed, with its reason'
ui_expect_log 'Make Parameter: PatternExtent = ' 'the measured distance kept as PatternExtent'
ui_finish 'UI parameter names checked where they are typed'

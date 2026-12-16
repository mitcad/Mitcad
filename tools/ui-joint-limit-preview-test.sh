#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowJoints.cpp app/commands/JointCommands.cpp
# check-all sources: app/framework/CommandSession.cpp app/framework/CommandSessionPicks.cpp
# check-all sources: app/framework/CommandPanel.cpp app/framework/ParameterField.cpp
# check-all sources: core/model/src/features/joint.rs core/model/src/features/constraint_set.rs tools/cli
# check-all sources: tools/ui-scripts/joint-limit-preview.mitcad-ui tools/ui-scripts/joint-limit-preview.json
# The limit fields previewed (mitcad#5096) through the real UI, the input
# script tools/ui-scripts/joint-limit-preview.mitcad-ui, on a design that
# mitcad-cli makes (tools/ui-scripts/joint-limit-preview.json): in the
# Joint panel a slider's and a revolute's Minimum, Maximum and Rest Value
# typed, stepped or clicked show the moving component at that value, a
# refused minimum moves nothing, another field puts it back, Play stops
# when Minimum takes the keyboard, and OK keeps the joint's definition
# (no position); the same for a Constraint Set row and in As-Built Joint.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-joint-limit-preview-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-joint-limit-preview.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/joint-limit-preview.mitcad-ui
"$cli" run "$here/ui-scripts/joint-limit-preview.json" --save "$work/joint-limit-preview.mitcad" \
  > "$work/cli.log" 2>&1 || { cat "$work/cli.log"; ui_fail 'mitcad-cli: the design'; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/joint-limit-preview.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'limit preview driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Preview Joint: at the value of max_tz' 'a slider shown at the Maximum typed'
ui_expect_log 'Preview Joint: at the value of min_rz' 'a revolute shown at its Minimum'
ui_expect_log 'Animation of Joint stopped: a limit field took the keyboard' 'Play stopped by a limit field'
ui_expect_log 'Preview Constraint Set: at the value of rows.0.max' 'a constraint row shown at its Maximum'
ui_expect_log 'Preview As-Built Joint: at the value of max_tz' 'an as-built slider shown at its Maximum'
ui_expect_log 'Edited F9' 'the panels committed their definitions'
ui_expect_log 'TestDriver: done' 'the limit fields previewed in Joint, Constraint Set and As-Built Joint'
ui_finish 'UI the limit fields of the joint panels previewed'

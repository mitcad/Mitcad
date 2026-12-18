#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowMovement.cpp app/motion/MovementLevels.cpp app/MainWindowJoints.cpp
# check-all sources: app/files/MainWindowLocks.cpp app/MainWindowJobs.cpp app/files/ProjectIndicator.cpp
# check-all sources: core/model/src/document/movement.rs core/model/src/document/joints.rs core/model/src/policy.rs
# check-all sources: core/model-api/src/movement_levels.rs tools/cli
# check-all sources: tools/ui-scripts/movement-levels.mitcad-ui tools/ui-scripts/movement-levels.json
# The Mode's movement levels (mitcad#5279, GitHub mitcad/Mitcad#1701)
# through the real UI, the input script
# tools/ui-scripts/movement-levels.mitcad-ui, on three cylinders that
# mitcad-cli makes (tools/ui-scripts/movement-levels.json): at Joints a drag
# on the component no joint holds selects with a window and the jointed one
# moves along its slider; at Play the loose one is posed and the jointed one
# shown moved, the design unmodified; opened read-only, the window is at
# Play and a drag poses the loose one.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-movement-levels-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-movement-levels.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/movement-levels.mitcad-ui
"$cli" run "$here/ui-scripts/movement-levels.json" --save "$work/movement-levels.mitcad" \
  > "$work/cli.log" 2>&1 || { cat "$work/cli.log"; ui_fail 'mitcad-cli: the design'; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/movement-levels.mitcad"
for _ in $(seq 1 1200); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'movement levels driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Mode: Joints (chosen)' 'the Mode chosen at Joints'
ui_expect_log 'Dragged Stem:1 to (' 'at Joints the jointed component moved along its slider'
ui_expect_log 'Play: Stem:1 shown moved along its joints, nothing kept' 'at Play the jointed component shown moved'
ui_expect_log 'Mode: Play (the design is read-only)' 'the read-only window at Play'
ui_expect_log 'TestDriver: done' 'the movement levels'
ui_finish 'UI movement levels of components'

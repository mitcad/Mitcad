#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/JointCommands.cpp app/browser/JointHolderQuestion.cpp
# check-all sources: core/model/src/constraints.rs core/model/src/features/constraint_set.rs
# check-all sources: core/model/src/document/joints.rs core/model-api/src/joints.rs
# check-all sources: tools/ui-scripts/constraint-width.mitcad-ui tools/ui-scripts/constraint-width.json
# Constraint's Center between two faces on each side, held parallel
# (mitcad#3495), through the real UI, the input script
# tools/ui-scripts/constraint-width.mitcad-ui on a design that mitcad-cli
# makes (tools/ui-scripts/constraint-width.json): a block centered by its
# width between a base's two sides with Second Face, Second Moving Face and
# Parallel, without midplanes; edited in the Constraint panel (Parallel
# off, the width kept); Undo takes the edit and the constraint back.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-constraint-width-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-constraint-width.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/constraint-width.mitcad-ui
"$cli" run "$here/ui-scripts/constraint-width.json" --save "$work/constraint-width.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/constraint-width.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'constraint width driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Constraint Second Moving Face: 1 face' 'the second moving face picked'
ui_expect_log 'Added constraint Constraint1: center placed, moved O2' 'OK added the width center'
ui_expect_log 'Editing F3 with Constraint' 'the width center edited in the Constraint panel'
ui_expect_log 'Edited F3' 'the edit'
ui_expect_log 'TestDriver: done' 'the width center authored, edited and undone'
ui_finish 'UI Constraint Width'

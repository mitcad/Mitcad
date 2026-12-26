#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/JointCommands.cpp app/commands/ExplodeCommands.cpp app/commands/PatternCommands.cpp
# check-all sources: app/commands/MoveCommands.cpp app/commands/MoveTarget.cpp app/commands/CutContext.cpp
# check-all sources: app/commands/CommandSupport.cpp core/model/src/features/component_pattern.rs tools/cli
# check-all sources: tools/ui-scripts/copy-of-a-component-picks.mitcad-ui
# check-all sources: tools/ui-scripts/copy-of-a-component-picks.json
# Which copy of a component placed twice the picks and handles are at
# (mitcad#6494), through the real UI: a joint, a rigid group and a joint
# origin edited and Explode Step with the first copy hidden, a pattern of
# components about an edge of the root, and Move/Copy and Move Face picked
# at the second copy. The input script is
# tools/ui-scripts/copy-of-a-component-picks.mitcad-ui; the design is in
# build/ui-copy-of-a-component-picks, overwritten by the next run.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-copy-of-a-component-picks-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
work=$root/build/ui-copy-of-a-component-picks
mkdir -p "$work"
# Without the design locks of a run stopped while its design was open (mitcad#6030).
ui_clear_design_locks "$work"
trap 'ui_cleanup' EXIT
file=$work/copies.mitcad
"$cli" run "$here/ui-scripts/copy-of-a-component-picks.json" --save "$file" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; echo "FAIL: mitcad-cli: the design"; exit 1; }
export MITCAD_TEST_INPUT=$here/ui-scripts/copy-of-a-component-picks.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$file"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'copy of a component picks driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""
ui_expect_log 'TestDriver: done' 'the picks and handles are at the copy the view shows'
ui_finish 'UI picks at the copies of a component'

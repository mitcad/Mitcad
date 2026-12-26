#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/CutContext.cpp app/commands/MoveTarget.cpp app/commands/CommandSupport.cpp
# check-all sources: app/commands/PatternCommands.cpp app/commands/MoveCommands.cpp app/commands/JointCommands.cpp
# check-all sources: core/model/src/features/moves.rs core/model/src/features/move_face.rs
# check-all sources: core/model/src/features/component_pattern.rs tools/cli
# check-all sources: tools/ui-scripts/hidden-first-occurrence-commands.mitcad-ui
# check-all sources: tools/ui-scripts/hidden-first-occurrence-commands.json
# A pattern of components, Move/Copy, Move Face and Drive Joint in a
# component whose first copy is hidden (mitcad#6481), through the real UI:
# the pattern's axis is taken where the view shows the component, the
# handles are drawn there, and definitions stored without that place stay
# without it when edited. The input script is
# tools/ui-scripts/hidden-first-occurrence-commands.mitcad-ui; the design is
# in build/ui-hidden-first-occurrence-commands, overwritten by the next run.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-hidden-first-occurrence-commands-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
work=$root/build/ui-hidden-first-occurrence-commands
mkdir -p "$work"
# Without the design locks of a run stopped while its design was open (mitcad#6030).
ui_clear_design_locks "$work"
trap 'ui_cleanup' EXIT
file=$work/frames.mitcad
"$cli" run "$here/ui-scripts/hidden-first-occurrence-commands.json" --save "$file" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; echo "FAIL: mitcad-cli: the design"; exit 1; }
export MITCAD_TEST_INPUT=$here/ui-scripts/hidden-first-occurrence-commands.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$file"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'hidden first occurrence commands driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""
ui_expect_log 'TestDriver: done' 'the pattern, the moves and the handles are at the shown copy'
ui_finish 'UI commands in a component whose first copy is hidden'

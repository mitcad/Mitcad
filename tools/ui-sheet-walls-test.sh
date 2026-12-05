#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/ExtrudeCommands.cpp app/commands/MoveCommands.cpp app/framework/CommandPanel.cpp
# check-all sources: app/framework/CutTargetsPanel.cpp app/framework/CommandSession.cpp app/framework/TestDriver.cpp
# check-all sources: core/model/src/sheet/rederive.rs core/model/src/sheet/rederive_bends.rs core/model/src/features/combine.rs
# check-all sources: tools/ui-scripts/sheet-walls.mitcad-ui tools/ui-scripts/sheet-walls.json tools/cli
# Sheet Walls of an Extrude cut and Targets and Sheet Walls of a Combine Cut
# (mitcad#3376, after mitcad#3088 and mitcad#3176) through the real UI, the
# shared input script tools/ui-scripts/sheet-walls.mitcad-ui (also run by
# tools/ui-windows-sheet-walls-test.ps1) on a design that mitcad-cli makes
# (tools/ui-scripts/sheet-walls.json: two sheet components placed in the
# root, a Form sphere through them, and a bracket with a flange whose
# Extrude cut was saved before Sheet Walls): the rows shown, their options
# and choices on a new Extrude and Combine, an Extrude cut set to Square to
# Sheet and to Cutter's Walls, a Combine Cut across the components with
# Square to Sheet and then Cutter's Walls, the sheets and Flat Patterns that
# follow, and each feature opened again with its stored choices.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sheet-walls-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-sheet-walls.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/sheet-walls.mitcad-ui
design=$work/sheet-walls.mitcad
"$cli" run "$here/ui-scripts/sheet-walls.json" --save "$design" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$design"
for _ in $(seq 1 1800); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'sheet walls driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Extrude: Sheet Walls = Square to Sheet' 'the Extrude cut set to Square to Sheet'
ui_expect_log "Extrude: Sheet Walls = Cutter's Walls" "the Extrude cut set to Cutter's Walls"
ui_expect_log 'Combine: Targets = Components' 'the Combine Cut across the components'
ui_expect_log 'Added Combine as F12' 'the Combine Cut added'
ui_expect_log 'Edited F12' 'the Combine Cut edited'
ui_expect_log 'TestDriver: done' 'the rows, their results and the stored choices'
ui_finish 'UI sheet walls of Extrude and Combine cuts'

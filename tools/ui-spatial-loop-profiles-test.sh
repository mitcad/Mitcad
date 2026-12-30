#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/ExtrudeCommands.cpp app/commands/SweepCommands.cpp
# check-all sources: app/commands/SketchCurvePicks.cpp app/commands/CommandSupport.cpp app/commands/ProfilePicks.cpp
# check-all sources: core/model/src/features/curve_loop.rs core/model/src/features/curve_loop/spatial_loops.rs
# check-all sources: core/model/src/document/spatial_loops.rs core/model-api/src/spatial_profiles.rs
# check-all sources: app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/spatial-loop-profiles.mitcad-ui tools/ui-scripts/spatial-loop-profiles.json
# The closed flat loops of a 3D sketch out of its sketch plane as profiles
# (mitcad#7383, cloud report #2612): the input script
# tools/ui-scripts/spatial-loop-profiles.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/spatial-loop-profiles.json), in the
# Floating and the Docked layout. A triangle that leans up in front of a
# shown 2D sketch's: hovered, listed with the one behind it and clicked
# inside, it is Extrude's profile whatever the Sketch is, not beside one of
# another plane, and gone with the command; extruded along its own normal,
# edited to walls round its boundary, revolved, swept, and lofted from a
# second loop of the same sketch, each solid with its volume; two lines that
# lack a third give nothing.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-spatial-loop-profiles-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-spatial-loop-profiles.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=${MITCAD_UI_LOG_DIR:-$WORK}
export MITCAD_TEST_INPUT=$here/ui-scripts/spatial-loop-profiles.mitcad-ui
ui_start_display

# loops NAME [app arguments]: the script's steps in one layout, on a new
# copy of the design.
loops() {
  local name=$1
  shift
  echo "=== Loops of a 3D sketch out of its plane, $name"
  "$CLI" run "$here/ui-scripts/spatial-loop-profiles.json" --save "$WORK/spatial-loop-profiles-$name.mitcad" || exit 1
  ui_start_app --ui=qt --no-mcp "$@" --open "$WORK/spatial-loop-profiles-$name.mitcad"
  for _ in $(seq 1 3000); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the loop profiles driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Added extrude (New Body)' "$name: the loop extruded"
  ui_expect_log 'Added revolve (New Body), full turn' "$name: the loop revolved"
  ui_expect_log 'Added sweep (New Body)' "$name: the loop swept"
  ui_expect_log 'Added loft (New Body) through 2 sections' "$name: two loops of one sketch lofted"
  ui_expect_log 'TestDriver: done' "$name: the hover, the picks, the solids, the edits and the cancel ran"
}

# Not in the Docked twin, whose pass uses nothing this one leaves (mitcad#7777).
if ui_layout_pass floating; then
  loops "Floating" --chrome=floating
fi
if ui_layout_part docked; then
  loops "Docked" --chrome=docked
fi
ui_finish 'UI closed flat loops of a 3D sketch as profiles'

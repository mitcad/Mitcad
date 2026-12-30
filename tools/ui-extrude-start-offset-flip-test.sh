#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/ExtrudeCommands.cpp app/commands/ReversedSign.cpp app/commands/ReversedSign.hpp
# check-all sources: app/framework/Command.hpp app/framework/CommandPanel.cpp app/framework/CommandSession.cpp
# check-all sources: app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/extrude-start-offset-flip.mitcad-ui tools/ui-scripts/extrude-start-offset-flip.json
# Extrude's Flip Start Offset (mitcad#3416, GitHub mitcad/Mitcad#1148)
# through the real UI, in the Floating and the Docked layout: the input
# script tools/ui-scripts/extrude-start-offset-flip.mitcad-ui on a design
# that mitcad-cli makes (tools/ui-scripts/extrude-start-offset-flip.json).
# An edited Cut with Start: Offset -10 mm and Extent All: the button beside
# Offset, named Flip Start Offset, gives 10 mm and back, the preview
# following; saved at 10 mm only the start moved (the cut keeps its way,
# the block's upper half); a formula flipped keeps its parameter, saved,
# reopened and flipped back; in a new Extrude and Thin Extrude with an
# offset and an object start the button reverses the typed offset and
# leaves 0 mm; the extent's Flip stays off throughout.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-extrude-start-offset-flip-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-extrude-start-offset-flip.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/extrude-start-offset-flip.mitcad-ui
"$cli" run "$here/ui-scripts/extrude-start-offset-flip.json" --save "$work/extrude-start-offset-flip.mitcad" || exit 1
ui_start_display

# start_offset_flip layout [app arguments]: the script's steps in one
# layout, on a fresh copy of the design.
start_offset_flip() {
  echo "=== Flip Start Offset, $1"
  shift
  cp "$work/extrude-start-offset-flip.mitcad" "$work/layout.mitcad" || {
    ui_fail 'the design could not be copied'
    return
  }
  ui_start_app --ui=qt --no-mcp "$@" --open "$work/layout.mitcad"
  for _ in $(seq 1 1500); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'Flip Start Offset driver timed out'; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Extrude: Flip Start Offset' 'the button beside Offset reverses it'
  ui_expect_log 'Edited F4' 'the flipped offset is saved'
  ui_expect_log 'TestDriver: done' 'Flip Start Offset reverses the start offset in edits and new extrusions'
}

# Not in the Docked twin, whose pass uses nothing this one leaves (mitcad#7779).
if ui_layout_pass floating; then
  start_offset_flip "Floating" --chrome=floating
fi
if ui_layout_part docked; then
  start_offset_flip "Docked" --chrome=docked
fi
ui_finish 'UI Extrude Flip Start Offset'

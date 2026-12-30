#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/ExtrudeCommands.cpp app/framework/CommandPanel.cpp
# check-all sources: app/framework/CommandSession.cpp app/framework/ManipulatorOverlay.cpp
# check-all sources: core/model/src/features/extrude.rs core/model/src/features/developed.rs tools/cli
# check-all sources: tools/ui-scripts/extrude-curved-profile.mitcad-ui tools/ui-scripts/extrude-curved-profile.json
# Extrude's arrow and a sketch on a pipe's side (mitcad#3593, cloud report
# #1226) through the real UI, the input script
# tools/ui-scripts/extrude-curved-profile.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/extrude-curved-profile.json), in the
# Floating and the Docked layout: the annulus of two circles extruded into a
# pipe, its arrow dragged, the wheel over the closed Extent field changing
# nothing, Extent To Object and back to Distance bringing the arrow back in
# the same command; then a rectangle sketched on the pipe's side extruded
# with the rows such profiles do not take hidden, -14 mm and Operation Cut
# cutting into the wall, and its edit showing the same rows.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-extrude-curved-profile-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-extrude-curved-profile.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_INPUT=$here/ui-scripts/extrude-curved-profile.mitcad-ui
ui_start_display

# curved NAME [app arguments]: the script's steps in one layout, on a new
# copy of the design in a folder of its own.
curved() {
  local name=$1
  shift
  echo "=== Extrude of a sketch on a curved face, $name"
  local files=$work/$name
  mkdir -p "$files"
  export MITCAD_TEST_WORK=$files
  "$cli" run "$here/ui-scripts/extrude-curved-profile.json" --save "$files/circles.mitcad" || exit 1
  ui_start_app --ui=qt --no-mcp --no-recovery "$@" --open "$files/circles.mitcad"
  for _ in $(seq 1 1500); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the Extrude curved profile driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Extrude: Extent = Distance' "$name: Extent back to Distance"
  ui_expect_log 'Added extrude (New Body), distance 35' "$name: the pipe added after To Object and back"
  ui_expect_log 'Extrude: profiles on a curved face' "$name: the rectangle on the pipe's side known as curved"
  ui_expect_log 'Added extrude (Cut), distance -14' "$name: the cut 14 mm into the wall added"
  ui_expect_log 'TestDriver: done' "$name: the arrow, the hidden rows, the cut and its edit"
}

# Not in the Docked twin, whose pass uses nothing this one leaves (mitcad#7777).
if ui_layout_pass floating; then
  curved "Floating" --chrome=floating
fi
if ui_layout_part docked; then
  curved "Docked" --chrome=docked
fi
ui_finish 'UI Extrude of a sketch on a curved face'

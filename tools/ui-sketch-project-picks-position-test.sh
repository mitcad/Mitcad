#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SketchCommands.cpp app/commands/CommandSupport.cpp
# check-all sources: app/framework/CommandSession.cpp app/framework/Command.hpp app/MainWindow.cpp
# check-all sources: app/sketch/SketchController.cpp app/sketch/SketchModel.cpp app/framework/TestDriver.cpp
# check-all sources: core/model/src/document/assembly_positions.rs core/model/src/recompute/positions.rs
# check-all sources: core/model/src/document.rs tools/cli
# check-all sources: tools/ui-scripts/sketch-project-picks-position.mitcad-ui tools/ui-scripts/assembly-positions.json
# Project's picks applied at once in a sketch whose projection is seen in a
# saved Position (mitcad#3928, follow-up of mitcad#3836, GitHub
# mitcad/Mitcad#1337): the input script
# tools/ui-scripts/sketch-project-picks-position.mitcad-ui on the design
# tools/ui-scripts/assembly-positions.json makes, in the Floating and the
# Docked layout. Sketch1 projects the carriage's top face in the Position
# Low: Project's pick of the same face where the design shows it is seen in
# Low and adds nothing; a pick of the chassis's face is added at once, seen
# in Low and linked, as Project with Options… makes it with Low chosen;
# picked again, it is taken back.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-project-picks-position-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-sketch-project-picks-position.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-project-picks-position.mitcad-ui
ui_start_display

# in_position NAME [app arguments]: the script's steps in one layout, on a
# new copy of the design in a folder of its own.
in_position() {
  local name=$1
  shift
  echo "=== Project picks in a saved Position, $name"
  local files=$work/$name
  mkdir -p "$files"
  export MITCAD_TEST_WORK=$files
  "$cli" run "$here/ui-scripts/assembly-positions.json" --save "$files/positions.mitcad" || exit 1
  ui_start_app --ui=qt --no-mcp --no-recovery "$@" --open "$files/positions.mitcad"
  for _ in $(seq 1 1800); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the Project picks in a Position driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'not taken: nothing added' "$name: the carriage's face seen in Low, where the sketch has it"
  ui_expect_log 'Closed Project after 2' "$name: the chassis's face added in Low and taken back"
  ui_expect_log 'TestDriver: quit' "$name: Project's picks in the sketch's saved Position"
}

in_position "Floating" --chrome=floating
if ui_layout_part docked; then
  in_position "Docked" --chrome=docked
fi
ui_finish 'UI sketch Project picks in a saved Position'

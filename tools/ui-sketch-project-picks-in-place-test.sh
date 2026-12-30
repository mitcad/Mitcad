#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SketchCommands.cpp app/framework/CommandSession.cpp app/framework/Command.hpp
# check-all sources: app/files/MainWindowEditInPlace.cpp app/MainWindow.cpp app/MainWindowJobs.cpp
# check-all sources: app/sketch/SketchController.cpp app/sketch/SketchModel.cpp app/sketch/SketchPreferences.cpp
# check-all sources: app/view/ViewController.cpp app/framework/TestDriver.cpp
# check-all sources: core/model/src/document.rs core/model/src/document/edit_in_place.rs
# check-all sources: core/model/src/document/save_component.rs core/model/src/document/projection_link.rs
# check-all sources: core/model-api/src/edit_in_place.rs tools/cli
# check-all sources: tools/ui-scripts/sketch-project-picks-in-place.mitcad-ui
# check-all sources: tools/ui-scripts/edit-in-place-part.json tools/ui-scripts/edit-in-place-holder.json
# Project's picks applied at once while a component is edited in place
# (mitcad#3928, follow-up of mitcad#3836, GitHub mitcad/Mitcad#1337): the
# input script tools/ui-scripts/sketch-project-picks-in-place.mitcad-ui on
# the Edit in Place fixtures that mitcad-cli makes, in the Floating and the
# Docked layout. The part edited in place projects the plate's edge and
# face, each at once and fixed where it is (Link to Assembly off, as Project
# with Options… starts); the face picked again takes back only its own
# lines, the edge's line staying; with Link projected geometry by default
# off a pick of the assembly is fixed the same and remembers no source.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-project-picks-in-place-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-sketch-project-picks-in-place.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-project-picks-in-place.mitcad-ui
ui_start_display

# in_place NAME [app arguments]: the script's steps in one layout, on new
# copies of the fixtures in a folder of their own.
in_place() {
  local name=$1
  shift
  echo "=== Project picks in place, $name"
  local files=$work/$name
  mkdir -p "$files"
  export MITCAD_TEST_WORK=$files
  "$cli" run "$here/ui-scripts/edit-in-place-part.json" --save "$files/part.mitcad" || exit 1
  # The holder made in the part's folder: the link is part.mitcad.
  (cd "$files" && "$cli" run "$here/ui-scripts/edit-in-place-holder.json" --save "$files/holder.mitcad") || exit 1
  ui_start_app --ui=qt --no-mcp --no-recovery "$@" --open "$files/holder.mitcad"
  for _ in $(seq 1 1800); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the Project picks in place driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'its projection of the assembly is fixed where it is now' \
    "$name: a pick of the assembly fixed where it is"
  ui_expect_log 'Closed Project after 4' "$name: the edge and the face added, each taken back on its own"
  ui_expect_log 'Preferences: link projected geometry by default off' "$name: the preference off for the last pick"
  ui_expect_log 'TestDriver: quit' "$name: Project's picks of the assembly applied and taken back"
}

# Not in the Docked twin, whose pass uses nothing this one leaves (mitcad#7777).
if ui_layout_pass floating; then
  in_place "Floating" --chrome=floating
fi
if ui_layout_part docked; then
  in_place "Docked" --chrome=docked
fi
ui_finish 'UI sketch Project picks in place'

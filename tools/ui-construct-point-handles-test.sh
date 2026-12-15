#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/ConstructCommands.cpp app/commands/CommandSupport.cpp
# check-all sources: app/framework/CommandSession.cpp app/framework/CommandSessionPicks.cpp app/framework/Command.hpp
# check-all sources: app/framework/ManipulatorOverlay.cpp core/model/src/features/construction
# check-all sources: core/model/src/features/coordinate_system.rs core/model/src/document/datums.rs tools/cli
# check-all sources: tools/ui-scripts/construct-point-handles.mitcad-ui tools/ui-scripts/construct-point-handles.json
# Drag handles of construction points and coordinate systems (mitcad#4639,
# GitHub mitcad/Mitcad#1524) through the real UI: the input script
# tools/ui-scripts/construct-point-handles.mitcad-ui on the design that
# mitcad-cli makes (tools/ui-scripts/construct-point-handles.json): Point
# Along Path's Distance arrow along its path, edited and new, with the
# path's ends marked; Points from Coordinates' X, Y and Z arrows at the
# point of the row being edited, new and edited along a turned Coordinate
# System; Coordinate System's Offset arrow along Z and Angle ring about it,
# new and edited. Each drag changes its field and the preview, and OK keeps
# it.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-construct-point-handles-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-construct-point-handles.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
design=$work/construct-point-handles.mitcad
"$cli" run "$here/ui-scripts/construct-point-handles.json" --save "$design" || exit 1
ui_start_display

export MITCAD_TEST_INPUT=$here/ui-scripts/construct-point-handles.mitcad-ui
ui_start_app --ui=qt --no-mcp --open "$design"
for _ in $(seq 1 2400); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'the driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail 'the driver failed or the application ended'; exit 1; }
UI_RUNNER=""
ui_expect_log 'Preview marker Point Along Path Distance 0 world ' 'the path'"'"'s start marked Distance 0'
ui_expect_log 'Arrow direction Point Along Path distance.0: 1.000,0.000,0.000' 'the Distance arrow along the path'
ui_expect_log 'Manipulator Point Along Path distance dragged to ' 'the Distance arrow dragged'
ui_expect_log 'Manipulator Points from Coordinates points.0.x dragged to ' 'a row'"'"'s X arrow dragged'
ui_expect_log 'Panel Points from Coordinates: handles in points row 2' 'the handles went to the row added'
ui_expect_log 'Manipulator Points from Coordinates points.1.y dragged to ' 'the second row'"'"'s Y arrow dragged'
ui_expect_log 'Manipulator Coordinate System angle dragged to ' 'the Angle ring dragged'
ui_expect_log 'Manipulator Coordinate System offset dragged to ' 'the Offset arrow dragged'
ui_expect_log 'Edited F4' 'the edited coordinate system kept'
ui_expect_log 'TestDriver: done' 'construction point handles'
ui_finish 'UI construction point handles'

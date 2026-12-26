#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/CheckGeometry.cpp app/commands/CheckGeometry.hpp app/commands/InspectCommands.cpp
# check-all sources: app/framework/ResultRows.cpp app/framework/CommandSession.cpp app/MainWindowNoticeHover.cpp
# check-all sources: core/model-api/src/check_geometry.rs core/ffi-kernel/src/kernel/geometry_check.rs core/cpp/bridge/geometry_check.cpp
# check-all sources: geometry/src/geometry_check.cpp geometry/include/mitcad/geometry/geometry_check.hpp
# check-all sources: tools/ui-scripts/check-geometry.mitcad-ui tools/ui-scripts/check-geometry.json tools/cli
# Check Geometry (mitcad#3113, GitHub mitcad/Mitcad#951) through the real
# UI, the shared input script tools/ui-scripts/check-geometry.mitcad-ui
# (also run by tools/ui-windows-check-geometry-test.ps1 and
# tools/ui-macos-check-geometry-test.sh) on the open box mitcad-cli makes
# of tools/ui-scripts/check-geometry.json (a native surface model whose top
# face is missing). Inspect > Check Geometry on the surface body finds its
# opening, expected of a surface body; the pointer over its row paints its
# free edges and a click frames them; Escape keeps nothing and the design
# is as it was; Surface > Patch takes the opening and closes the box; the
# check then finds nothing on the solid. The view's pictures stay in the
# work folder (build/ui-check-geometry, overwritten by the next run; a
# picture is copied to the path given).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-check-geometry-test.sh [screenshot.png]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
shot=${1:-}
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
work=$root/build/ui-check-geometry
mkdir -p "$work"
# Without the design locks of a run stopped while its design was open (mitcad#6030).
ui_clear_design_locks "$work"
trap 'ui_cleanup' EXIT
file=$work/open-box.mitcad
"$cli" run "$here/ui-scripts/check-geometry.json" --save "$file" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; echo "FAIL: mitcad-cli: the open box"; exit 1; }
export MITCAD_TEST_INPUT=$here/ui-scripts/check-geometry.mitcad-ui
export MITCAD_TEST_WORK=$work
export MITCAD_LOG_PICKS=1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$file"
for _ in $(seq 1 1500); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "check geometry driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""
ui_expect_log 'Inspect Check Geometry: invalid 0, opening 1, warning 0; Body1 surface: opening 1' 'the surface body: its opening, nothing invalid'
ui_expect_log 'Panel Check Geometry result 1 Open boundary 1 hovered: 1 places' 'the opening painted while hovered'
ui_expect_log 'Check Geometry: shows box:' 'the opening framed when clicked'
ui_expect_log 'Command Check Geometry cancelled' 'closed, nothing kept'
ui_expect_log 'Added patch of ' 'the framed opening patched'
ui_expect_log 'Inspect Check Geometry: invalid 0, opening 0, warning 0; Body1 solid: none' 'the closed box: nothing found'
ui_expect_log 'TestDriver: done' 'Check Geometry through the UI'
for picture in check-geometry-found.png check-geometry-opening.png; do
  [ -s "$work/$picture" ] || ui_fail "no picture $picture"
done
echo "ok   pictures of the opening: $work/check-geometry-found.png, $work/check-geometry-opening.png"
[ -n "$shot" ] && cp "$work/check-geometry-opening.png" "$shot"
ui_finish 'UI check geometry test'

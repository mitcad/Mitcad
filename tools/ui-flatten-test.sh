#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/FlattenCommands.cpp app/commands/SurfaceCommands.cpp app/commands/CommandSupport.hpp
# check-all sources: app/framework/Command.cpp app/framework/Selection.cpp app/framework/OpeningEdges.cpp
# check-all sources: app/framework/CommandSession.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: core/model/src/features/flatten.rs geometry/src/flatten.cpp geometry/src/sheet_develop.cpp
# check-all sources: tools/ui-scripts/flatten.mitcad-ui tools/ui-scripts/flatten-reopen.mitcad-ui
# check-all sources: tools/ui-scripts/flatten.json tools/ui-scripts/flatten-check.json
# Flatten (mitcad#6260, Surface > Modify) through the real UI, the shared
# input scripts tools/ui-scripts/flatten.mitcad-ui and
# flatten-reopen.mitcad-ui (also run by tools/ui-windows-flatten-test.ps1 and
# tools/ui-macos-flatten-test.sh) on a design that mitcad-cli makes
# (tools/ui-scripts/flatten.json: a whole cone's surface to its apex):
#   - the cone's face taken, its base circle, a free edge, as the Seam Point,
#     a quarter along it, on the XY plane: a flat body of one face with the
#     cone's area, saved with the edge and the place on it;
#   - opened again, the feature opens in its panel from the timeline and is
#     put back in place; saved again.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-flatten-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-flatten.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
design=$work/flatten.mitcad
export MITCAD_TEST_WORK=$work
"$cli" run "$here/ui-scripts/flatten.json" --save "$design" > "$work/cli.log" 2>&1 || {
  cat "$work/cli.log"
  ui_fail 'mitcad-cli'
}
ui_start_display

# run_phase <script>: one of the shared scripts on the design.
run_phase() {
  export MITCAD_TEST_INPUT=$here/ui-scripts/$1.mitcad-ui
  ui_start_app --ui=qt --no-mcp --open "$design"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$1: driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$1: the shared steps"
}

# check_design <expected> <what>: the saved feature's faces, seam edge, place
# along it and placement, and the design rebuilt.
check_design() {
  local actual filter
  filter='[.features[] | select(.type == "flatten") | [.body, .faces, .seam_edge.body,'
  filter="$filter (.seam_edge.openings | length), has(\"seam_position\"), .placement]]"
  actual=$(jq -c "$filter" "$design") || ui_fail "cannot read $design"
  [ "$actual" = "$1" ] || ui_fail "$2: $actual"
  "$cli" run "$here/ui-scripts/flatten-check.json" --open "$design" > "$work/check.log" 2>&1 || {
    cat "$work/check.log"
    ui_fail "$2: the saved design does not rebuild"
  }
  echo "ok   $2"
}

run_phase flatten
check_design '[["F2.b0",["F2:side(c1)"],"F2.b0",1,true,"on_xy_plane"]]' 'the cone laid flat on the XY plane, saved'

run_phase flatten-reopen
check_design '[["F2.b0",["F2:side(c1)"],"F2.b0",1,true,null]]' 'edited back in place with its seam kept, saved again'
ui_finish 'UI Flatten of a whole cone through its base edge, saved, opened again and edited'

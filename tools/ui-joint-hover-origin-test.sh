#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/JointCommands.cpp app/framework/CommandSession.cpp
# check-all sources: app/framework/CommandSessionHover.cpp app/framework/ManipulatorOverlay.cpp
# check-all sources: app/framework/TestDriverOrbitCenter.cpp tools/cli core/model/src/joints.rs
# check-all sources: tools/ui-scripts/joint-hover-origin.mitcad-ui tools/ui-scripts/joint-hover-origin.json
# Where a click would put a joint's origin, shown under the pointer before
# the click (mitcad#4350, GitHub mitcad/Mitcad#1496), in the Floating and
# the Docked layout (tools/ui-scripts/joint-hover-origin.mitcad-ui on
# tools/ui-scripts/joint-hover-origin.json):
#   - Joint's Origin A over a circular edge: a provisional marker captioned
#     Circle center at the circle's center, its arrow along the axis; over a
#     round side, Axis point on the axis; off the bodies, none; clicked, the
#     marker gone and the Offset handle on the same origin and axis.
#   - Origin B over a planar face: Face center at its middle along its
#     normal; clicked, the Offset handle there.
#   - As-Built Joint's Motion Origin and Joint Origin's Geometry: the same
#     marker (Circle center, Face center).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-joint-hover-origin-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-joint-hover-origin.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/joint-hover-origin.json" --save "$work/joints.mitcad" || exit 1
ui_start_display

for layout in floating docked; do
  ui_layout_pass "$layout" || continue
  echo "=== $layout"
  export MITCAD_TEST_WORK=$work/$layout
  mkdir -p "$MITCAD_TEST_WORK"
  export MITCAD_TEST_INPUT=$here/ui-scripts/joint-hover-origin.mitcad-ui
  ui_start_app --ui=qt --no-mcp "--chrome=$layout" --open "$work/joints.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "joint hover origin driver timed out ($layout)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$layout: the origin shown before the click, where the click puts it"
done
ui_finish 'UI joint hover origin'

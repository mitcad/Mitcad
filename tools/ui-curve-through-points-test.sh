#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/CurveThroughPointsCommand.cpp app/commands/CreateCommands.cpp
# check-all sources: app/resources/layout/default.json tools/ui-scripts/curve-through-points.mitcad-ui
# check-all sources: tools/ui-scripts/curve-through-points.json
# check-all sources: core/model/src/features/curve_through_points.rs core/solver/src/fit_spline.rs
# Curve Through Points (mitcad#4130, GitHub mitcad/Mitcad#1353) through the
# real UI, the input script tools/ui-scripts/curve-through-points.mitcad-ui,
# once in the Floating and once in the Docked layout, on four points of
# Points from Coordinates that mitcad-cli makes
# (tools/ui-scripts/curve-through-points.json, no sketch): a spline through
# them clicked in order on their Browser rows, a straight path through them
# with a 5 mm corner radius typed in its Corner Radii row (the result line's
# length before and after), and a Pipe along the straight one, picked on
# its Browser row.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-curve-through-points-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-curve-through-points.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_INPUT=$here/ui-scripts/curve-through-points.mitcad-ui
"$cli" run "$here/ui-scripts/curve-through-points.json" --save "$work/points.mitcad" > "$work/cli.log" 2>&1 || {
  cat "$work/cli.log"
  ui_fail "mitcad-cli"
}
ui_start_display

for layout in floating docked; do
  ui_layout_pass "$layout" || continue
  cp -f "$work/points.mitcad" "$work/points-$layout.mitcad"
  ui_start_app --ui=qt --no-mcp --chrome=$layout --open "$work/points-$layout.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "the Curve Through Points driver timed out ($layout)"
  wait "$UI_RUNNER" || ui_fail "the Curve Through Points driver failed ($layout): $(grep -E 'TestDriver' "$UI_LOG" | tail -8)"
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "Curve Through Points ($layout)"
  ui_expect_log 'Added curve through 4 point(s), spline' "the spline ($layout)"
  ui_expect_log 'Added curve through 4 point(s), straight' "the straight path ($layout)"
  ui_expect_log 'Added Pipe as F7' "the pipe along the straight path ($layout)"
  cp -f "$UI_LOG" "$work/$layout.log"
done
ui_finish 'UI Curve Through Points'

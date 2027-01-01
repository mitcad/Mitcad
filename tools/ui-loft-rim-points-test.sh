#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/resources/layout/default.json app/commands/ConstructCommands.cpp app/commands/SurfaceCommands.cpp
# check-all sources: app/commands/LoftPanelExtras.cpp core/model/src/features/loft.rs geometry/src/loft_skin.cpp tools/cli
# check-all sources: tools/ui-scripts/loft-rim-points.mitcad-ui tools/ui-scripts/loft-rim-points.json
# check-all sources: tools/ui-scripts/loft-rim-points-check.json
# Points on the rims of two angled surface tubes, made with Point Along Path
# from both Curves menus and matched in a Surface Loft of the whole openings
# (mitcad#8121, GitHub mitcad/Mitcad#2154), through the real UI: the input
# script tools/ui-scripts/loft-rim-points.mitcad-ui on a design that
# mitcad-cli makes. mitcad-cli then finds the loft's edge between the two
# points in the design saved after an edit.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-loft-rim-points-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-loft-rim-points.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/loft-rim-points.mitcad-ui
design=$work/loft-rim-points.mitcad
"$cli" run "$here/ui-scripts/loft-rim-points.json" --save "$design" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$design"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'loft rim points driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' 'points from both Curves menus matched in a surface loft'
"$cli" run "$here/ui-scripts/loft-rim-points-check.json" --open "$design" > "$work/check.log" 2>&1 || {
  cat "$work/check.log"
  ui_fail 'the saved loft has no edge between the two chosen points'
  exit 1
}
echo 'ok   the edited loft joins the two chosen points'
ui_finish 'UI loft rim points'

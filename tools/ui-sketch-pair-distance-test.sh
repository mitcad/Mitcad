#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindow.cpp app/framework/SelectionPair.cpp app/framework/SelectionCardReads.cpp
# check-all sources: app/sketch/SketchPalette.cpp app/sketch/SketchPalette.hpp
# check-all sources: app/sketch/Sketch3dPalette.cpp app/sketch/Sketch3dPalette.hpp
# check-all sources: core/model-api/src/measure_sketch_picks.rs tools/cli
# check-all sources: tools/ui-scripts/sketch-pair-distance.mitcad-ui tools/ui-scripts/sketch-pair-distance.json
# The Distance of two selected points in the palette of the sketch being
# edited (mitcad#8214, GitHub mitcad/Mitcad#2196) through the real UI: the
# input script tools/ui-scripts/sketch-pair-distance.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/sketch-pair-distance.json), a 2D and a 3D
# sketch, in the Floating and the Docked layout.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-pair-distance-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-sketch-pair-distance.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-pair-distance.mitcad-ui
"$cli" run "$here/ui-scripts/sketch-pair-distance.json" --save "$work/points.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail "mitcad-cli"; }
ui_start_display
for chrome in floating docked; do
  ui_layout_pass "$chrome" || continue
  ui_start_app --ui=qt --no-mcp --chrome=$chrome --open "$work/points.mitcad"
  for _ in $(seq 1 450); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "the sketch pair driver timed out ($chrome)"
  wait "$UI_RUNNER" ||
    ui_fail "the sketch pair driver failed ($chrome): $(grep -E 'TestDriver|^Selected|Sketch Palette pair' "$UI_LOG" | tail -12)"
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "the sketch palettes show two selected points' distance ($chrome)"
done
ui_finish 'UI distance of two sketch points'

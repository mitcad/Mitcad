#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/BodyReferenceConstruction.cpp app/sketch/BodyReferenceConstruction.hpp
# check-all sources: app/sketch/SketchController.cpp app/sketch/SketchController.hpp app/sketch/SketchSnap.cpp
# check-all sources: app/sketch/BodyGeometry.cpp app/sketch/DrawTools.cpp app/sketch/EditTools.cpp
# check-all sources: app/sketch/SketchClipboard.cpp app/sketch/SketchReplace.cpp app/sketch/PaletteSymbolFilter.cpp
# check-all sources: core/model/src/document/plane_geometry.rs core/model/src/document/plane_geometry/section.rs
# check-all sources: core/sketch/src/conflict.rs core/sketch/src/edit.rs core/model-api/src/sketch.rs
# check-all sources: app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/sketch-body-reference-holds.mitcad-ui
# check-all sources: tools/ui-scripts/sketch-body-reference-holds.json
# Project Body References as Construction (mitcad#6365, GitHub
# mitcad/Mitcad#1834) for the remaining snaps and holds, through the real
# UI, in the Floating and the Docked layout, one start of MitCad each on a new
# copy of the design tools/ui-scripts/sketch-body-reference-holds.json makes.
# The steps are tools/ui-scripts/sketch-body-reference-holds.mitcad-ui: a
# round edge's center and a face's section; a constraint that replaces the
# one that blocks it; a pasted and a dragged point held on a body's edge, and
# a dragged point its constraints keep off it; a projection of the same and
# of the opposite type reused. The other cases:
# tools/ui-sketch-body-reference-construction-test.sh.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-body-reference-holds-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-sketch-body-reference-holds.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-body-reference-holds.mitcad-ui
ui_start_display

for layout in floating docked; do
  ui_layout_pass "$layout" || continue
  echo "=== Body references as construction: snaps, holds and reuse, $layout"
  "$cli" run "$here/ui-scripts/sketch-body-reference-holds.json" --save "$work/$layout.mitcad" || exit 1
  ui_start_app --ui=qt --no-mcp "--chrome=$layout" --open "$work/$layout.mitcad"
  for _ in $(seq 1 1500); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$layout: the driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$layout: MitCad failed"; exit 1; }
  UI_RUNNER=""
  ui_expect_log ', the projected center of E{' "$layout: a line end held on a round edge's center"
  ui_expect_log ', the section center of F2:' "$layout: a line end held on a face section's center"
  ui_expect_log 'Sketch conflict replaced: ' "$layout: Replace projects the body's edge"
  ui_expect_log 'Paste of p' "$layout: a pasted center held on the body's edge"
  ui_expect_log 'Drag of p6 dropped on on body edge E{' "$layout: a dragged end held on the body's edge"
  ui_expect_log 'Reused the projection of the body edge E{' "$layout: the edge's projection reused"
  ui_expect_log 'TestDriver: done' "$layout: construction geometry in each case, one undo step each"
done
ui_finish 'UI sketch body references: snaps, holds and reuse'

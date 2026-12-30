#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SurfaceCommands.cpp app/commands/LoftEnds.cpp
# check-all sources: core/model/src/features/loft.rs geometry/src/loft.cpp
# check-all sources: tools/ui-scripts/surface-loft-point.mitcad-ui tools/ui-scripts/surface-loft-point.json
# Surface Loft from sketch curves to a vertex (mitcad#4290) through the real
# UI, in the Floating and the Docked layout: an open arc of a sketch and a
# vertex of another body make a surface with Point Sharp at the point
# (left out of the definition); the loft opens from the timeline with both
# picks and takes Point Tangent, then Point Sharp again. The input script
# tools/ui-scripts/surface-loft-point.mitcad-ui on a design that mitcad-cli
# makes (tools/ui-scripts/surface-loft-point.json).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-surface-loft-point-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-surface-loft-point.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/surface-loft-point.mitcad-ui
ui_start_display

# loft_point NAME [app arguments]: the script's steps in one layout, on a
# new copy of the design in a folder of its own.
loft_point() {
  local name=$1
  shift
  echo "=== Surface Loft to a vertex, $name"
  local files=$work/$name
  mkdir -p "$files"
  export MITCAD_TEST_WORK=$files
  "$cli" run "$here/ui-scripts/surface-loft-point.json" --save "$files/surface-loft-point.mitcad" || exit 1
  ui_start_app --ui=qt --no-mcp --no-recovery "$@" --open "$files/surface-loft-point.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the surface loft to a vertex driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Added surface loft through 2 sections' "$name: an open arc and a vertex make a surface"
  ui_expect_log 'Editing F3 with Surface Loft' "$name: the loft opens from the timeline with both picks"
  ui_expect_log 'Edited F3' "$name: Point Sharp and Point Tangent at the vertex are saved"
  ui_expect_log 'TestDriver: done' "$name: every step ran"
}

# Not in the Docked twin, whose pass uses nothing this one leaves (mitcad#7777).
if ui_layout_pass floating; then
  loft_point "Floating" --chrome=floating
fi
if ui_layout_part docked; then
  loft_point "Docked" --chrome=docked
fi
ui_finish 'UI Surface Loft to a vertex'

#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/DrawTools.cpp app/sketch/SketchController.cpp app/sketch/SketchOverlay.cpp
# check-all sources: app/framework/TestDriver.cpp app/framework/TestDriverSketch.cpp tools/cli
# check-all sources: tools/ui-scripts/sketch-point-preview.mitcad-ui tools/ui-scripts/sketch-point-preview.json
# The sketch Point tool shows the point a click would place under the
# pointer before the click (mitcad#4539): the shared input script
# tools/ui-scripts/sketch-point-preview.mitcad-ui (also run by
# tools/ui-windows-sketch-point-preview-test.ps1 and
# tools/ui-macos-sketch-point-preview-test.sh) on a design mitcad-cli makes
# (tools/ui-scripts/sketch-point-preview.json). Over empty sketch plane the
# preview point follows the pointer at the snapped place; over a line it
# sits on the line; over an existing point there is none; a click places
# the point where the preview showed it; Esc ends the preview with the
# tool.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-point-preview-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-sketch-point-preview.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=${MITCAD_UI_LOG_DIR:-$work}
export MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-point-preview.mitcad-ui
"$cli" run "$here/ui-scripts/sketch-point-preview.json" --save "$work/point-preview.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --chrome=floating --open "$work/point-preview.mitcad"
for _ in $(seq 1 1200); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'sketch point preview driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Point preview at (-10, -10)' 'the preview point follows the pointer over empty sketch plane'
ui_expect_log 'Point preview at (10, -10)' 'and moves with it'
ui_expect_log 'at (-20, 10)' 'the click places the point where the preview showed it'
ui_expect_log 'TestDriver: done' 'the preview, the click and the end of the tool ran'
ui_finish 'UI sketch Point tool preview under the pointer'

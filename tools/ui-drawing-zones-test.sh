#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings/DrawingWorkspace.cpp app/drawings/DrawingSheetView.cpp app/drawings/DrawingTools.cpp
# check-all sources: app/drawings/TitleBlockEditor.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: core/model-api/src/drawings.rs core/model-api/src/drawing_templates.rs
# check-all sources: core/model-drawing/src/template.rs core/model/src/drawing/zones.rs
# check-all sources: tools/ui-scripts/drawing-zones.mitcad-ui tools/ui-scripts/drawing-zones.json
# A sheet's zones (mitcad#6959) through the real UI, the input script
# tools/ui-scripts/drawing-zones.mitcad-ui on a design that mitcad-cli makes
# (tools/ui-scripts/drawing-zones.json), in the Floating and the Docked
# layout, whose panels hold the check boxes in places of their own: Zones in
# Edit Title Block marks the sheet's frame and is greyed without it, Show
# Zone in Label names the zone of a detail's circle, and a drag of the circle
# to the next field changes it.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-zones-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-drawing-zones.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_INPUT=$here/ui-scripts/drawing-zones.mitcad-ui
"$cli" run "$here/ui-scripts/drawing-zones.json" --save "$work/zones.mitcad" || exit 1
ui_start_display

for chrome in floating docked; do
  ui_layout_pass "$chrome" || continue
  ui_start_app --ui=qt --no-mcp --chrome="$chrome" --open "$work/zones.mitcad"
  for _ in $(seq 1 600); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$chrome: the driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$chrome: the driver failed"; exit 1; }
  ui_expect_log 'TestDriver: done' "$chrome: the frame is marked and the detail's label follows its circle's zone"
done
ui_finish 'UI drawing zones'

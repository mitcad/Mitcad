#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/sketch/SnapMarkers.cpp app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_preview.rs core/model-api/src/drafting_snap.rs core/model-api/src/drafting_line.rs core/drafting/src/command core/drafting/src/render.rs core/drafting/src/snap
# check-all sources: tools/ui-scripts/drafting-preview.mitcad-ui tools/ui-scripts/drafting-preview.json
# Live previews of the 2D drafting commands (mitcad#5542) through the real
# UI, the shared input script tools/ui-scripts/drafting-preview.mitcad-ui
# (also run by tools/ui-windows-drafting-preview-test.ps1 and
# tools/ui-macos-drafting-preview-test.sh) on the design that mitcad-cli
# makes (tools/ui-scripts/drafting-preview.json: Drawing1 with two lines in
# its model space): the pointer moved during Line, Circle, Move and a
# Linear dimension on the Model tab, each preview read from the log the
# drawing area writes (the rubber band's start, what is added, changed and
# removed, the box of what is drawn).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drafting-preview-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drafting-preview.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/drafting-preview.json" --save "$work/drafting.mitcad" || exit 1
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/drafting-preview.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/drafting.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'drafting preview driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Drafting preview: line at 40,10 from 10,40: 1 added, 0 changed, 0 removed' 'Line previewed its segment with the band'
ui_expect_log 'Drafting preview: circle at 40,10 from 25,10: 1 added, 0 changed, 0 removed' 'Circle previewed the circle through the pointer'
ui_expect_log 'Drafting preview: move at 40,40 from 10,10: 0 added, 1 changed, 0 removed' 'Move previewed the line where it goes'
ui_expect_log 'Drafting preview: dim_linear at 10,10: 1 added, 0 changed, 0 removed' 'the Linear dimension previewed through the pointer'
ui_expect_log ' from 20,20: 1 added, 0 changed, 0 removed' 'the first Rectangle in a new drawing previewed'
ui_expect_log 'TestDriver: done' 'every preview followed the pointer and nothing of them stayed'
ui_finish 'UI drafting preview'

#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings/DrawingWorkspaceViewport.cpp app/drawings/DrawingWorkspace.hpp app/framework/TestDriver.cpp
# check-all sources: app/drawings/DrawingWorkspace.cpp
# check-all sources: core/model-api/src/drafting_viewports.rs core/model-api/src/drafting_view.rs core/model/src/drawing/view_frames_def.rs
# check-all sources: tools/ui-scripts/drafting-view-frame-5813.mitcad-ui tools/ui-scripts/drafting-view-frame-5813.json
# A model space view's Show Frame (mitcad#5813): the shared input script
# tools/ui-scripts/drafting-view-frame-5813.mitcad-ui on the design that
# mitcad-cli makes (tools/ui-scripts/drafting-view-frame-5813.json: one A3
# sheet with a model space view at 1:1): the view selected, its panel's
# Show Frame cleared (one undo step), the hidden frame still resized by its
# right handle, shown while the pointer is over the view, and shown again
# by undo.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drafting-view-frame-5813-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drafting-view-frame-5813.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/drafting-view-frame-5813.json" --save "$work/frame.mitcad" || exit 1
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/drafting-view-frame-5813.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/frame.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'view frame driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Drawing model space view 1 Show Frame: off' 'Show Frame cleared in the panel'
ui_expect_log 'Drawing model space view 1 frame dragged to 50,100 to ' 'the hidden frame resized by its handle'
ui_expect_log 'Drawing model space view 1 hidden frame: under the pointer' 'the hidden frame shown under the pointer'
ui_expect_log 'Drawing model space view 1 hidden frame: the pointer left' 'the hidden frame gone with the pointer'
ui_expect_log 'TestDriver: done' 'the frame hidden, resized and shown again'
ui_finish 'UI drafting: a model space view frame hidden'

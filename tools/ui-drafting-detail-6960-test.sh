#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings/DrawingWorkspace.cpp app/drawings/DrawingWorkspace.hpp app/drawings/DrawingSheetView.cpp
# check-all sources: app/drawings/DrawingWorkspaceDraft.cpp app/drawings/DrawingWorkspaceViewport.cpp app/drawings/ViewName.hpp
# check-all sources: core/model-api/src/drawings.rs core/model-api/src/drafting_view.rs core/model/src/drawing/model_space_detail.rs
# check-all sources: tools/ui-scripts/drafting-detail-6960.mitcad-ui tools/ui-scripts/drafting-detail-6960.json
# Detail View on a model space view (mitcad#6960): the shared input script
# tools/ui-scripts/drafting-detail-6960.mitcad-ui on the design that
# mitcad-cli makes (tools/ui-scripts/drafting-detail-6960.json: one A3 sheet
# with a model space view at 1:2): the detail placed with its three clicks,
# drawn again after an edit of the model space, and Section, Projected and
# Auxiliary View turned down at the first click on the view.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drafting-detail-6960-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-drafting-detail-6960.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/drafting-detail-6960.json" --save "$work/detail.mitcad" || exit 1
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/drafting-detail-6960.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/detail.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'detail driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log '"type":"detail"' 'the detail placed on the model space view'
ui_expect_log 'Drawing view 1 turned down for drawing.section_view' 'Section View turned down at the first click'
ui_expect_log 'Drawing view 1 turned down for drawing.projected_view' 'Projected View turned down at the first click'
ui_expect_log 'Drawing view 1 turned down for drawing.auxiliary_view' 'Auxiliary View turned down at the first click'
ui_expect_log 'TestDriver: done' 'the detail placed, followed and undone'
ui_finish 'UI drafting: a detail view of a model space view'

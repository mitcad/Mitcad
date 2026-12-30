#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp tools/cli
# check-all sources: core/model-api/src/drawing_annotations.rs core/model-api/src/drawing_spacing.rs
# check-all sources: core/model-drawing/src/grid.rs core/model-drawing/src/annotate.rs core/model/src/drawing/def.rs
# check-all sources: tools/ui-scripts/drawing-center-text.mitcad-ui tools/ui-scripts/drawing-center-text.json
# Center Dimension Text and Center Text (mitcad#7441) through the real UI,
# the input script tools/ui-scripts/drawing-center-text.mitcad-ui on a
# design that mitcad-cli makes (tools/ui-scripts/drawing-center-text.json:
# two blocks in a front view): with Snap to Grid and Center Dimension Text
# switched on in the sheet's panel, a horizontal and a slanted dimension
# placed, one dragged and one re-attached keep their text in the middle and
# their line's middle on the grid; a text dragged beyond an extension line
# stays there until Center Text puts it back, for one dimension and for two
# selected together, one undo step each.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-center-text-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-drawing-center-text.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/drawing-center-text.mitcad-ui
"$cli" run "$here/ui-scripts/drawing-center-text.json" --save "$work/blocks.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/blocks.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'center text driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log '"center_dimension_text":true' 'the setting switched on in the panel'
ui_expect_log '"center_text":true' 'Center Text sent from the panel'
ui_expect_log 'TestDriver: done' 'dimensions placed, dragged, re-attached and centered'
ui_finish 'UI drawing center text'

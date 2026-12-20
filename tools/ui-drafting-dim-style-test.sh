#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_line.rs core/model-api/src/drafting_dim_styles.rs core/drafting/src/dimension core/drafting/src/dimension.rs core/drafting/src/command core/model-drawing/src/annotate_drafting.rs core/model/src/document/drawings.rs
# check-all sources: tools/ui-scripts/drafting-dim-style.mitcad-ui tools/ui-scripts/drafting-dimensions.json
# A dimension style's own variables in 2D drafting (mitcad#5031) through
# the real UI, the shared
# input script tools/ui-scripts/drafting-dim-style.mitcad-ui (also run by
# tools/ui-windows-drafting-dim-style-test.ps1 and
# tools/ui-macos-drafting-dim-style-test.sh) on the design that mitcad-cli
# makes (tools/ui-scripts/drafting-dimensions.json: Drawing1 with one A3
# sheet, a line in its paper space): a dimension of 100 made with Linear,
# then Dimension Style setting the current style's DIMTXT to 5 by its
# option Variable, the variable's name and value, as one undo step.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drafting-dim-style-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drafting-dim-style.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/drafting-dimensions.json" --save "$work/drafting.mitcad" || exit 1
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/drafting-dim-style.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/drafting.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'drafting dimension style driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log '"command":"dim_style"' 'Dimension Style started by its alias'
ui_expect_log '"undo":"Dimension Style in the paper space of Sheet1 of Drawing1"' 'the style changed as one undo step'
ui_expect_log 'TestDriver: done' 'the style took the variable'
ui_finish 'UI drafting dimension style'

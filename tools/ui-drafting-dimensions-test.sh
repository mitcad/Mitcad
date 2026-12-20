#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_line.rs core/drafting/src/dimension core/drafting/src/dimension.rs core/drafting/src/command core/model-drawing/src/annotate_drafting.rs core/model/src/document/drawings.rs
# check-all sources: tools/ui-scripts/drafting-dimensions.mitcad-ui tools/ui-scripts/drafting-dimensions.json
# 2D drafting dimensions (mitcad#4745) through the real UI, the shared
# input script tools/ui-scripts/drafting-dimensions.mitcad-ui (also run by
# tools/ui-windows-drafting-dimensions-test.ps1 and
# tools/ui-macos-drafting-dimensions-test.sh) on the design that mitcad-cli
# makes (tools/ui-scripts/drafting-dimensions.json: Drawing1 with one A3
# sheet, a line in its paper space): Linear typed by its alias, clicks on
# the line's ends and above them making a dimension of 100, Dimension
# Override setting three decimals on it, each as one undo step.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drafting-dimensions-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drafting-dimensions.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/drafting-dimensions.json" --save "$work/drafting.mitcad" || exit 1
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/drafting-dimensions.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/drafting.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'drafting dimensions driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log '"command":"dim_linear"' 'Linear started by its alias'
ui_expect_log '"undo":"Linear in the paper space of Sheet1 of Drawing1"' 'the dimension made as one undo step'
ui_expect_log 'TestDriver: done' 'the sheet took the dimension'
ui_finish 'UI drafting dimensions'

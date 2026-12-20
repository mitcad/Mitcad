#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp tools/cli
# check-all sources: core/drafting/src/annotation.rs core/drafting/src/annotation core/drafting/src/render.rs core/drafting/src/command
# check-all sources: core/model-api/src/drafting_annotation.rs
# check-all sources: tools/ui-scripts/drafting-annotation-scaling.mitcad-ui tools/ui-scripts/drafting-annotation-scaling.json tools/ui-scripts/drafting-annotation-scaling.groups
# Annotation scaling of 2D drafting (mitcad#4901) through the real UI, the
# shared input script tools/ui-scripts/drafting-annotation-scaling.mitcad-ui
# (also run by tools/ui-windows-drafting-annotation-scaling-test.ps1 and
# tools/ui-macos-drafting-annotation-scaling-test.sh) on the design that
# mitcad-cli makes (tools/ui-scripts/drafting-annotation-scaling.json) and
# the DXF file written here from drafting-annotation-scaling.groups: an
# annotative text shown at 2.5 on the paper in viewports at 1:50 and 1:5,
# Annotation Scale typed in the model space and Scale List adding 1:25.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drafting-annotation-scaling-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drafting-annotation-scaling.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/drafting-annotation-scaling.json" --save "$work/drafting.mitcad" || exit 1
grep -v '^#' "$here/ui-scripts/drafting-annotation-scaling.groups" | tr '|' '\n' > "$work/notes.dxf"
export MITCAD_DRAFTING_DXF=$work/notes.dxf
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/drafting-annotation-scaling.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/drafting.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'drafting annotation scaling driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Drawing sheet drafting: ' 'the sheet drew its two viewports'
ui_expect_log '"command":"cannoscale"' 'Annotation Scale was typed in the model space'
ui_expect_log '"command":"scalelistedit"' 'Scale List was typed'
ui_expect_log 'TestDriver: done' 'the viewports showed their scales, the current scale and the list changed'
ui_finish 'UI drafting annotation scaling'

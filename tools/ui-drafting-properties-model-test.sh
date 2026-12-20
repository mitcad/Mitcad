#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp tools/cli
# check-all sources: core/model-api/src/drafting_layers.rs core/drafting/src/properties core/drafting/src/properties.rs core/drafting/src/layers.rs
# check-all sources: tools/ui-scripts/drafting-properties-model.mitcad-ui tools/ui-scripts/drafting-properties-model.json tools/ui-scripts/drafting-dynamic-door.dxf
# The Properties of the Model tab's selection (mitcad#5217) through the
# real UI, the shared input script
# tools/ui-scripts/drafting-properties-model.mitcad-ui (also run by
# tools/ui-windows-drafting-properties-model-test.ps1 and
# tools/ui-macos-drafting-properties-model-test.sh) on the design that
# mitcad-cli makes (tools/ui-scripts/drafting-properties-model.json) and
# the door of tools/ui-scripts/drafting-dynamic-door.dxf: a circle's Radius
# typed, a hatch's Scale typed, a block reference's attribute value typed,
# a mixed selection's Layer chosen, and the door's Visibility State chosen
# in the drawing panel.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drafting-properties-model-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drafting-properties-model.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/drafting-properties-model.json" --save "$work/drafting.mitcad" || exit 1
cp "$here/ui-scripts/drafting-dynamic-door.dxf" "$work/door.dxf" || exit 1
export MITCAD_DRAFTING_DXF=$work/door.dxf
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/drafting-properties-model.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/drafting.mitcad"
for _ in $(seq 1 750); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'drafting properties driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log '"radius":"8"' 'the circle'"'"'s radius typed'
ui_expect_log '"pattern_scale":"2"' 'the hatch'"'"'s scale typed'
ui_expect_log '"attribute:NUMBER":"D9"' 'the attribute'"'"'s value typed'
ui_expect_log '"layer":"Walls"' 'the mixed selection moved to Walls'
ui_expect_log '"dynamic:Visibility State":"Closed"' 'the door shown closed'
ui_expect_log 'TestDriver: done' 'every step passed'
ui_finish 'UI drafting properties of the model space'

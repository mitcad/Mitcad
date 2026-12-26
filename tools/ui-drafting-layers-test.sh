#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_layers.rs core/drafting/src/layers.rs core/drafting/src/properties.rs
# check-all sources: core/model/src/drawing core/model-leaves/src/drawing tools/ui-scripts/drafting-layers.mitcad-ui tools/ui-scripts/drafting-layers.json
# check-all sources: app/MainWindow.cpp app/framework/MessageLog.cpp app/browser/DocumentHost.hpp
# The 2D drafting layers and the Properties palette (mitcad#4743) through
# the real UI, the shared input script tools/ui-scripts/drafting-layers.mitcad-ui
# (also run by tools/ui-windows-drafting-layers-test.ps1 and
# tools/ui-macos-drafting-layers-test.sh) on the design that mitcad-cli
# makes (tools/ui-scripts/drafting-layers.json: Drawing1 with two model
# space viewports and a line on the sheet): the sheet panel's New Layer
# adds Layer1, view 1's VP Freeze freezes it in that viewport only, and
# the Properties palette moves the sheet's line to Layer1 and gives it the
# DASHED line type.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drafting-layers-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drafting-layers.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/drafting-layers.json" --save "$work/drafting.mitcad" || exit 1
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/drafting-layers.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/drafting.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'drafting layers driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log '"cmd":"drafting_add_layer"' 'New Layer added a layer'
ui_expect_log 'TestDriver: model text layers.name=Layer1.viewport_frozen = true' 'VP Freeze froze Layer1 in view 1'
ui_expect_log 'TestDriver: model text layers.name=Layer1.viewport_frozen = false' 'Layer1 stayed thawed in view 2'
ui_expect_log '"linetype":"DASHED"' 'the Properties palette changed the line type'
ui_expect_log 'TestDriver: done' 'a layer made, frozen in one viewport, a selection moved to it and dashed'
ui_finish 'UI drafting layers'

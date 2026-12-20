#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverWidgets.cpp app/icons tools/cli
# check-all sources: core/model-api/src/drafting_layers.rs core/model-api/src/drafting_line.rs core/drafting/src/variables.rs core/drafting/src/command/select_cmds.rs core/drafting/src/space.rs
# check-all sources: tools/ui-scripts/drafting-panel-5543.mitcad-ui tools/ui-scripts/drafting-panel-5543.json
# The drawing panel without a sideways scroll bar (mitcad#5543): the
# shared input script tools/ui-scripts/drafting-panel-5543.mitcad-ui on the
# design that mitcad-cli makes (tools/ui-scripts/drafting-panel-5543.json:
# 40 layers of long names, three lines and a circle): at the panel's 280
# and 230 px no list shows a sideways scroll bar; the current-layer
# choice, the New Entities rows (Color, Line Weight, Text Height), the
# Properties header's type filter, Quick Select and Select Objects.
# Also run by tools/ui-windows-drafting-panel-5543-test.ps1 and
# tools/ui-macos-drafting-panel-5543-test.sh.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drafting-panel-5543-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drafting-panel-5543.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/drafting-panel-5543.json" --save "$work/panel.mitcad" || exit 1
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/drafting-panel-5543.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/panel.mitcad"
for _ in $(seq 1 1200); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'drafting panel driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Drawing panel draftLayerList sideways scroll bar none' 'the layer list without a sideways scroll bar'
ui_expect_log 'Drawing panel width 230 remembered' 'the panel at its least width'
ui_expect_log '"cmd":"drafting_set_variables"' 'a New Entities row set'
ui_expect_log '"how":"filter"' 'the type filter narrowed the selection'
ui_expect_log 'TestDriver: done' 'the panel without a sideways scroll bar, its new controls working'
ui_finish 'UI drafting panel without a sideways scroll bar'

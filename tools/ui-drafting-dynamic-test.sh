#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp tools/cli
# check-all sources: core/model-api/src/drafting_dynamic.rs core/model-api/src/drafting_xref.rs core/drafting/src/dynamic core/drafting/src/command/dynamic_cmd.rs
# check-all sources: tools/ui-scripts/drafting-dynamic.mitcad-ui tools/ui-scripts/drafting-dynamic-door.dxf tools/ui-scripts/drafting-dxf-export.json
# 2D drafting dynamic block values (mitcad#5191) through the real UI, the
# shared input script tools/ui-scripts/drafting-dynamic.mitcad-ui (also run
# by tools/ui-windows-drafting-dynamic-test.ps1 and
# tools/ui-macos-drafting-dynamic-test.sh) on the design that mitcad-cli
# makes (tools/ui-scripts/drafting-dxf-export.json) and the door of
# tools/ui-scripts/drafting-dynamic-door.dxf: Dynamic Value typed on the
# command line makes the door 36 wide, then Visibility State shows it
# closed with the width kept.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drafting-dynamic-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drafting-dynamic.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/drafting-dxf-export.json" --save "$work/drafting.mitcad" || exit 1
cp "$here/ui-scripts/drafting-dynamic-door.dxf" "$work/door.dxf" || exit 1
export MITCAD_DRAFTING_DXF=$work/door.dxf
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/drafting-dynamic.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/drafting.mitcad"
for _ in $(seq 1 750); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'drafting dynamic driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Drawing opened: D2 Door' 'the door read from the DXF file opened'
ui_expect_log '"undo":"Dynamic Value in the model space of Door"' 'the door made 36 wide'
ui_expect_log '"undo":"Visibility State in the model space of Door"' 'the door shown closed'
ui_expect_log 'TestDriver: done' 'the width kept'
ui_finish 'UI drafting dynamic block values'

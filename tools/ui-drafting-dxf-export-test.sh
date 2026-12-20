#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/files/MainWindowProjectMenu.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: core/model-api/src/drafting_dxf.rs core/drafting/src/dxf
# check-all sources: tools/ui-scripts/drafting-dxf-export.mitcad-ui tools/ui-scripts/drafting-dxf-export.json
# DXF with Model and Layouts (mitcad#4748) through the real UI, the shared
# input script tools/ui-scripts/drafting-dxf-export.mitcad-ui (also run by
# tools/ui-windows-drafting-dxf-export-test.ps1 and
# tools/ui-macos-drafting-dxf-export-test.sh) on the design that mitcad-cli
# makes (tools/ui-scripts/drafting-dxf-export.json) and a DXF file of one
# line written here: the drawing read from it is written back with its
# model space and its sheet as a layout, and that file reads back the same.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drafting-dxf-export-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drafting-dxf-export.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/drafting-dxf-export.json" --save "$work/drafting.mitcad" || exit 1
# One line from 0,0 to 8,0, in millimeters.
printf '0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n0\nLINE\n5\n100\n8\n0\n10\n0\n20\n0\n11\n8\n21\n0\n0\nENDSEC\n0\nEOF\n' \
  > "$work/plan.dxf"
export MITCAD_DRAFTING_DXF=$work/plan.dxf
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/drafting-dxf-export.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/drafting.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'drafting DXF export driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Drawing opened: D2 Plan' 'the drawing read from the DXF file opened'
ui_expect_log 'plan-out.dxf: drafting of drawing Plan, 1 layouts' 'DXF with Model and Layouts wrote the file'
ui_expect_log 'TestDriver: done' 'the file written read back with its line and its layout'
ui_finish 'UI drafting DXF export'

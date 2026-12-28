#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/files/MainWindowProjectMenu.cpp app/framework/Dialogs.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: core/model-api/src/drafting_dxf.rs core/model-api/src/drawings.rs core/drafting/src/dxf
# check-all sources: tools/ui-scripts/drafting-dxf-version.mitcad-ui tools/ui-scripts/drafting-dxf-export.json
# DXF with Model and Layouts in a DXF version chosen (mitcad#5131) through
# the real UI, the shared input script
# tools/ui-scripts/drafting-dxf-version.mitcad-ui (also run by
# tools/ui-windows-drafting-dxf-version-test.ps1 and
# tools/ui-macos-drafting-dxf-version-test.sh) on the design that
# mitcad-cli makes (tools/ui-scripts/drafting-dxf-export.json) and an R2018
# DXF file of one line in a true color written here: written in its own
# version, the first file type, and in R2000 chosen in the file types,
# each read back in its version.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drafting-dxf-version-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drafting-dxf-version.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/drafting-dxf-export.json" --save "$work/drafting.mitcad" || exit 1
# An R2018 file of one line from 0,0 to 8,0 in a true color, in millimeters.
printf '0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1032\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n0\nLINE\n5\n100\n8\n0\n420\n1689630\n10\n0\n20\n0\n11\n8\n21\n0\n0\nENDSEC\n0\nEOF\n' \
  > "$work/plan.dxf"
export MITCAD_DRAFTING_DXF=$work/plan.dxf
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/drafting-dxf-version.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/drafting.mitcad"
for _ in $(seq 1 750); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'drafting DXF version driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Drawing opened: D2 Plan' 'the drawing read from the DXF file opened'
ui_expect_log 'plan-own.dxf: DXF version R2018' 'the drawing written in its own version'
ui_expect_log 'plan-r2000.dxf: DXF version R2000' 'the drawing written in R2000 chosen in the file types'
ui_expect_log 'TestDriver: done' 'each file read back in its version'
ui_finish 'UI drafting DXF version'

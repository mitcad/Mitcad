#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files app/drawings app/MainWindow.cpp app/framework/TestDriver.cpp app/framework/TestDriverSketch.cpp
# check-all sources: core/drafting/src/recover.rs core/drafting/src/dxf/recover.rs core/drafting/src/audit.rs
# check-all sources: core/model-api/src/drafting_dxf.rs core/model-api/src/drafting_dwg.rs
# check-all sources: tools/ui-scripts/drafting-recover.mitcad-ui
# Recover of a damaged DXF file (mitcad#5229) through the real UI, the
# shared input script tools/ui-scripts/drafting-recover.mitcad-ui (also run
# by tools/ui-windows-drafting-recover-test.ps1 and
# tools/ui-macos-drafting-recover-test.sh) on a synthetic plate written
# here cut inside its circle: File › Open refuses it and offers Recover,
# which is taken; the file opens as a new design whose drawing holds the
# two lines, the status line saying what was mended, and its Model tab
# draws them.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drafting-recover-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drafting-recover.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
# The plate cut inside its circle: a group code and its value a line each,
# the last code without its value or line break (with the break, the
# reader takes an empty value and opens the file).
{
  printf '%s\n' 0 SECTION 2 HEADER 9 '$INSUNITS' 70 4 0 ENDSEC 0 SECTION 2 ENTITIES \
    0 LINE 8 0 10 0 20 0 11 100 21 0 0 LINE 8 0 10 100 20 0 11 100 21 50 0 CIRCLE 8 0
  printf '10'
} > "$work/cut.dxf"
export MITCAD_DRAFTING_CUT_DXF=$work/cut.dxf
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/drafting-recover.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --no-native-dialogs
for _ in $(seq 1 1500); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'drafting Recover driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Recover offered for cut.dxf: ' 'Recover was offered for the refused file'
ui_expect_log 'Recover taken for cut.dxf' 'Recover was taken'
ui_expect_log 'Recovered cut.dxf: Recovered 2 entities: ' 'the two lines were recovered'
ui_expect_log 'Status warning: Recovered 2 entit' 'the status line said what was mended'
ui_expect_log 'TestDriver: drafting ink recover-model.png: ' 'the recovered lines were drawn'
ui_expect_log 'TestDriver: done' 'the cut file was recovered and its Model tab drew it'
ui_finish 'UI drafting Recover'

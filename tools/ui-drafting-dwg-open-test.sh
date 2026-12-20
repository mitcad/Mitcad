#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files app/drawings app/framework/TestDriver.cpp app/framework/TestDriverSketch.cpp tools/cli
# check-all sources: core/dwg/src/to_dxf core/dwg/src/sample2d.rs core/drafting/src/dwg.rs core/drafting/src/proxy.rs
# check-all sources: core/model-api/src/drafting_dwg.rs core/ffi/src/dwg_import.rs
# check-all sources: tools/ui-scripts/drafting-dwg-open.mitcad-ui
# File › Open of a .dwg with 2D content (mitcad#4752) through the real UI,
# the shared input script tools/ui-scripts/drafting-dwg-open.mitcad-ui
# (also run by tools/ui-windows-drafting-dwg-open-test.ps1 and
# tools/ui-macos-drafting-dwg-open-test.sh) on the DWG reader's 2D test
# drawing that mitcad-cli writes (R2018): it opens through the import
# process as a design with the drawing plan, and its Model tab draws the
# proxy entity's graphics and the multileader's leader.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drafting-dwg-open-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drafting-dwg-open.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" import-dwg --write-test "$work/plan.dwg" --version R2018 --case 2d > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail 'cannot write the 2D test drawing'; exit 1; }
export MITCAD_DRAFTING_DWG=$work/plan.dwg
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/drafting-dwg-open.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --no-native-dialogs
for _ in $(seq 1 1500); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'drafting DWG open driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Opened plan.dwg as the drawing plan: ' 'the .dwg opened as a drawing'
ui_expect_log 'Drawing model space shown: D1' 'the Model tab showed its model space'
ui_expect_log 'TestDriver: drafting ink dwg-model.png: ' 'the proxy graphics and the multileader were drawn'
ui_expect_log 'TestDriver: done' 'the drawing opened and its Model tab drew it'
ui_finish 'UI drafting DWG open'

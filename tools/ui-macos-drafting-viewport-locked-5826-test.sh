#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_viewports.rs core/model-api/src/drafting_view.rs
# check-all sources: tools/ui-scripts/drafting-viewport-locked-5826.mitcad-ui tools/ui-scripts/drafting-viewport-locked-5826.json
# A model space view's Display Locked note in its panel (mitcad#5826): the
# shared steps of tools/ui-drafting-viewport-locked-5826-test.sh in the Qt
# frontend.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-drafting-viewport-locked-5826-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=300
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/drafting-viewport-locked-5826.json" --save "$MITCAD_TEST_WORK/views.mitcad" || exit 1
MITCAD_TEST_INPUT=$here/ui-scripts/drafting-viewport-locked-5826.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app drafting-viewport-locked-5826 --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/views.mitcad"
ui_expect_log 'model space view 1 panel note: Display Locked' 'the note shown while the frame has Display Locked'
ui_expect_log '^TestDriver: done' 'a model space view'"'"'s Display Locked note'
ui_expect_no_log 'TestDriver: FAIL' 'no failed assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt drafting: a model space view'"'"'s Display Locked note'

#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_views.rs core/model-api/src/drafting_line.rs core/drafting/src/named_views.rs core/drafting/src/command
# check-all sources: tools/ui-scripts/drafting-named-views.mitcad-ui tools/ui-scripts/drafting-named-views.json
# Named views of 2D drafting (mitcad#5226): the shared input script
# tools/ui-scripts/drafting-named-views.mitcad-ui of
# tools/ui-drafting-named-views-test.sh in the Qt frontend: the Model tab
# opening on the extents, a window saved by View's Window, zoomed away and
# restored by View's Restore and from the sheet panel's Named views list,
# the sheet's view restored from the Model tab, and View's Save of the
# window shown.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-drafting-named-views-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=180
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/drafting-named-views.json" --save "$MITCAD_TEST_WORK/drafting.mitcad" || exit 1
MITCAD_TEST_INPUT=$here/ui-scripts/drafting-named-views.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app drafting-named-views --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/drafting.mitcad"
ui_expect_log '^Drafting view opened on the extents$' 'the Model tab opened on the extents'
ui_expect_log '^Drafting named views: Model .* Detail \| Sheet1 .* Title$' 'the panel listed the views by space'
ui_expect_log '"view":\{"change":"restore"' "View's Restore restored the view"
ui_expect_log '^Drafting named view restored: Detail on the model space$' 'the view was shown on the Model tab'
ui_expect_log '^Drafting named view restored: Title on sheet 1$' "the sheet's view was shown on its sheet"
ui_expect_log '^TestDriver: done' 'named views were saved and restored'
ui_expect_no_log 'TestDriver: FAIL' 'no failed named view assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt drafting named views'

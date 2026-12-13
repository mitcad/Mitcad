#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/ParametersDialog.cpp app/browser/ParameterLocations.cpp app/browser/BrowserController.cpp tools/cli
# check-all sources: tools/ui-scripts/parameter-grouping.json tools/ui-scripts/parameter-grouping.mitcad-ui
# check-all sources: tools/ui-scripts/parameter-grouping-second.mitcad-ui tools/ui-scripts/parameter-grouping-reopen.mitcad-ui
# Edit Parameters grouped by model location or by parameter name
# (mitcad#3255), the walk-through of mitcad#3435: the shared input scripts
# of tools/ui-parameter-grouping-test.sh in the Qt frontend, on two designs
# that mitcad-cli makes (tools/ui-scripts/parameter-grouping.json): both
# groupings and scopes, the sort, Find in Browser and Find in Timeline from
# the headings, a sketch's references changed with the window open, a
# parameter added in a grouped view, the user's groups kept, and after a
# restart each design reopened with its own grouping.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-parameter-grouping-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=300
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
for design in first second; do
  "$cli" run "$here/ui-scripts/parameter-grouping.json" --save "$MITCAD_TEST_WORK/grouping-$design.mitcad" || exit 1
done

# run_script <script> <design>: a shared script on one of the designs; the
# runs share the settings (MITCAD_SETTINGS_DIR of ui_init), so a later run
# is a restart.
run_script() {
  MITCAD_TEST_INPUT=$here/ui-scripts/$1.mitcad-ui MITCAD_TEST_STEP_MS=100 \
    ui_run_app "$1-$2" --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/grouping-$2.mitcad"
  ui_expect_log '^TestDriver: done' "the steps of $1 on the $2 design"
  ui_expect_no_log 'TestDriver: FAIL' "no failed assertion ($1, $2 design)"
}

run_script parameter-grouping first
ui_expect_log '^Parameters grouping of the design: none user$' 'the default is Standard view'
ui_expect_log '^Parameters grouped by model location \(user parameters\): \[Datum\] width; ' 'grouped by model location'
ui_expect_log '^Parameters grouped by parameter name \(user parameters\): width: Datum \| ' 'grouped by parameter name'
ui_expect_log '^Parameters sorted by name descending$' 'sorted both ways'
ui_expect_log '^Browser selected: Root/Frame:1/Peg:2$' 'the second placement found in the browser'
ui_expect_log '^Timeline group Peg body expanded$' 'a feature in a folded group found in the timeline'
ui_expect_log '^Context menu on Not Used: none$' 'no navigation without a model place'
ui_expect_log '^Dimension k5 = base \* 16 ' "the sketch's reference replaced"
ui_expect_log '^Created user parameter extra = 7 mm ' 'a parameter added in a grouped view'
ui_expect_log '^Parameters grouping: location all \(from the scope list\)$' 'the first design left grouped'
run_script parameter-grouping-second second
ui_expect_log '^Parameters grouping of the design: none user$' "the second design's own choice"
ui_expect_log '^Parameters grouping: name user \(from the grouping list\)$' 'the second design grouped by name'
export MITCAD_TEST_GROUPING='location all' MITCAD_TEST_GROUPED='model location (all parameters)'
run_script parameter-grouping-reopen first
ui_expect_log '^Parameters grouping of the design: location all$' 'the first design after a restart'
export MITCAD_TEST_GROUPING='name user' MITCAD_TEST_GROUPED='parameter name (user parameters)'
run_script parameter-grouping-reopen second
ui_expect_log '^Parameters grouping of the design: name user$' 'the second design after a restart'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt Edit Parameters grouping'

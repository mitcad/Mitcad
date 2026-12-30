#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/ParametersDialog.cpp app/browser/ParametersDialog.hpp app/browser/ParameterLocations.cpp
# check-all sources: app/browser/ParameterPathMenu.cpp app/browser/ParameterPathMenu.hpp
# check-all sources: app/browser/ParameterLocations.hpp app/browser/BrowserController.cpp app/browser/BrowserPanel.cpp
# check-all sources: app/browser/TimelineWidget.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: core/model-commands/src/document/parameter_locations.rs core/model-api/src/parameter_locations.rs
# check-all sources: tools/ui-scripts/parameter-grouping.json tools/ui-scripts/parameter-grouping.mitcad-ui
# check-all sources: tools/ui-scripts/parameter-grouping-second.mitcad-ui tools/ui-scripts/parameter-grouping-reopen.mitcad-ui
# Edit Parameters grouped by model location or by parameter name
# (mitcad#3255), the walk-through of mitcad#3435, through the real UI: the
# shared input scripts tools/ui-scripts/parameter-grouping*.mitcad-ui (also
# run by the Windows and macOS wrappers) on two designs that mitcad-cli
# makes from tools/ui-scripts/parameter-grouping.json (a shared parameter
# in both placements of a peg's sketch and in a feature on another body, a
# plane without a sketch, a formula-only parameter, unused ones, the
# user's group Pegs, a timeline group).
#   - Both groupings and both scopes show their headings and rows; No
#     grouping is the plain table; Name sorts headings and children both
#     ways.
#   - Find in Browser and Find in Timeline from a parent component, each
#     placement of the shared component, a sketch, a body, a sketch behind
#     a component filter and a feature in a folded group land on it; rows
#     without a model place offer nothing.
#   - With Sketch2 and the window open, a value edited and a dimension's
#     reference replaced and removed move the rows of both groupings.
#   - A user parameter is added from a grouped view; Standard view shows the
#     user's group as it was.
#   - After a restart each design reopens with its own grouping and scope.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-parameter-grouping-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-parameter-grouping.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
for design in first second; do
  "$cli" run "$here/ui-scripts/parameter-grouping.json" --save "$work/grouping-$design.mitcad" > "$work/cli-$design.log" 2>&1 ||
    { cat "$work/cli-$design.log"; ui_fail "mitcad-cli: the $design design"; exit 1; }
done
ui_start_display

# run_script <script> <design>: a shared script on one of the designs; the
# runs share the settings, so a later run is a restart.
run_script() {
  export MITCAD_TEST_INPUT=$here/ui-scripts/$1.mitcad-ui
  ui_start_app --ui=qt --no-mcp --open "$work/grouping-$2.mitcad"
  for _ in $(seq 1 1500); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the parameter grouping driver timed out ($1, $2 design)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "the parameter grouping driver failed ($1, $2 design)"; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "the steps of $1 on the $2 design"
}

run_script parameter-grouping first
ui_expect_log 'Parameters grouping of the design: none user' 'the default is Standard view'
ui_expect_log 'Parameters grouped by model location (user parameters): [Datum] width; ' 'grouped by model location'
ui_expect_log 'Parameters grouped by parameter name (user parameters): width: Datum | ' 'grouped by parameter name'
ui_expect_log 'Parameters sorted by name descending' 'sorted both ways'
ui_expect_log 'Browser selected: Root/Frame:1/Peg:2' 'the second placement found in the browser'
ui_expect_log 'Timeline group Peg body expanded' 'a feature in a folded group found in the timeline'
ui_expect_log 'Context menu on Not Used: none' 'no navigation without a model place'
ui_expect_log 'Dimension k5 = base * 16' "the sketch's reference replaced"
ui_expect_log 'Created user parameter extra = 7 mm' 'a parameter added in a grouped view'
ui_expect_log 'Parameters grouping: location all (from the scope list)' 'the first design left grouped'
run_script parameter-grouping-second second
ui_expect_log 'Parameters grouping of the design: none user' "the second design's own choice"
ui_expect_log 'Parameters grouping: name user (from the grouping list)' 'the second design grouped by name'
export MITCAD_TEST_GROUPING='location all' MITCAD_TEST_GROUPED='model location (all parameters)'
run_script parameter-grouping-reopen first
ui_expect_log 'Parameters grouping of the design: location all' 'the first design after a restart'
export MITCAD_TEST_GROUPING='name user' MITCAD_TEST_GROUPED='parameter name (user parameters)'
run_script parameter-grouping-reopen second
ui_expect_log 'Parameters grouping of the design: name user' 'the second design after a restart'
ui_finish 'UI Edit Parameters grouping'

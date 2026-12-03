#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/tutorials/GuideStep.cpp app/tutorials/TutorialGuide.cpp app/tutorials/MainWindowGuide.cpp
# check-all sources: app/framework/Ribbon.cpp app/framework/TestDriverCommands.cpp tools/cli
# check-all sources: tools/ui-scripts/guide-toolbar.mitcad-ui tools/ui-scripts/workspaces.json tools/ui-guide-checks.sh
# A tutorial's guide steps on the toolbar's own places (mitcad#2370) in the
# Qt frontend on macOS, as tools/ui-guide-toolbar-test.sh on Linux: the
# shared steps tools/ui-scripts/guide-toolbar.mitcad-ui on a box with one
# drawing that mitcad-cli makes (tools/ui-scripts/workspaces.json), in the
# Floating and the Docked layout. The selector's and the Surface tab's
# centres lie in their steps' outlines, Design's entry in its step's, the
# timeline's outline is a wide bar, and the callout of the timeline step
# stays clear of it (mitcad#3046, GitHub mitcad/Mitcad#1013).
# Usage: tools/ui-macos-guide-toolbar-test.sh <app> <mitcad-cli> <output>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
# shellcheck source=tools/ui-guide-checks.sh
. "$here/ui-guide-checks.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-guide-toolbar-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=240
export MITCAD_TEST_WORK=$UI_OUT/files
rm -rf "$MITCAD_TEST_WORK"
mkdir -p "$MITCAD_TEST_WORK"
design=$MITCAD_TEST_WORK/guide.mitcad
"$cli" run "$here/ui-scripts/workspaces.json" --save "$design" > "$UI_OUT/setup.log" 2>&1 ||
  { cat "$UI_OUT/setup.log"; echo 'FAIL: mitcad-cli run workspaces.json' >&2; exit 1; }
for layout in floating docked; do
  MITCAD_TEST_INPUT=$here/ui-scripts/guide-toolbar.mitcad-ui MITCAD_TEST_STEP_MS=100 \
    ui_run_app "guide-toolbar-$layout" --ui=qt --no-recovery --no-mcp --chrome=$layout --open "$design"
  ui_expect_log '^TestDriver: done' "the toolbar's guide steps ($layout)"
  ui_expect_no_log 'TestDriver: FAIL' "no failed guide assertion ($layout)"
  ui_expect_log 'Guide: step selector done: the workspace selector opened' "opening the selector completes its step ($layout)"
  ui_expect_log 'Guide: step make done: the workspace MAKE chosen' "choosing Make ($layout)"
  ui_expect_log 'Guide: step surface done: the tab SURFACE activated' "a click on the Surface tab ($layout)"
  ui_expect_log '^Guide: step timeline left [(]ended[)]$' "the timeline step ended by the page ($layout)"
  for check in "selector|^Ribbon workspace at |the workspace selector" \
               "design|^Ribbon workspace entry DESIGN at |Design's entry in the open list" \
               "surface|^Ribbon tab SURFACE at |the Surface tab"; do
    IFS='|' read -r step place what <<< "$check"
    result=$(guide_covers "$UI_LOG_FILE" "$step" "$place")
    [ "${result%% *}" = ok ] && ui_pass "$what outlined ($layout): ${result#ok }" ||
      ui_fail "$what is not outlined ($layout): $result"
  done
  result=$(guide_clear "$UI_LOG_FILE" timeline)
  [ "${result%% *}" = ok ] && ui_pass "the callout clear of the timeline ($layout): ${result#ok }" ||
    ui_fail "the callout covers the timeline ($layout): $result"
done
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt guide steps on the toolbar'

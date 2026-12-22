#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowPanelHelp.cpp app/commands/GuideSections.cpp app/framework/UserGuide.hpp
# check-all sources: app/framework/CommandPanelHeader.cpp tools/ui-scripts/panel-help.mitcad-ui
# A command panel's Help button (mitcad#4943) in the Qt frontend on macOS,
# Docked and Floating, as tools/ui-panel-help-test.sh on Linux: the shared
# steps tools/ui-scripts/panel-help.mitcad-ui on the demo block. Router
# Edge's Help logs the User Guide's address at Router Edge's section
# (#router-edge), Box's the guide's start (the tests' URL log, no browser).
# Usage: tools/ui-macos-panel-help-test.sh <app> <output>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ "$#" != 2 ]; then
  echo 'usage: ui-macos-panel-help-test.sh <app> <output>' >&2
  exit 2
fi
ui_init "$1" "$2"
UI_TIMEOUT=180
guide='https://github[.]com/mitcad/Mitcad/blob/(main|v[0-9]+[.][0-9]+[.][0-9]+)/docs/user-guide[.]md'
# A section is in its chapter's file, docs/user-guide/<chapter>.md (mitcad#5699).
section='https://github[.]com/mitcad/Mitcad/blob/(main|v[0-9]+[.][0-9]+[.][0-9]+)/docs/user-guide/[a-z0-9-]+[.]md#router-edge'
for chrome in docked floating; do
  MITCAD_TEST_LOG_URLS=1 MITCAD_TEST_INPUT=$here/ui-scripts/panel-help.mitcad-ui MITCAD_TEST_STEP_MS=100 \
    ui_run_app "panel-help-$chrome" --ui=qt --demo --no-recovery --no-mcp "--chrome=$chrome"
  ui_expect_log "^Panel Router Edge help opened: $section\$" "$chrome: Router Edge's Help at its section"
  ui_expect_log "Open URL [(]test, not opened[)]: $section\$" "$chrome: the section only logged in the test"
  ui_expect_log "^Panel Box help opened: $guide\$" "$chrome: Box's Help at the guide's start"
  ui_expect_log '^TestDriver: done' "$chrome: the command panel Help steps"
  ui_expect_no_log 'TestDriver: FAIL' "$chrome: no failed driver assertion"
done
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt command panel Help'

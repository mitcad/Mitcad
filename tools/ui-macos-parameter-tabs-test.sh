#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/ParametersDialog.cpp app/browser/ParametersDialog.hpp app/browser/ParametersSearch.cpp
# check-all sources: app/browser/ParametersSearch.hpp app/browser/TablesPage.cpp app/browser/TablesPage.hpp
# check-all sources: app/framework/TestDriverCommands.cpp tools/cli tools/ui-scripts/parameter-tabs.json
# check-all sources: tools/ui-scripts/parameter-tabs-macos.mitcad-ui
# check-all sources: tools/ui-scripts/parameter-tabs-reopen-macos.mitcad-ui
# Edit Parameters' User Parameters and Model Parameters tabs, the tabs'
# order and the Search across the tabs on macOS (mitcad#4658, the macOS
# part of tools/ui-parameter-tabs-test.sh, mitcad#4492) in the Qt
# frontend, on the design that mitcad-cli makes from
# tools/ui-scripts/parameter-tabs.json. The shared scripts
# parameter-tabs*.mitcad-ui show the tabs by Alt+U, Alt+M, Alt+F and
# Alt+T, which macOS does not have; their macOS twins
# parameter-tabs*-macos.mitcad-ui take the same walk by macOS's keys:
#   - The tabs by Command+} and Command+{ (Command+Shift+] and [),
#     Control+Tab and Control+Shift+Tab, round at both ends, and by Left
#     and Right in the focused tab row, which keeps the keyboard.
#   - Search from every tab: the matching tabs, the tab opened, the hit
#     revealed, the keyboard kept in Search, no match leaving the tab.
#   - The dialog at 760 x 420 and at 1400 x 760 (Linux's 1500 x 760 is
#     wider than the 1440 wide screen of the macOS test): it fits, Search
#     is whole.
#   - Tables dragged to the front: the order kept after a restart, the
#     keys following it.
# Exit status: 0 passed, 1 failed, 2 wrong usage, 77 skipped (no window
# server).
# Usage: tools/ui-macos-parameter-tabs-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-parameter-tabs}"
UI_TIMEOUT=240
cli=$2
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/parameter-tabs.json" --save "$MITCAD_TEST_WORK/parameter-tabs.mitcad" \
  > "$UI_OUT/cli.log" 2>&1 || {
  cat "$UI_OUT/cli.log" >&2
  ui_fail 'mitcad-cli: the design'
  exit 1
}

# run_script <script>: a script on the design; the runs share the settings
# (ui_init's root), so the second run is a restart.
run_script() {
  MITCAD_TEST_INPUT=$here/ui-scripts/$1.mitcad-ui MITCAD_TEST_STEP_MS=100 \
    ui_run_app "$1" --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/parameter-tabs.mitcad"
  ui_expect_no_log 'TestDriver: FAIL' "no failed assertion ($1)"
  ui_expect_log '^TestDriver: done' "the steps of $1"
}

run_script parameter-tabs-macos
ui_expect_log '^Parameters tab order: User Parameters, Model Parameters, Form, Tables$' 'the default order'
ui_expect_log '^Parameters tab shown: Model Parameters$' 'Command+} shows Model Parameters'
ui_expect_log '^Parameters search "hole": User Parameters, Form; showing User Parameters$' 'a text of two tabs'
ui_expect_log '^Parameters search reveals on Tables: Screws cell 2,1$' "a table's cell revealed"
ui_expect_log '^Parameters search "zzzz": no matches; showing Tables$' 'no match leaves the tab'
ui_expect_log '^Parameters search cleared$' 'the search cleared'
ui_expect_log '^Parameters tab order: Tables, User Parameters, Model Parameters, Form$' 'Tables dragged to the front'
run_script parameter-tabs-reopen-macos
ui_expect_log '^Parameters tab order: Tables, User Parameters, Model Parameters, Form$' 'the order after a restart'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: UI macOS Edit Parameters tabs'

#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/ParametersDialog.cpp app/browser/ParametersDialog.hpp app/browser/ParametersSearch.cpp
# check-all sources: app/browser/ParametersSearch.hpp app/browser/TablesPage.cpp app/browser/TablesPage.hpp
# check-all sources: app/framework/TestDriverCommands.cpp tools/cli tools/ui-scripts/parameter-tabs.json
# check-all sources: tools/ui-scripts/parameter-tabs.mitcad-ui tools/ui-scripts/parameter-tabs-reopen.mitcad-ui
# Edit Parameters' User Parameters and Model Parameters tabs, the tabs'
# order and the Search across the tabs (mitcad#4492, GitHub
# mitcad/Mitcad#1572 and #1571) through the real UI: the input scripts
# tools/ui-scripts/parameter-tabs*.mitcad-ui on a design that mitcad-cli
# makes from tools/ui-scripts/parameter-tabs.json (grouped and published
# user parameters, a model parameter with a comment, a form, a table).
#   - The default order User Parameters, Model Parameters, Form, Tables;
#     each parameter tab holds its own kind; Alt+U, Alt+M, Alt+F, Alt+T
#     show the tabs and each tab's letters are unique; Edit Formula…
#     follows the row selected on the tab shown.
#   - Search from every tab: the matching tabs, the tab opened (the shown
#     one kept when it matches), the hit revealed, the keyboard kept in
#     Search, no match leaving the tab, clearing restoring the rows.
#   - The grouping list's Standard view.
#   - The dialog fits narrow and wide with Search whole.
#   - Tables dragged to the front: the order kept after a restart, each
#     tab's key and page following it.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-parameter-tabs-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-parameter-tabs.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
"$cli" run "$here/ui-scripts/parameter-tabs.json" --save "$work/parameter-tabs.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail "mitcad-cli: the design"; exit 1; }
ui_start_display

# run_script <script>: a script on the design; the runs share the
# settings, so the second run is a restart.
run_script() {
  export MITCAD_TEST_INPUT=$here/ui-scripts/$1.mitcad-ui
  ui_start_app --ui=qt --no-mcp --open "$work/parameter-tabs.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the parameter tabs driver timed out ($1)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "the parameter tabs driver failed ($1)"; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "the steps of $1"
}

run_script parameter-tabs
ui_expect_log 'Parameters tab order: User Parameters, Model Parameters, Form, Tables' 'the default order'
ui_expect_log 'Parameters tab shown: Model Parameters' 'Alt+M shows Model Parameters'
ui_expect_log 'Parameters search "hole": User Parameters, Form; showing User Parameters' 'a text of two tabs'
ui_expect_log 'Parameters search reveals on Tables: Screws cell 2,1' "a table's cell revealed"
ui_expect_log 'Parameters search "zzzz": no matches; showing Tables' 'no match leaves the tab'
ui_expect_log 'Parameters search cleared' 'the search cleared'
ui_expect_log 'Parameters tab order: Tables, User Parameters, Model Parameters, Form' 'Tables dragged to the front'
run_script parameter-tabs-reopen
ui_expect_log 'Parameters tab order: Tables, User Parameters, Model Parameters, Form' 'the order after a restart'
ui_finish 'UI Edit Parameters tabs'

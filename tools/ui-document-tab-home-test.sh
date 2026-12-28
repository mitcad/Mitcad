#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/DocumentFrame.cpp app/DocumentFrame.hpp app/MainWindowStart.cpp app/files/StartPage.cpp
# check-all sources: app/framework/TestDriverDocuments.cpp app/framework/TestDriverDocumentWindows.cpp
# check-all sources: app/framework/TestDriver.cpp tools/ui-scripts/document-tab-home.mitcad-ui
# check-all sources: tools/ui-scripts/panel-message-top.json tools/cli
# A design left on the Start page (Home) comes back on the first click on
# its tab (mitcad#3041), through the real UI, the input script
# tools/ui-scripts/document-tab-home.mitcad-ui on a cube that mitcad-cli
# makes and an untitled design beside it, in the Docked and the Floating
# layout: Home on design A, a click on B's tab, then one click on A's tab
# shows A's design ("Start page left by the design's tab"); the selected
# design's tab still leaves the page, and designs that show their design
# switch without leaving any page.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-document-tab-home-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-document-tab-home.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/panel-message-top.json" --save "$work/part.mitcad" || exit 1
export MITCAD_TEST_WORK=$work
unset MITCAD_SESSION_LOG MITCAD_DEBUG_LOG
ui_start_display

# run_layout <chrome>: the script, the app started on the cube in that
# layout with a session log folder of its own.
run_layout() {
  export MITCAD_TEST_INPUT=$here/ui-scripts/document-tab-home.mitcad-ui
  export MITCAD_DEBUG_LOG_DIR=$work/logs-$1
  ui_start_app --ui=qt --no-mcp --chrome="$1" --open "$work/part.mitcad"
  for _ in $(seq 1 600); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the driver timed out ($1)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "MitCad failed ($1)"; exit 1; }
  UI_RUNNER=""
  grep -q '^TestDriver: FAIL' "$UI_LOG" && { cat "$UI_LOG" >&2; ui_fail "a failed driver step ($1)"; exit 1; }
  ui_expect_log 'TestDriver: done' "the steps ran to their end ($1)"
  [ "$(grep -c "^Start page left by the design's tab$" "$UI_LOG")" -eq 2 ] ||
    ui_fail "the design's tab left the Start page twice, once from the other design ($1)"
  echo "ok   one click on the design's tab showed its design ($1)"
}

if ui_layout_part docked; then
  run_layout docked
fi
run_layout floating
ui_finish 'UI design tab back from Home'

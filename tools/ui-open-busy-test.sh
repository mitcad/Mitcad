#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/WaitCursor.cpp app/framework/WaitCursor.hpp app/MainWindowJobs.cpp
# check-all sources: app/MainWindow.cpp app/WindowManager.cpp app/files/MainWindowFiles.cpp
# check-all sources: app/framework/TestDriverModel.cpp tools/ui-scripts/open-busy.mitcad-ui
# An open is busy from the file chosen until the design is shown
# (mitcad#5211, MitCad Cloud report 2013: the window froze without a busy
# sign while a design was shown after its job), by the driver script
# tools/ui-scripts/open-busy.mitcad-ui: an open cancelled in its progress
# dialog, one of a file that is no design, one to the end. Afterwards, in
# the log: each open's "Wait cursor on: open <file> (depth 1)" comes before
# its job, the progress dialog's arrow ("yields to a dialog", "back after a
# dialog") within it, and its "Wait cursor off" after the cancel, before
# the failure is said, and after the design was shown ("Open <file>:
# <times>", written once the scene and the Browser are refreshed).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-open-busy-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"

CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}

mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-open-busy.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT

cli() {
  "$CLI" "$@" >> "$work/cli.log" 2>&1 || { cat "$work/cli.log"; ui_fail "mitcad-cli $*"; }
}

# in_order description text...: each text is in the log, its first line
# after the line found for the text before it.
in_order() {
  local description=$1 at=0 text found
  shift
  for text in "$@"; do
    found=$(tail -n +$((at + 1)) "$UI_LOG" | grep -nF -m1 -- "$text" | cut -d: -f1)
    [ -n "$found" ] || ui_fail "$description: '$text' not in the log after the line before"
    at=$((at + found))
  done
  echo "ok   $description"
}

echo "--- plate.mitcad, gear.mitcad and broken.mitcad"
printf '%s\n' '[{"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],' \
  '  "length": 10, "width": 20, "height": 5, "operation": "new_body"}}]' > "$work/block.json"
cli run "$work/block.json" --save "$work/plate.mitcad"
cli run "$work/block.json" --save "$work/gear.mitcad"
printf '{"format": "mitcad", "version": 1,' > "$work/broken.mitcad"
echo "ok   the designs are made"

# Each open's job takes over a second: its progress dialog shows.
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100 MITCAD_TEST_RECOMPUTE_DELAY_MS=1500
export MITCAD_TEST_INPUT=$here/ui-scripts/open-busy.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --no-native-dialogs
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "the driver timed out"
wait "$UI_RUNNER" || { tail -n 60 "$UI_LOG" >&2; ui_fail "the driver failed"; }
UI_RUNNER=""
ui_expect_log 'TestDriver: done' "the steps"

echo "--- The order of each open's lines"
in_order "the cancelled open busy from its start to its cancel" \
  "Wait cursor on: open gear.mitcad (depth 1)" "Computing gear.mitcad started" \
  "Wait cursor yields to a dialog: " "Wait cursor back after a dialog (depth 1)" "Opening gear.mitcad cancelled" \
  "Wait cursor off: open gear.mitcad (depth 1)"
in_order "the failed open's cursor off before its failure is said" \
  "Wait cursor on: open broken.mitcad (depth 1)" "Wait cursor off: open broken.mitcad (depth 1)" \
  "Could not open "
in_order "the open busy until the design is shown" \
  "Wait cursor on: open plate.mitcad (depth 1)" "Computing plate.mitcad started" \
  "Wait cursor yields to a dialog: " "Wait cursor back after a dialog (depth 1)" \
  "Open plate.mitcad: " "Opened $work/plate.mitcad" \
  "Wait cursor off: open plate.mitcad (depth 1)"
grep -q "^Wait cursor left on after" "$UI_LOG" && ui_fail "$(grep "^Wait cursor left on after" "$UI_LOG" | head -1)"
echo "ok   no wait cursor left on"

ui_finish "UI open busy test"

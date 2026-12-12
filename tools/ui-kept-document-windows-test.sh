#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/DocumentFrame.cpp app/DocumentFrame.hpp app/framework/DisplayPlatform.cpp
# check-all sources: app/framework/DisplayPlatform.hpp
# check-all sources: app/framework/EndRoutines.hpp app/main.cpp tools/cli
# Document windows kept for reuse (mitcad#4344, GitHub mitcad/Mitcad#1509):
# on native Wayland with NVIDIA's EGL, destroying an emptied document
# window's EGL window crashed in the driver, so there an emptied frame is
# kept hidden and used again for the next window, and the run ends without
# destroying it. MITCAD_TEST_KEEP_DOCUMENT_WINDOWS=1 keeps them here, on
# Xvfb, through the same paths:
#   - a design moved to a new window and dropped back on the first window's
#     only tab (it goes in front of it): its emptied window is kept, not
#     deleted;
#   - Move to New Window again: the kept window is used again;
#   - that design closed from its tab: its emptied window is kept again;
#   - Quit: the first window is kept too, and the process ends normally
#     (status 0, the session log's clean end) without destroying them.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-kept-document-windows-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-kept-document-windows.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_KEEP_DOCUMENT_WINDOWS=1

# Two synthetic designs of 6000 and 120 mm3.
fixture() {
  local name=$1 length=$2 width=$3 height=$4
  printf '[{"cmd": "add_feature", "def": {"type": "box", "plane": {"type": "origin", "plane": "xy"}, "corner": [0, 0], "length": %s, "width": %s, "height": %s, "operation": "new_body"}}]\n' \
    "$length" "$width" "$height" > "$work/$name.json"
  "$cli" run "$work/$name.json" --save "$work/$name.mitcad" > "$work/cli-$name.log" 2>&1 ||
    { cat "$work/cli-$name.log"; ui_fail "mitcad-cli $name"; exit 1; }
}

# expect_line regex description: a line of the ended app's log.
expect_line() {
  if grep -Eq -- "$1" "$UI_LOG"; then echo "ok   $2"; else ui_fail "$2: '$1' not in the log"; fi
}

fixture first 10 20 30
fixture second 4 5 6
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$work/kept.mitcad-ui
printf '%s\n' \
  "wait-idle" "capture-document-window first" "expect-model-bodies 1 6000" \
  "open-file '$work/second.mitcad'" "wait-idle" "capture-document-window second" \
  "expect-model-bodies 1 120" "expect-document-frame-tabs 2" \
  "mark" "document-tab-context 1" "popup 'Move to New Window'" "focus-document-window second" \
  "expect-document-frame-tabs 1" "expect-no-log '^Document frame: a kept window used again'" \
  "mark" "document-tab-drop second first 0" \
  "expect-log '^Document frame: kept hidden for reuse \\(1 kept\\)$'" \
  "focus-document-window second" "expect-document-frame-order second first" \
  "mark" "document-tab-context 0" "popup 'Move to New Window'" \
  "expect-log '^Document frame: a kept window used again \\(0 kept\\)$'" \
  "focus-document-window second" "expect-document-frame-tabs 1" "expect-model-bodies 1 120" \
  "mark" "document-tab-click 0 middle" "expect-document-window-gone second" \
  "expect-log '^Document frame: kept hidden for reuse \\(1 kept\\)$'" \
  "focus-document-window first" "expect-document-frame-tabs 1" "expect-model-bodies 1 6000" \
  "quit" "" > "$MITCAD_TEST_INPUT"

ui_start_display
ui_start_app --ui=qt --no-mcp --no-recovery --chrome=floating --open "$work/first.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the kept windows' driver timed out"; cat "$UI_LOG"; exit 1; }
wait "$UI_RUNNER"
status=$?
UI_RUNNER=""
if grep -Eq '^TestDriver: FAIL([[:space:]]|$)' "$UI_LOG"; then
  grep -E '^TestDriver: FAIL' "$UI_LOG"
  ui_fail "a kept document window step failed"
fi
[ "$status" = 0 ] || ui_fail "the app ended with $status, not 0"
expect_line '^TestDriver: quit' "the scenario completed"
expect_line '^Display platform: .*; emptied document windows are kept for reuse$' \
  "the Display platform line says the windows are kept"
expect_line '^Document frame: kept hidden for reuse \(2 kept, the run ends\)$' \
  "Quit kept the first window too, not destroyed"
if grep -Eq '^Program received signal|MitCad crashed' "$UI_LOG"; then
  ui_fail "the app crashed at the end"
else
  echo "ok   the run ended without a crash"
fi
ui_finish 'UI kept document windows'

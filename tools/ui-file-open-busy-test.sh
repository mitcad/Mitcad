#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/FileOpenFilter.cpp app/files/FileOpenFilter.hpp app/framework/DeliveryWait.cpp
# check-all sources: app/framework/BusyTurns.cpp app/framework/OpenSteps.hpp app/framework/ModelBusyDrop.hpp
# check-all sources: app/WindowManager.cpp app/cloud/CloudLinks.cpp app/main.cpp app/framework/TestDriver.cpp
# check-all sources: tools/ui-scripts/file-open-busy.mitcad-ui
# A file and a link the system sends while a design opens wait for it
# (mitcad#6763, GitHub mitcad/Mitcad#1943: MitCad ended), by the driver
# script tools/ui-scripts/file-open-busy.mitcad-ui. Only macOS sends such
# requests; the driver sends the same event here, so that the way from it to
# the open window is checked on Linux too. Afterwards, in the log: the second
# file came before the first design was open, and the designs and the link
# opened in the order they came.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-file-open-busy-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"

CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}

mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-file-open-busy.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT

# box name length width height: a design of one box.
box() {
  printf '[{"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
    "length": %s, "width": %s, "height": %s, "operation": "new_body"}}]\n' "$2" "$3" "$4" > "$work/$1.json"
  "$CLI" run "$work/$1.json" --save "$work/$1.mitcad" >> "$work/cli.log" 2>&1 ||
    { cat "$work/cli.log"; ui_fail "mitcad-cli run $1.json"; }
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

echo "--- first.mitcad and second.mitcad"
box first 10 20 30
box second 4 5 6
echo "ok   the designs are made"

export MITCAD_TEST_WORK=$work MITCAD_BUSY_TURN_MS=0
export MITCAD_TEST_INPUT=$here/ui-scripts/file-open-busy.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --no-native-dialogs
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "the driver timed out"
wait "$UI_RUNNER" || { tail -n 60 "$UI_LOG" >&2; ui_fail "the driver failed"; }
UI_RUNNER=""
ui_expect_log 'TestDriver: done' "the steps"

echo "--- The order of the opens"
in_order "the second file and the link wait for the first design, then open in their order" \
  "File open event: $work/first.mitcad" "File open event: $work/second.mitcad" "File open event waits: " \
  "Opened $work/first.mitcad" "Opened $work/second.mitcad" "Cloud link from system: "

ui_finish "UI file open busy test"

#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/CommandSession.cpp app/framework/DocumentSession.cpp app/framework/EndingStep.hpp
# check-all sources: app/MainWindow.cpp app/DocumentFrame.cpp app/ViewerVisibility.cpp app/WindowManager.cpp
# check-all sources: app/commands/SheetCommands.cpp app/commands/InspectCommands.cpp tools/cli
# check-all sources: app/framework/TestDriver.cpp app/framework/TestDriverDocuments.cpp app/framework/TestDriverModel.cpp
# check-all sources: tools/ui-scripts/command-tab-sync.mitcad-ui tools/ui-scripts/command-tab-sync-sheet.json
# check-all sources: tools/ui-scripts/command-tab-sync-post.json
# Commands that start or end while something fails or still computes, beside a
# second design's tab (mitcad#8175, GitHub mitcad/Mitcad#2182), by the shared
# driver script tools/ui-scripts/command-tab-sync.mitcad-ui on two designs
# that mitcad-cli makes; Floating, then Docked. The sheet, modified but never
# saved, stays on disk as it was; the post has what Ctrl+S saved.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-command-tab-sync-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-command-tab-sync.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/command-tab-sync.mitcad-ui
ui_start_display

for chrome in floating docked; do
  ui_layout_pass "$chrome" || continue
  echo "--- $chrome"
  for name in sheet post; do
    "$cli" run "$here/ui-scripts/command-tab-sync-$name.json" --save "$work/$name.mitcad" > "$work/cli.log" 2>&1 ||
      { cat "$work/cli.log"; ui_fail "mitcad-cli: $name.mitcad"; exit 1; }
    cp "$work/$name.mitcad" "$work/$name.before"
  done
  ui_start_app --ui=qt --no-mcp --no-native-dialogs --chrome="$chrome" --open "$work/sheet.mitcad"
  for _ in $(seq 1 600); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$chrome: the driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$chrome: the driver failed"; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$chrome: every command ended, every sign of the design agreed"
  cmp -s "$work/sheet.mitcad" "$work/sheet.before" || ui_fail "$chrome: the sheet, never saved, changed on disk"
  cmp -s "$work/post.mitcad" "$work/post.before" && ui_fail "$chrome: Ctrl+S did not write the post"
done
ui_finish 'UI commands that end beside another design'

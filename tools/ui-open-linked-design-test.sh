#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/MainWindowLinks.cpp app/files/LinkedSource.cpp app/files/MainWindowLocks.cpp app/WindowManager.cpp
# check-all sources: app/MainWindow.cpp app/MainWindowSelection.cpp app/browser/BrowserController.cpp app/resources/layout/default.json
# check-all sources: app/framework/ShortcutDialog.cpp app/framework/CommandSearch.cpp app/framework/TestDriverPicks.cpp tools/cli
# check-all sources: tools/ui-scripts/open-linked-design.mitcad-ui tools/ui-scripts/open-linked-design-holder.json
# check-all sources: app/framework/TestDriver.cpp app/framework/ShortcutShown.hpp
# check-all sources: tools/ui-scripts/linked-design-part.json tools/ui-scripts/linked-subassembly-edit-sub.json
# Open Linked Design as a command (mitcad#6574): without a key in Keyboard
# Shortcuts, bound to F7 there; F7 and the command search open the linked
# design of the component selected in the Browser, of a body of it picked in
# the view and of a component inside a design linked with its components,
# each in a tab of its own; with nothing linked selected the status line
# says what to select and nothing opens. With two designs in tabs, F7 after
# focus-widget is the shown design's, whichever it is (mitcad#6770)
# (tools/ui-scripts/open-linked-design.mitcad-ui).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-open-linked-design-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# The designs and the log, written again by each run.
work=$root/build/ui-open-linked-design
mkdir -p "$work"
# Without the design locks of a run stopped while its designs were open (mitcad#6030).
ui_clear_design_locks "$work"
trap 'ui_cleanup' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/open-linked-design.mitcad-ui
"$cli" run "$here/ui-scripts/linked-design-part.json" --save "$work/part.mitcad" || exit 1
"$cli" run "$here/ui-scripts/linked-subassembly-edit-sub.json" --save "$work/sub.mitcad" || exit 1
# The holder made in their folder: the links are part.mitcad and sub.mitcad.
(cd "$work" && "$cli" run "$here/ui-scripts/open-linked-design-holder.json" --save "$work/holder.mitcad") || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --no-recovery --open "$work/holder.mitcad"
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'open linked design driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: quit' 'the key and the command search open the linked design of the selection'
ui_finish 'UI open linked design'

#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/MessageLog.cpp app/framework/MessageBand.cpp app/framework/FloatingLayout.cpp
# check-all sources: app/MainWindow.cpp app/print/ImportDetailsDialog.cpp app/framework/TestDriverWidgets.cpp
# check-all sources: app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/message-band-dismiss.mitcad-ui tools/ui-scripts/sketch-drag-join.json
# The message band's stub dismissed with its own × and the message
# history's scroll bar inside its panel (mitcad#5787), through the real UI
# in the Floating layout, with synthetic messages on a design that
# mitcad-cli makes (tools/ui-scripts/sketch-drag-join.json): a warning with
# details fades into its stub; its × frees the band's row; View › Message
# History still opens the warning's details; a later warning shows again;
# with the history overflowing, opened from the stub and from the View menu,
# in the default and in a shorter window, its scroll bar is whole within
# the panel and its handle drags the list to its end. The steps are
# tools/ui-scripts/message-band-dismiss.mitcad-ui (the macOS twin:
# tools/ui-macos-message-band-dismiss-test.sh).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-message-band-dismiss-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-message-band-dismiss.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/message-band-dismiss.mitcad-ui
"$cli" run "$here/ui-scripts/sketch-drag-join.json" --save "$work/dismiss.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --chrome=floating --open "$work/dismiss.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'message band dismiss driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Message band stub: warning Synthetic send: 2 warnings. (faded)' 'the warning with details faded into its stub'
ui_expect_log 'Message band stub dismissed: warning Synthetic send: 2 warnings.' 'the stub'"'"'s x dismissed it'
ui_expect_log 'Test details: Second synthetic warning' 'the history still opens the dismissed warning'"'"'s details'
ui_expect_log 'Message band full: warning A later synthetic warning' 'a later warning shows in full again'
ui_expect_log 'Message history scroll bar: inside the panel, ' 'the history'"'"'s scroll bar is inside its panel'
ui_expect_log 'TestDriver: done' 'dismissed stub, details kept, scroll bar inside and dragged to the end'
ui_finish 'UI message band dismiss and history scroll bar'

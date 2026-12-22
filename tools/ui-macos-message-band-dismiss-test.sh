#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/MessageLog.cpp app/framework/MessageBand.cpp app/framework/TestDriverWidgets.cpp
# check-all sources: tools/cli tools/ui-scripts/message-band-dismiss.mitcad-ui tools/ui-scripts/sketch-drag-join.json
# The message band's stub dismissed with its own × and the message
# history's scroll bar inside its panel (mitcad#5787) in the shared Qt UI
# on macOS, Floating, through the test driver
# (tools/ui-scripts/message-band-dismiss.mitcad-ui, the same script as the
# Linux test's): a warning with details fades into its stub, its × frees
# the band's row, View › Message History still opens the details, a later
# warning shows again; with the history overflowing, opened from the stub
# and from the View menu, in the default and a 1000 x 520 window, its
# vertical scroll bar is whole within the panel (macOS's own scroll bars)
# and its handle drags the list to its end.
# Usage: tools/ui-macos-message-band-dismiss-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-message-band-dismiss}"
UI_TIMEOUT=240
mkdir -p "$UI_OUT/files"
design=$UI_OUT/files/message-band-dismiss.mitcad
"$2" run "$here/ui-scripts/sketch-drag-join.json" --save "$design" > "$UI_OUT/setup.log" 2>&1 || {
  cat "$UI_OUT/setup.log" >&2
  exit 1
}
MITCAD_TEST_WORK=$UI_OUT/files MITCAD_TEST_STEP_MS=100 \
  MITCAD_TEST_INPUT=$here/ui-scripts/message-band-dismiss.mitcad-ui \
  ui_run_app message-band-dismiss --ui=qt --no-recovery --no-mcp --chrome=floating --open "$design"
ui_expect_log '^Message band stub dismissed: warning Synthetic send: 2 warnings[.]$' "the stub's × dismissed it"
ui_expect_log '^Test details: Second synthetic warning$' "the history still opens the dismissed warning's details"
ui_expect_log '^Message band full: warning A later synthetic warning$' 'a later warning shows in full again'
ui_expect_log '^Message history scroll bar: inside the panel, ' "the history's scroll bar is inside its panel"
ui_expect_no_log 'Message history scroll bar: outside the panel' 'no scroll bar outside the panel'
ui_expect_log 'TestDriver: done' 'dismissed stub, details kept, scroll bar inside and dragged to the end'
ui_expect_no_log 'TestDriver: FAIL' 'no failed driver assertion'
[ "$UI_FAILURES" = 0 ] || exit 1

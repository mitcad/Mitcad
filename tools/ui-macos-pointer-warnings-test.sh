#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/PointerNotice.cpp app/MainWindowPointerNotice.cpp app/framework/MessageBand.cpp
# check-all sources: app/browser/BrowserController.cpp tools/cli tools/ui-scripts/pointer-warnings.mitcad-ui
# Warnings at the pointer (mitcad#4510, GitHub mitcad/Mitcad#1576) on
# macOS, through the test driver (tools/ui-scripts/pointer-warnings.mitcad-ui,
# the same script as the Linux and Windows tests'), in the Floating and the
# Docked layout: off, Rename from a timeline item (Fillet's panel open) and a
# Browser row (a sketch open) is refused in
# the band only; on, Rename from the Browser row and from the timeline item
# is refused beside the pointer (Auto, then Close) and the notice closes
# after its time; Show Warning History at the click lists the refusal and a
# click elsewhere closes it.
# Usage: tools/ui-macos-pointer-warnings-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-pointer-warnings}"
UI_TIMEOUT=240
mkdir -p "$UI_OUT/files"
"$2" run "$here/ui-scripts/pointer-warnings.json" --save "$UI_OUT/files/pointer-warnings.mitcad" \
  > "$UI_OUT/setup.log" 2>&1 || {
  cat "$UI_OUT/setup.log" >&2
  exit 1
}
for chrome in floating docked; do
  MITCAD_TEST_WORK=$UI_OUT/files MITCAD_TEST_STEP_MS=70 \
    MITCAD_TEST_INPUT=$here/ui-scripts/pointer-warnings.mitcad-ui \
    ui_run_app "pointer-warnings-$chrome" --ui=qt --no-recovery --no-mcp --chrome="$chrome" \
    --open "$UI_OUT/files/pointer-warnings.mitcad"
  ui_expect_log 'Status error: Finish the command or the sketch first.' "$chrome: Rename refused while the sketch is open"
  ui_expect_log 'Browser slow click rename of Root/Bodies/Body1 refused: Finish the command or the sketch first.' \
    "$chrome: the slow second click refused while the sketch is open (mitcad#5426)"
  ui_expect_log 'Pointer notice: closed' "$chrome: the notice beside the pointer closed after its time"
  ui_expect_log 'Warning history row 1: error Finish the command or the sketch first.' \
    "$chrome: the warning history lists the refusal first"
  ui_expect_log 'Warning history: closed' "$chrome: a click elsewhere closed the warning history"
  ui_expect_log 'TestDriver: done' "$chrome: warnings at the pointer"
  ui_expect_no_log '^TestDriver: FAIL' "$chrome: no failed driver assertion"
done
[ "$UI_FAILURES" = 0 ] || exit 1

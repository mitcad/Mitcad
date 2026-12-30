#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/BrowserController.cpp app/MainWindowContextMenu.cpp app/MainWindowVisibility.cpp tools/cli
# Hiding a mount frame from the view (mitcad#7679) on macOS in Qt, as
# tools/ui-hide-mount-frame-test.sh on Linux: the shared input script
# tools/ui-scripts/hide-mount-frame.mitcad-ui on the design
# tools/ui-scripts/hide-mount-frame.json makes: V and Hide > Hide Joint
# Origin hide the frame clicked, Hide > Hide Origins of Part and, with both
# selected, Hide > Hide 2 Joint Origins (mitcad#7808) both frames of the
# component, each one undo step.
# Usage: tools/ui-macos-hide-mount-frame-test.sh <app> <mitcad-cli> <output>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-hide-mount-frame-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=120
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/hide-mount-frame.json" --save "$MITCAD_TEST_WORK/frames.mitcad" || exit 1
MITCAD_TEST_INPUT=$here/ui-scripts/hide-mount-frame.mitcad-ui \
  ui_run_app hide-mount-frame --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/frames.mitcad"
ui_expect_log '^Hid joint origin ' 'Hide Joint Origin hides the frame clicked'
ui_expect_log '^Undo: Hide Origins of Part$' 'Hide Origins of Part is one undo step'
ui_expect_log '^TestDriver: done' 'mount frames hidden from the view'
ui_expect_no_log 'TestDriver: FAIL' 'no failed step'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: mount frames hidden from the view'

#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/BrowserController.cpp app/MainWindow.cpp app/framework/TestDriver.cpp tools/cli
# Hide All and Show All in the Browser's root menu (mitcad#3090) on macOS
# in Qt, as tools/ui-root-show-hide-all-test.sh on Linux: the shared input
# script tools/ui-scripts/root-show-hide-all.mitcad-ui on the design
# tools/ui-scripts/root-show-hide-all.json makes: Hide All hides the top
# level but for the component shown by Show When, Show All brings it back
# with the nested items still hidden, each one undo step; sketches,
# construction and the origin untouched; Show All, Including Nested on the
# root and on the nested component's row (mitcad#7392).
# Usage: tools/ui-macos-root-show-hide-all-test.sh <app> <mitcad-cli> <output>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-root-show-hide-all-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=240
export MITCAD_TEST_WORK=$UI_OUT/files
rm -rf "$MITCAD_TEST_WORK"
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/root-show-hide-all.json" --save "$MITCAD_TEST_WORK/root.mitcad" || exit 1
MITCAD_TEST_INPUT=$here/ui-scripts/root-show-hide-all.mitcad-ui \
  ui_run_app root-show-hide-all --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/root.mitcad"
ui_expect_log '^Hide All Root: kept 1 following Show When: Right:1$' 'Hide All leaves Right:1 to its Show When'
ui_expect_log '^All Root: hidden \(3\)' 'Hide All hides the root body, Left:1 and Middle:1'
ui_expect_log '^Undo: Hide All$' 'Hide All is one undo step'
ui_expect_log '^All Root: shown \(3\)' 'Show All shows them again'
ui_expect_log '^Undo: Show All$' 'Show All is one undo step'
ui_expect_log '^All nested Root: shown \(6\)' 'Show All, Including Nested shows every level'
ui_expect_log '^All nested O1/O2: shown \(3\)' 'on Inner:1 it shows Left:1, Inner:1 and its body'
ui_expect_log '^TestDriver: done' 'root Show All and Hide All'
ui_expect_no_log 'TestDriver: FAIL' 'no failed step'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt root Show All and Hide All'

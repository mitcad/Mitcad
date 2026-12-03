#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/MainWindowFiles.cpp app/browser/BrowserController.cpp app/commands/PlasticCommands.cpp
# check-all sources: app/resources/layout/default.json tools/cli tools/ui-scripts/manage-commands.mitcad-ui
# check-all sources: app/files/MainWindowLibraries.cpp app/files/LibraryDialogs.cpp
# check-all sources: app/files/MainWindowLibraryManager.cpp app/library/LibraryManager.cpp
# check-all sources: app/cloud/MainWindowCloud.cpp app/web/MainWindowWeb.cpp
# The Manage tab's Recompute All, Units… and Plastic Rules (mitcad#1982),
# its Libraries group's dialogs (mitcad#2774, mitcad#2776) and its Share group
# (mitcad#2777) in the Qt frontend on macOS, as tools/ui-manage-commands-test.sh on
# Linux: the shared steps tools/ui-scripts/manage-commands.mitcad-ui on two
# boxes that mitcad-cli makes (tools/ui-scripts/manage-commands.json),
# each command run from its group's menu on the MANAGE tab.
# Usage: tools/ui-macos-manage-commands-test.sh <app> <mitcad-cli> <output>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-manage-commands-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=180
export MITCAD_TEST_WORK=$UI_OUT/files
# The whole layout: MitCad Cloud's entries too, available whatever this
# computer's preference says (mitcad#2988).
export MITCAD_CLOUD_AVAILABLE=1
rm -rf "$MITCAD_TEST_WORK"
mkdir -p "$MITCAD_TEST_WORK"
design=$MITCAD_TEST_WORK/boxes.mitcad
"$cli" run "$here/ui-scripts/manage-commands.json" --save "$design" > "$UI_OUT/setup.log" 2>&1 ||
  { cat "$UI_OUT/setup.log"; echo 'FAIL: mitcad-cli run manage-commands.json' >&2; exit 1; }
MITCAD_TEST_INPUT=$here/ui-scripts/manage-commands.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app manage-commands --ui=qt --no-recovery --no-mcp --no-native-dialogs --open "$design"
ui_expect_log '^Recompute All: 2 features, no undo step$' 'Recompute All from Manage › Design'
ui_expect_log '^Units dialog opened: mm' 'Units… from Manage › Design'
ui_expect_log '^Added plastic feature \(Plastic Rule\)$' 'Plastic Rules from Manage › Rules'
ui_expect_log "^TestDriver: dialog 'Components in This Design'$" 'Components in This Design… from Manage › Libraries'
ui_expect_log "^TestDriver: dialog 'Publish to Library'$" 'Publish to Library… from Manage › Libraries'
ui_expect_log "^TestDriver: dialog 'Library Manager'$" 'Library Manager… from Manage › Libraries (mitcad#2776)'
ui_expect_log '^Ribbon menu MANAGE/SHARE: Publish Design to MitCad Cloud… \| Web Viewer… \| Update Web Viewer$' \
  'Manage › Share as File › Share'
ui_expect_log '^Ribbon menu disabled MANAGE/SHARE: Publish Design to MitCad Cloud…' \
  'Publish Design to MitCad Cloud… disabled in Manage › Share while MitCad Cloud is off'
ui_expect_log '^TestDriver: done' 'the Manage tab runs Recompute All, Units…, Plastic Rules, the library dialogs and shows Share'
ui_expect_no_log 'TestDriver: FAIL' 'no failed Manage commands assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt Manage commands'

#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/F3dImport.cpp app/files/MissingFilesDialog.cpp app/files/IamMissingFiles.cpp
# check-all sources: app/files/MainWindowMissingFiles.cpp app/browser/BrowserController.cpp core/ffi/src/iam_import.rs
# check-all sources: tools/ui-scripts/iam-missing-files-locate.mitcad-ui tools/ui-scripts/iam-missing-files-dialog.mitcad-ui
# check-all sources: tools/ui-scripts/iam-missing-files-remembered.mitcad-ui
# Missing files of an .iam import (mitcad#2658) on macOS in Qt, as
# tools/ui-iam-missing-files-test.sh on Linux: the shared input scripts
# tools/ui-scripts/iam-missing-files-*.mitcad-ui on the files test_exchange
# writes (--write-iam: the test project, whose part missing.ipt is not in
# it; --write-iam-moved: that part moved and renamed out of it): --open of
# top.iam and Locate Missing File... of the empty component; File > Import
# with the Missing Files dialog's Skip, Browse..., Search Folder... and
# Import; File > Import again, the searched folder remembered. The settings
# stay between the runs.
# Usage: tools/ui-macos-iam-missing-files-test.sh <app> <test_exchange> <output>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-iam-missing-files-test.sh <app> <test_exchange> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
ui_fixture_documents
test_exchange=$2
UI_TIMEOUT=600
export MITCAD_TEST_WORK=$UI_OUT/files
rm -rf "$MITCAD_TEST_WORK"
mkdir -p "$MITCAD_TEST_WORK"
{ "$test_exchange" --write-iam "$MITCAD_TEST_WORK/iam" &&
  "$test_exchange" --write-iam-moved "$MITCAD_TEST_WORK/moved"; } > "$UI_OUT/setup.log" 2>&1 ||
  { cat "$UI_OUT/setup.log" >&2; echo 'FAIL: test_exchange: the test files' >&2; exit 1; }

MITCAD_TEST_INPUT=$here/ui-scripts/iam-missing-files-locate.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app iam-missing-files-locate --ui=qt --no-recovery --no-mcp --no-native-dialogs \
  --open "$MITCAD_TEST_WORK/iam/top.iam"
ui_expect_log '^TestDriver: done' 'the empty component of missing.ipt filled from bracket.ipt'
ui_expect_no_log 'TestDriver: FAIL' 'no failed step of Locate Missing File'
[ "$UI_FAILURES" = 0 ] || exit 1

MITCAD_TEST_INPUT=$here/ui-scripts/iam-missing-files-dialog.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app iam-missing-files-dialog --ui=qt --no-recovery --no-mcp --no-native-dialogs
ui_expect_log '^TestDriver: done' 'Skip, Browse, Search Folder and Import of the Missing Files dialog'
ui_expect_no_log 'TestDriver: FAIL' 'no failed step of the Missing Files dialog'
[ "$UI_FAILURES" = 0 ] || exit 1

MITCAD_TEST_INPUT=$here/ui-scripts/iam-missing-files-remembered.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app iam-missing-files-remembered --ui=qt --no-recovery --no-mcp --no-native-dialogs
ui_expect_log '^TestDriver: done' 'the folder searched before found the part, nothing asked'
ui_expect_no_log 'TestDriver: FAIL' 'no failed step of the remembered folder'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt missing files of an .iam import'

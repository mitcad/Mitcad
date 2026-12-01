#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/F3dImport.cpp app/files/MissingFilesDialog.cpp app/files/IamMissingFiles.cpp
# check-all sources: app/files/MainWindowMissingFiles.cpp app/browser/BrowserController.cpp app/browser/DocumentSnapshot.cpp
# check-all sources: app/view/ViewController.cpp core/ffi/src/iam_import.rs core/ffi/src/lib.rs core/ipt core/tests
# check-all sources: core/model/src/document/components.rs core/model-api/src/components.rs app/framework/TestDriver.cpp
# check-all sources: tools/ui-scripts/iam-missing-files-locate.mitcad-ui tools/ui-scripts/iam-missing-files-dialog.mitcad-ui
# check-all sources: tools/ui-scripts/iam-missing-files-remembered.mitcad-ui
# Missing files of an .iam import (mitcad#2658) through the real UI, the
# shared input scripts tools/ui-scripts/iam-missing-files-*.mitcad-ui (also
# run by tools/ui-windows-iam-missing-files-test.ps1 and
# tools/ui-macos-iam-missing-files-test.sh), on the test project of
# test_exchange --write-iam, whose part missing.ipt is not in the project,
# and that part moved and renamed out of it (--write-iam-moved):
#   1. --open of top.iam asks nothing: missing.ipt is an empty component;
#      Locate Missing File... of its Browser row fills it from the renamed
#      part;
#   2. File > Import of top.iam: the Missing Files dialog's Skip, Browse...,
#      Skip again and Search Folder..., which finds the moved part; Import
#      brings it in;
#   3. File > Import of top.iam again: the folder searched in 2 is
#      remembered and finds the part; nothing is asked.
# The settings stay between the runs (one test's settings folder).
#
# Runs headless on Xvfb (see ui-test-lib.sh); Qt's own file dialogs.
# Usage: tools/ui-iam-missing-files-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
test_exchange=${UI_TEST_EXCHANGE:-$(cd "$(dirname "$UI_APP")/.." && pwd)/core/test_exchange}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-iam-missing-files.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100

# wait_driver what: waits for the driver's run of the application to end.
wait_driver() {
  for _ in $(seq 1 2000); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$1: the driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$1: the driver failed"; exit 1; }
}

{ "$test_exchange" --write-iam "$work/iam" && "$test_exchange" --write-iam-moved "$work/moved"; } \
  > "$work/write.log" 2>&1 || { cat "$work/write.log"; ui_fail "test_exchange: the test files"; exit 1; }
ui_start_display

MITCAD_TEST_INPUT=$here/ui-scripts/iam-missing-files-locate.mitcad-ui \
  ui_start_app --ui=qt --no-mcp --no-native-dialogs --open "$work/iam/top.iam"
wait_driver 'Locate Missing File'
ui_expect_log 'TestDriver: done' 'the empty component of missing.ipt filled from bracket.ipt'
grep -E '^Locate Missing File of ' "$UI_LOG" | sed 's/^/     /'

MITCAD_TEST_INPUT=$here/ui-scripts/iam-missing-files-dialog.mitcad-ui \
  ui_start_app --ui=qt --no-mcp --no-native-dialogs
wait_driver 'the Missing Files dialog'
ui_expect_log 'TestDriver: done' 'Skip, Browse, Search Folder and Import of the Missing Files dialog'
grep -E '^Missing Files' "$UI_LOG" | sed 's/^/     /'

MITCAD_TEST_INPUT=$here/ui-scripts/iam-missing-files-remembered.mitcad-ui \
  ui_start_app --ui=qt --no-mcp --no-native-dialogs
wait_driver 'the remembered folder'
ui_expect_log 'TestDriver: done' 'the folder searched before found the part, nothing asked'
ui_finish 'UI missing files of an .iam import'

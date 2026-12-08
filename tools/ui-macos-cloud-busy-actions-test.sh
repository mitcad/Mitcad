#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Cloud command availability refresh during a model job (mitcad#3640).
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
ui_init "$1" "$2"
MITCAD_TEST_INPUT=$here/ui-scripts/cloud-busy-actions.mitcad-ui \
  MITCAD_TEST_CLOUD_ENABLED=0 MITCAD_TEST_KEYCHAIN=off \
  ui_run_app cloud-busy-actions --ui=qt --no-recovery --no-mcp --no-native-dialogs
ui_expect_log '^TestDriver: done' 'Cloud signals deferred command availability refresh'
ui_expect_no_log 'TestDriver: FAIL' 'no failed driver assertion'
[ "$UI_FAILURES" = 0 ]

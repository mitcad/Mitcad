#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindow.cpp app/MainWindow.hpp app/cloud/MainWindowCloud.cpp
# check-all sources: app/framework/TestDriverModel.cpp tools/ui-scripts/cloud-busy-actions.mitcad-ui
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
trap ui_cleanup EXIT
export MITCAD_TEST_INPUT=$here/ui-scripts/cloud-busy-actions.mitcad-ui
export MITCAD_TEST_CLOUD_ENABLED=0 MITCAD_TEST_KEYCHAIN=off
ui_start_display
ui_start_app --ui=qt --no-recovery --no-mcp --no-native-dialogs
for _ in $(seq 1 300); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'Cloud command refresh driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' 'Cloud signals deferred command availability refresh'
ui_finish 'Cloud command availability refresh during a model job'

#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cloud app/view/ViewController.cpp app/view/PreferencesTransfer.cpp app/framework/SettingsTransfer.cpp core/cloud core/ffi/src/cloud.rs tools/cli/cloud.cpp
# Settings sync (mitcad#1959) on macOS: the shared steps
# tools/ui-scripts/settings-sync.mitcad-ui against the stand-in for the
# service that mitcad-cli serves (cloud test-server --scenario sync), as
# tools/ui-settings-sync-test.sh on Linux; Preferences is the Settings
# window here, which closes and opens again when a profile is taken.
#
# Usage: tools/ui-macos-settings-sync-test.sh <app> <cli> <output>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-settings-sync-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=90
export MITCAD_TEST_PREFERENCES_DONE=ctrl+w
work=$UI_OUT/files
mkdir -p "$work/shots"
address=$work/address-$$
server=""
trap '[ -n "$server" ] && kill "$server" 2> /dev/null; ui_cleanup' EXIT
"$cli" cloud test-server --address-file "$address" --scenario sync > "$work/server.log" 2>&1 &
server=$!
for _ in $(seq 1 100); do
  [ -s "$address" ] && break
  sleep 0.1
done
[ -s "$address" ] || { cat "$work/server.log"; echo 'FAIL: the stand-in service did not start' >&2; exit 1; }
MITCAD_CLOUD_SERVICE=$(cat "$address") MITCAD_TEST_KEYCHAIN=off MITCAD_TEST_CLOUD_ENABLED=1 \
  MITCAD_TEST_CLOUD_BROWSER="curl -s -L -o /dev/null" MITCAD_CLOUD_SHOTS=$work/shots \
  MITCAD_TEST_INPUT=$here/ui-scripts/settings-sync.mitcad-ui MITCAD_TEST_STEP_MS=50 \
  ui_run_app settings-sync --ui=qt --no-recovery --no-mcp --no-native-dialogs
ui_expect_log '^TestDriver: done' 'the settings sync steps'
ui_expect_no_log 'TestDriver: FAIL' 'no failed settings sync step'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt settings sync'

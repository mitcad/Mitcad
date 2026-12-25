#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cloud app/view/ViewController.cpp app/view/PreferencesTransfer.cpp app/framework/SettingsTransfer.cpp core/cloud core/ffi/src/cloud.rs tools/cli/cloud.cpp
# Settings sync (mitcad#1959) on Xvfb against the stand-in for the service
# that mitcad-cli serves (cloud test-server --scenario sync): the shared
# steps tools/ui-scripts/settings-sync.mitcad-ui (also run on Windows and
# macOS), then what the stand-in holds: no window place, recent file,
# folder or key of this computer in any profile. A second start, with
# settings and data folders of its own and --scenario sync-second, is a
# computer that takes an existing profile (settings-sync-second.mitcad-ui,
# mitcad#6355; also run on Windows).
#
# Every step's screenshot (the journey reviewer's pictures) is kept in
# settings-sync-shots of MITCAD_UI_LOG_DIR when check-all gives one, or in
# UI_CLOUD_SHOTS=<folder>.
# Usage: tools/ui-settings-sync-test.sh

source "$(dirname "$0")/ui-test-lib.sh"
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
command -v curl > /dev/null || { echo "curl is required (apt-get install curl)" >&2; exit 2; }
# In the test's own data folder, which ui_cleanup takes away.
WORK=$UI_DATA/settings-sync-test
SHOTS=${UI_CLOUD_SHOTS:-${MITCAD_UI_LOG_DIR:-$WORK}/settings-sync-shots}
mkdir -p "$WORK" "$SHOTS"
SERVER=""
stop_server() {
  [ -n "$SERVER" ] && kill "$SERVER" 2> /dev/null
  [ -n "$SERVER" ] && wait "$SERVER" 2> /dev/null
  SERVER=""
}
trap 'stop_server; ui_cleanup' EXIT

# start_server SCENARIO: the stand-in, its address in SERVICE and for the app.
start_server() {
  local address=$WORK/address-$1
  "$CLI" cloud test-server --address-file "$address" --scenario "$1" > "$WORK/server-$1.log" 2>&1 &
  SERVER=$!
  for _ in $(seq 1 100); do
    [ -s "$address" ] && break
    sleep 0.1
  done
  [ -s "$address" ] || { cat "$WORK/server-$1.log"; ui_fail "the stand-in service did not start"; }
  SERVICE=$(cat "$address")
  export MITCAD_CLOUD_SERVICE=$SERVICE
}
# run_steps SCRIPT NAME: the application with the script, to its end.
run_steps() {
  MITCAD_TEST_INPUT=$here/ui-scripts/$1 MITCAD_TEST_STEP_MS=50 ui_start_app --ui=qt --no-mcp
  for _ in $(seq 1 450); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "$2 timed out"
  wait "$UI_RUNNER" || { tail -40 "$UI_LOG" >&2; ui_fail "$2 failed"; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$2"
}
start_server sync
export MITCAD_TEST_CLOUD_ENABLED=1
export MITCAD_TEST_KEYCHAIN=off
export MITCAD_TEST_CLOUD_BROWSER="curl -s -L -o /dev/null"
export MITCAD_CLOUD_SHOTS=$SHOTS
export MITCAD_TEST_PREFERENCES_DONE=Escape

ui_start_display
run_steps settings-sync.mitcad-ui 'the settings sync steps'

curl -s -X POST "$SERVICE/fake/sync" > "$WORK/profiles.json"
grep -q '"name":"Desktop"' "$WORK/profiles.json" || ui_fail 'the stand-in has no profile Desktop'
grep -qE '"(mainWindow|dockState|recentFiles|start/recent|fileDialogs|textures/folders|mcp/folders|chat|live|remote|cloud|render|cache|updates|Installation)[/"]' \
  "$WORK/profiles.json" && ui_fail 'a setting of this computer alone is in a profile'
echo "ok   no setting of this computer alone in a profile"
grep -qE 'refresh_token|access_token|Bearer ' "$UI_LOG" && ui_fail 'a token is in the log'
echo "ok   no token in the log"
ui_guard_check 'the settings sync steps'
stop_server

# Another computer: no stored setting (in the default layout, as the Docked
# one of the tests stores its toolbar labels), the profile's values taken.
start_server sync-second
mkdir -p "$UI_CONFIG/second" "$UI_DATA/second" "$UI_CACHE/second"
export XDG_CONFIG_HOME=$UI_CONFIG/second XDG_DATA_HOME=$UI_DATA/second XDG_CACHE_HOME=$UI_CACHE/second
UI_DEFAULT_CHROME=1 run_steps settings-sync-second.mitcad-ui 'the steps of a computer that takes a profile'
curl -s -X POST "$SERVICE/fake/sync" > "$WORK/profiles-second.json"
grep -qE '"autosave/minutes":10[,}]' "$WORK/profiles-second.json" || ui_fail 'the profile lost its autosave interval'
echo "ok   the profile keeps its values"
ui_finish "UI settings sync"

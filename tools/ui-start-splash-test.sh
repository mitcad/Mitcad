#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/main.cpp app/framework/StartupSplash.cpp app/framework/StartupTimes.cpp
# check-all sources: app/cloud/StartupHandover.cpp app/view/ViewController.cpp app/framework/AppSettings.cpp
# check-all sources: tools/ui-scripts/start-splash.mitcad-ui tools/ui-scripts/start-splash-off.mitcad-ui
# A slow start (mitcad#8097, GitHub mitcad/Mitcad#2110), as reported: MitCad is
# started again because nothing shows yet.
#   1. The first start of a fresh profile shows the splash screen before its
#      window is built. While its UI thread stands still
#      (MITCAD_TEST_START_HOLD), a second plain start hands over and ends with
#      0. The splash goes with the first window, the session log has the
#      start-up line, and Show splash screen at startup is turned off.
#   2. A start with a file, the previous one slow: no splash, as it is off;
#      the checkbox is off and is turned on again.
#   3. A start whose file is missing, the splash on again: shown, and gone
#      when the start ends with 2, before any window.
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-start-splash-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-start-splash.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/start-page.json" --save "$work/part.mitcad" || exit 1
unset MITCAD_SESSION_LOG MITCAD_DEBUG_LOG
export MITCAD_DEBUG_LOG_DIR=$work/logs
export MITCAD_TEST_SPLASH=1
ui_start_display

run_script() {
  local name=$1 script=$2
  shift 2
  export MITCAD_TEST_INPUT=$here/ui-scripts/$script
  ui_start_app --ui=qt --no-mcp "$@"
  for _ in $(seq 1 300); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$name: the driver failed"; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$name: the steps"
}

# The second start, as soon as the first one stands still.
second_start() {
  for _ in $(seq 1 300); do
    grep -q 'Start: held for a later start' "$UI_LOG" 2> /dev/null && break
    sleep 0.1
  done
  xdotool search --onlyvisible --name '^MitCad$' > "$work/splash" 2> /dev/null
  timeout 60 env -u MITCAD_TEST_INPUT -u MITCAD_TEST_START_HOLD -u MITCAD_TEST_STEP_MS "$UI_APP" \
    > "$work/second.log" 2>&1
  echo $? > "$work/second.status"
}

second_start &
second=$!
export MITCAD_TEST_START_HOLD=1
run_script 'the first start' start-splash.mitcad-ui
unset MITCAD_TEST_START_HOLD
wait "$second"
[ -s "$work/splash" ] || ui_fail 'no splash screen on the display while the window was built'
echo "ok   the splash screen was on the display while the window was built"
if [ "$(cat "$work/second.status")" != 0 ] ||
  ! grep -q 'Start: handed over to the MitCad that is starting' "$work/second.log"; then
  cat "$work/second.log"
  ui_fail 'the second start did not hand over and end with 0'
fi
echo "ok   the second start handed over and ended with 0"
shown=$(grep -n 'Splash screen: shown' "$UI_LOG" | head -1 | cut -d: -f1)
built=$(grep -n 'Document window created' "$UI_LOG" | head -1 | cut -d: -f1)
[ -n "$shown" ] && [ -n "$built" ] && [ "$shown" -lt "$built" ] ||
  ui_fail 'the splash screen did not come before the window'
echo "ok   the splash screen came before the window"
grep -qE 'Start-up: first window after [0-9]+ ms: before QApplication [0-9]+ ms, QApplication [0-9]+ ms, .*settings and style [0-9]+ ms, .*window [0-9]+ ms, launch file [0-9]+ ms, .*present [0-9]+ ms$' \
  "$work"/logs/session-*.log || ui_fail 'the session log has no start-up line with its parts'
echo "ok   the session log has the start-up line with its parts"

run_script 'a start with the splash off' start-splash-off.mitcad-ui --open "$work/part.mitcad"

timeout 60 env -u MITCAD_TEST_INPUT -u MITCAD_TEST_STEP_MS "$UI_APP" --open "$work/missing.mitcad" \
  > "$work/missing.log" 2>&1
status=$?
if [ "$status" != 2 ] || ! grep -q 'Splash screen: shown' "$work/missing.log" ||
  ! grep -q 'Splash screen: closed' "$work/missing.log"; then
  cat "$work/missing.log"
  ui_fail "a start with a missing file: status $status, not 2 with the splash shown and closed"
fi
echo "ok   a start that ends early shows the splash and closes it"
ui_finish 'UI splash screen and a second start while MitCad starts'

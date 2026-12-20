#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/view/Snapshot.cpp app/MainWindow.cpp
# check-all sources: app/files/MainWindowAutosave.cpp app/files/Autosave.cpp app/framework/HangWatchdog.cpp
# check-all sources: app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/gl-failure.json tools/ui-scripts/gl-reset-lost.mitcad-ui
# A graphics driver reset the 3D view cannot recover from (mitcad#5587):
# MITCAD_TEST_GL_RESET=lost-<n>, set by the shared input script
# (tools/ui-scripts/gl-reset-lost.mitcad-ui, also run by
# tools/ui-windows-gl-reset-lost-test.ps1) with the test driver's set-env,
# makes the view's next frame find a reset whose OCCT context cannot be made
# current. The recovery copy is written at once, the save-and-restart
# message comes once, the view is hidden and never touches its context
# again, MitCad answers (the hang watchdog at 15 s logs no hang), Save and
# Save As write the design, and the app quits with status 0 without a crash
# report.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-gl-reset-lost-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
build=$(cd "$(dirname "$UI_APP")/.." && pwd)
cli=${UI_CLI:-$build/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-gl-reset-lost.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_STEP_MS=100

"$cli" run "$here/ui-scripts/gl-failure.json" --save "$work/design.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail 'mitcad-cli could not make the design'; exit 1; }

export MITCAD_TEST_WORK=$work/run
mkdir -p "$MITCAD_TEST_WORK/crashes" "$MITCAD_TEST_WORK/autosave"
cp "$work/design.mitcad" "$MITCAD_TEST_WORK/first.mitcad"
export MITCAD_CRASH_DIR=$MITCAD_TEST_WORK/crashes
export MITCAD_AUTOSAVE_DIR=$MITCAD_TEST_WORK/autosave
export MITCAD_TEST_INPUT=$here/ui-scripts/gl-reset-lost.mitcad-ui
# The hang watchdog on, above a slow step of a software renderer: a hang
# after the reset is logged.
export MITCAD_HANG_WATCHDOG_MS=15000
unset MITCAD_TEST_GL_RESET MITCAD_TEST_GL_FAILURE

ui_start_display
ui_start_app --ui=qt --no-mcp --no-native-dialogs --chrome=floating --open "$MITCAD_TEST_WORK/first.mitcad"
for _ in $(seq 1 1200); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'the driver timed out'; exit 1; }
wait "$UI_RUNNER"
status=$?
UI_RUNNER=""
if grep -Eq '^TestDriver: FAIL([[:space:]]|$)' "$UI_LOG"; then
  grep -E '^TestDriver: FAIL' "$UI_LOG"
  ui_fail 'a step failed'
  exit 1
fi
grep -Eq '^TestDriver: quit' "$UI_LOG" || { ui_fail 'the script did not reach its quit'; exit 1; }
[ "$status" = 0 ] || { ui_fail "the app did not quit cleanly (status $status)"; exit 1; }
if compgen -G "$MITCAD_CRASH_DIR/*.crash" > /dev/null; then
  ls -l "$MITCAD_CRASH_DIR"
  ui_fail 'a crash report was written'
  exit 1
fi
# The watchdog's own lines only: the script's expect-never step, echoed in
# the log, names the words too.
if grep -Eq '^UI not responding' "$UI_LOG"; then
  grep -E '^UI not responding' "$UI_LOG"
  ui_fail 'the hang watchdog logged a hang'
  exit 1
fi
count() { grep -Ec "$1" "$UI_LOG"; }
[ "$(count "^3D view: letting go of OCCT's resources of the lost device: ")" = 1 ] ||
  { ui_fail "OCCT's context was not tried exactly once"; exit 1; }
[ "$(count '^3D view: no graphics: ')" = 1 ] || { ui_fail 'the failure was not logged exactly once'; exit 1; }
[ "$(count '^Status error: The 3D view lost its connection to the graphics card')" = 1 ] ||
  { ui_fail 'the message was not shown exactly once'; exit 1; }
[ "$(count '^3D view: graphics reset detected ')" = 1 ] ||
  { ui_fail 'the reset was not found exactly once'; exit 1; }
echo 'ok   unrecoverable reset: recovery copy, the message once, no retry, no hang, saved, quit cleanly'
ui_finish 'UI 3D view after a graphics reset it cannot recover from'

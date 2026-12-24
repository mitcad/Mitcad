#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/MainWindow.cpp app/main.cpp
# check-all sources: app/files/MainWindowAutosave.cpp app/files/Autosave.cpp app/files/RecoveryFiles.cpp
# check-all sources: app/files/AutosaveFiles.cpp app/framework/HangWatchdog.cpp app/framework/DocumentSession.cpp
# check-all sources: core/model/src/file/recovery_state.rs core/ffi/src/recovery_state.rs tools/cli
# check-all sources: tools/ui-scripts/gl-failure.json tools/ui-scripts/gl-reset-lost-hang.mitcad-ui
# The window stops answering after the 3D view was lost (mitcad#5863): the
# shared input script (tools/ui-scripts/gl-reset-lost-hang.mitcad-ui, also
# run by tools/ui-windows-gl-reset-lost-hang-test.ps1) loses the view,
# changes the design once more and freezes the UI thread.
#   1. The copy at the loss is written before OCCT's resources of the lost
#      device are touched. At the hang the watchdog writes the copy with the
#      last change, then says the message, which names the copies. The
#      process ends; the recovery folder holds the last change.
#   2. The recovery folder cannot be made: the message names no copies.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-gl-reset-lost-hang-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
build=$(cd "$(dirname "$UI_APP")/.." && pwd)
cli=${UI_CLI:-$build/tools/cli/mitcad-cli}
trap ui_cleanup EXIT
# In the test's own data folder, which ui_cleanup takes away.
work=$UI_DATA/gl-reset-lost-hang
mkdir -p "$work"
# Above a slow step of a software renderer, well below the freeze.
export MITCAD_HANG_WATCHDOG_MS=3000
export MITCAD_TEST_INPUT=$here/ui-scripts/gl-reset-lost-hang.mitcad-ui
unset MITCAD_TEST_GL_RESET MITCAD_TEST_GL_FAILURE

"$cli" run "$here/ui-scripts/gl-failure.json" --save "$work/design.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail 'mitcad-cli could not make the design'; exit 1; }

# run_hang NAME AUTOSAVE_DIR: the script to its end (kill).
run_hang() {
  export MITCAD_TEST_WORK=$work/$1
  export MITCAD_CRASH_DIR=$MITCAD_TEST_WORK/crashes
  export MITCAD_AUTOSAVE_DIR=$2
  mkdir -p "$MITCAD_CRASH_DIR"
  cp "$work/design.mitcad" "$MITCAD_TEST_WORK/first.mitcad"
  ui_start_app --ui=qt --no-mcp --no-native-dialogs --chrome=floating --open "$MITCAD_TEST_WORK/first.mitcad"
  for _ in $(seq 1 600); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$1: the driver timed out"; exit 1; }
  wait "$UI_RUNNER"
  UI_RUNNER=""
  if grep -E '^TestDriver: FAIL([[:space:]]|$)' "$UI_LOG"; then
    ui_fail "$1: a step failed"
    exit 1
  fi
}

# line_of REGEX: the number of the first line that matches, 0 for none.
line_of() {
  local found
  found=$(grep -nE -m1 -- "$1" "$UI_LOG") || { echo 0; return; }
  echo "${found%%:*}"
}

# in_order DESCRIPTION REGEX...: a line for each, in this order.
in_order() {
  local description=$1 before=0 at pattern
  shift
  for pattern in "$@"; do
    at=$(line_of "$pattern")
    [ "$at" -gt "$before" ] ||
      { ui_fail "$description: '$pattern' is at line $at (0: nowhere), expected after line $before"; exit 1; }
    before=$at
  done
  echo "ok   $description"
}

ui_start_display
told='^Graphics failure not told, as the window does not answer: .*start it again[.]'

echo '--- The copies can be written'
mkdir -p "$work/copies/autosave"
run_hang copies "$work/copies/autosave"
in_order 'the copy at the loss comes before the lost device is touched' \
  '^3D view: graphics reset detected ' '^Recovery copy of first[.]mitcad written: ' \
  "^3D view: letting go of OCCT's resources of the lost device: "
in_order 'at the hang the copy comes before the message, which names the copies' \
  '^Recovery copy of first[.]mitcad written from its last finished state: [0-9]+ bytes to ' \
  "$told It offers the recovery copies of your designs[.]\$"
python3 -I "$here/ui-scripts/gl-reset-lost-hang-copy.py" "$MITCAD_AUTOSAVE_DIR" beforeLoss afterLoss ||
  { ui_fail 'the recovery copy does not hold the last change'; exit 1; }

echo '--- The recovery folder cannot be made'
: > "$work/no-folder"
run_hang none "$work/no-folder/autosave"
[ "$(line_of "$told\$")" -gt 0 ] ||
  { grep -E '^Graphics failure' "$UI_LOG"; ui_fail 'the message names copies that were not written'; exit 1; }
[ "$(line_of '^Recovery copy of .* written')" = 0 ] || { ui_fail 'a copy was written'; exit 1; }
echo 'ok   no copy: the message names none'
ui_finish 'UI hang after the 3D view was lost'

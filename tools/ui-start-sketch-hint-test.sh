#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowStart.cpp app/MainWindow.cpp app/WindowManager.cpp app/files/MainWindowFiles.cpp
# check-all sources: app/framework/MessageBand.cpp app/framework/MessageLog.cpp app/files/StartPage.cpp
# check-all sources: tools/ui-scripts/start-sketch-hint.mitcad-ui tools/ui-scripts/start-sketch-hint-conflict.mitcad-ui
# The sketching hint ("Create a sketch to start modeling…") is the design
# view's, not the Start page's (mitcad#3542, GitHub mitcad/Mitcad#1188),
# through the real UI, the input script
# tools/ui-scripts/start-sketch-hint.mitcad-ui with the Start page shown at
# launch, in the Docked and the Floating layout: the launch shows the page
# without the hint in the status line or the message band; New Design
# shows the design view with its hint; Home right after it takes the hint
# away again; the design's tab brings it back for the same empty design;
# Create Sketch from the page shows its own prompt, not the hint. Then,
# with two commands saved on the same key
# (tools/ui-scripts/start-sketch-hint-conflict.mitcad-ui), the notice about
# conflicting shortcuts shows at launch and the page leaves it.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-start-sketch-hint-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-start-sketch-hint.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_START_PAGE=1
ui_start_display
# Hints stay in the message band until closed (Preferences > Display >
# Message band time): each step checks that the hint was withdrawn, which a
# hint that faded first never is. With the 6 s default a loaded check's
# stall of the UI thread between New Design and Home let the hint fade
# (mitcad#5991).
mkdir -p "$UI_CONFIG/Mitcad"
printf '[view]\nmessageBandTime=until-closed\n' >> "$UI_CONFIG/Mitcad/Mitcad.conf"

# run <name> <script> <chrome>: one start of MitCad on the Start page with
# the script's steps; the app ends with them.
run() {
  echo "--- $1"
  export MITCAD_TEST_INPUT=$here/ui-scripts/$2.mitcad-ui
  ui_start_app --ui=qt --no-mcp --chrome="$3"
  for _ in $(seq 1 600); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the driver timed out ($1)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "MitCad failed ($1)"; exit 1; }
  UI_RUNNER=""
  grep -q '^TestDriver: FAIL' "$UI_LOG" && { cat "$UI_LOG" >&2; ui_fail "a failed driver step ($1)"; exit 1; }
  ui_expect_log 'TestDriver: done' "the steps ran to their end ($1)"
}

if ui_layout_part docked; then
  run "Docked: launch, New Design, Home, the design again, Create Sketch" start-sketch-hint docked
fi
run "Floating: launch, New Design, Home, the design again, Create Sketch" start-sketch-hint floating

# Two commands saved on the same key: the conflict notice at launch.
mkdir -p "$UI_CONFIG/Mitcad"
printf '\n[shortcuts]\nview.front=F8\nview.top=F8\n' >> "$UI_CONFIG/Mitcad/Mitcad.conf"
if ui_layout_part docked; then
  run "Docked: the conflicting shortcuts' notice stays over the Start page" start-sketch-hint-conflict docked
fi
ui_finish 'UI sketching hint kept off the Start page'

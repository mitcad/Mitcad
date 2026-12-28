#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindow.cpp app/MainWindowOrigin.cpp app/MainWindowActivate.cpp app/OcctViewer.cpp
# check-all sources: app/browser/ComponentOrigin.cpp app/browser/BrowserPanel.cpp app/browser/ActivateQuestion.cpp
# check-all sources: app/framework/CommandSession.cpp app/commands/ConstructCommands.cpp tools/cli
# check-all sources: tools/ui-scripts/component-origin.mitcad-ui tools/ui-scripts/component-origin.json
# check-all sources: tools/ui-scripts/component-origin-eye-reopen.mitcad-ui tools/ui-scripts/component-origin-eye-check.json
# check-all sources: app/browser/BrowserController.cpp app/browser/BrowserEyeSwipe.cpp app/browser/DocumentSnapshot.cpp
# The active component's origin (mitcad#3322) through the real UI, the
# shared input script tools/ui-scripts/component-origin.mitcad-ui (also run
# by tools/ui-macos-component-origin-test.sh and
# tools/ui-windows-component-origin-test.ps1) on a design that mitcad-cli
# makes (tools/ui-scripts/component-origin.json: A:1 turned 45 degrees about
# Z and moved 4 mm up, A active), in the Floating and the Docked layout:
# Create Sketch draws A's origin where A:1 places it, the root's pale, and
# a click on XZ gives a sketch in the plane drawn, the view along its
# normal; Offset Plane on that XZ lies where its preview drew it; with Root
# active the design's origin as before; A:1's own Origin folder in the
# Browser picks A's XZ. With Root active, A:1's Origin folder's eye
# (mitcad#6001) draws A's origin pale where A:1 places it, a click there
# picks what lies behind it, each click one undo step; the design saved
# keeps the eye (mitcad-cli checks the file,
# tools/ui-scripts/component-origin-eye-check.json) and, opened again
# (component-origin-eye-reopen.mitcad-ui), draws A's origin at once.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-component-origin-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-component-origin.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_LOG_PICKS=1
export MITCAD_TEST_INPUT=$here/ui-scripts/component-origin.mitcad-ui
"$cli" run "$here/ui-scripts/component-origin.json" --save "$work/component-origin.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail "mitcad-cli run component-origin.json failed"; exit 1; }
ui_start_display

# run_app <layout> <script>: one of the shared scripts on the layout's
# copy of the design.
run_app() {
  export MITCAD_TEST_INPUT=$here/ui-scripts/$2.mitcad-ui
  ui_start_app --ui=qt --no-mcp --no-native-dialogs "--chrome=$1" --open "$work/component-origin-$1.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "component origin driver timed out ($1, $2)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
}

# run_layout <layout>: the steps on a fresh copy of the design.
run_layout() {
  cp "$work/component-origin.mitcad" "$work/component-origin-$1.mitcad"
  run_app "$1" component-origin
  ui_expect_log "Origin drawn: A's at O1, the root's pale" "A's origin drawn at A:1, the root's pale ($1)"
  ui_expect_log 'Sketch frame in the design (at O1): origin (0.000000, 0.000000, 4.000000), normal (0.707107, -0.707107, 0.000000)' \
    "the sketch lies in the XZ plane drawn for A ($1)"
  ui_expect_log 'in the design: origin (-7.07107, 7.07107, 4), normal (-0.707107, 0.707107, 0)' \
    "the offset plane where its preview was, 10 mm from A's XZ ($1)"
  ui_expect_log 'Sketch frame in the design: origin (0.000000, 0.000000, 0.000000), normal (0.000000, ' \
    "with Root active a sketch on the design's XZ ($1)"
  ui_expect_log "Origins drawn by their eyes: A's at O1, pale; " \
    "with Root active A's origin drawn by A:1's Origin folder's eye ($1)"
  ui_expect_log 'Undo: Show Origin of A:1' "the eye one undo step ($1)"
  ui_expect_log 'TestDriver: done' "the active component's origin drawn and picked where it is ($1)"
  "$cli" run "$here/ui-scripts/component-origin-eye-check.json" --open "$work/component-origin-$1.mitcad" \
    > "$work/check-$1.log" 2>&1 ||
    { cat "$work/check-$1.log"; ui_fail "the saved design does not keep A:1's Origin folder's eye on ($1)"; exit 1; }
  echo "ok   saved with A:1's Origin folder's eye on ($1)"
  run_app "$1" component-origin-eye-reopen
  ui_expect_log 'Undo: Hide Origin of A:1' "opened again: A's origin drawn by the eye, hidden by it in one step ($1)"
  ui_expect_log 'TestDriver: done' "opened again with A:1's Origin folder's eye on ($1)"
}

run_layout floating
if ui_layout_part docked; then
  run_layout docked
fi
ui_finish 'UI component origin'

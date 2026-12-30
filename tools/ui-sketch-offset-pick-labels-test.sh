#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/CommandSessionPicks.cpp app/framework/CommandSession.cpp
# check-all sources: app/framework/CommandPanel.cpp app/framework/ParameterPicker.cpp
# check-all sources: app/MainWindowParameterPicks.cpp app/commands/SketchCommands.cpp
# check-all sources: app/sketch/SketchOverlay.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/sketch-offset-pick-labels.mitcad-ui tools/ui-scripts/sketch-offset-pick-labels.json
# The first pick in Offset's panel shows no dimensions (mitcad#6689, GitHub
# mitcad/Mitcad#1926) through the real UI: the input script
# tools/ui-scripts/sketch-offset-pick-labels.mitcad-ui, a sketch edited
# beside a finished one with dimensions, Show dimensions on and off, the
# first pick, a pick after the picks are cleared, and Edit Offset's one
# pick; a click into Offset Distance still shows the names to pick. In two
# starts of the app:
#   1. Docked, then the same with the Command panel floated, a window of its
#      own that gets the keyboard a moment after the pick: the case
#      reported.
#   2. Floating.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-offset-pick-labels-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-sketch-offset-pick-labels.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
steps=$here/ui-scripts/sketch-offset-pick-labels.mitcad-ui
"$cli" run "$here/ui-scripts/sketch-offset-pick-labels.json" --save "$work/labels.mitcad" || exit 1
ui_start_display

# pick_labels name chrome script: the script's steps in one start, on a
# fresh copy of the design.
pick_labels() {
  local name=$1 chrome=$2
  echo "=== Offset's first pick and the drawn dimensions, $name"
  export MITCAD_TEST_INPUT=$3
  cp "$work/labels.mitcad" "$work/labels-$chrome.mitcad" || { ui_fail 'the design could not be copied'; return; }
  ui_start_app --ui=qt --no-mcp "--chrome=$chrome" --open "$work/labels-$chrome.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: offset pick labels driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$name: the picks showed no dimensions, the click into the field did"
}

# A panel in the main window needs no turn of the pointer; a floated one's
# places are in its own window.
sed -e 's/^POINTER_PANEL$/wait-idle/' -e 's/^POINTER_DESIGN$/wait-idle/' "$steps" > "$work/attached.mitcad-ui"
sed -e 's/^POINTER_PANEL$/pointer-window commandDock/' -e 's/^POINTER_DESIGN$/pointer-window design/' \
  "$steps" > "$work/floated.mitcad-ui"
{
  cat "$work/attached.mitcad-ui"
  printf '%s\n' '' '# The Command panel floated, a window of its own.' \
    'dock-float commandDock 1080 120 420 620' 'expect-dock-float commandDock 1080 120 420 620' \
    'expect-dock-area commandDock floating' 'sleep 500'
  cat "$work/floated.mitcad-ui"
} > "$work/docked.mitcad-ui"
# The floated panel's window is activated by the app: its log says what the
# X server did with the keyboard (TestInputTime, mitcad#4381).
export MITCAD_LOG_X_FOCUS=1
if ui_layout_part docked; then
  pick_labels "Docked, then the Command panel floated" docked "$work/docked.mitcad-ui"
fi
unset MITCAD_LOG_X_FOCUS
pick_labels "Floating" floating "$work/attached.mitcad-ui"
ui_finish "UI sketch offset pick and the drawn dimensions"

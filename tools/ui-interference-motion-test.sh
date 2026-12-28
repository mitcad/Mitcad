#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/InspectCommands.cpp app/commands/InterferenceMotion.cpp app/commands/InterferenceMotionInputs.cpp
# check-all sources: app/commands/InterferenceResult.cpp app/framework/CommandSession.cpp app/framework/CommandPanel.cpp
# check-all sources: app/framework/MarkedSlider.cpp app/framework/ResultRows.cpp app/MainWindowMotion.cpp app/browser/BrowserPanel.cpp
# check-all sources: core/model/src/document/checked_motion.rs core/model/src/document/analyses.rs core/model-leaves/src/motion_search.rs
# check-all sources: core/model-api/src/interference_motion.rs tools/ui-scripts/interference-motion.json
# check-all sources: tools/ui-scripts/interference-motion.mitcad-ui tools/ui-scripts/interference-motion-dark.mitcad-ui
# Interference over a motion (mitcad#7238) through the real UI, the shared
# input scripts tools/ui-scripts/interference-motion.mitcad-ui and
# interference-motion-dark.mitcad-ui (also run by
# tools/ui-windows-interference-motion-test.ps1 and
# tools/ui-macos-interference-motion-test.sh) on a door that hits a pipe,
# made by mitcad-cli of tools/ui-scripts/interference-motion.json: the joint
# picked, the row of the collision, the slider's marked range, the preview
# at the worst position and back, Keep Position, the check kept, the design
# changed after it and the check run again; then the saved design in the
# dark theme and the Floating layout. The pictures stay in the work folder
# (build/ui-interference-motion, overwritten by the next run; one is copied
# to the path given).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-interference-motion-test.sh [screenshot.png]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
shot=${1:-}
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
work=$root/build/ui-interference-motion
mkdir -p "$work"
# Without the design locks of a run stopped while its design was open (mitcad#6030).
ui_clear_design_locks "$work"
trap 'ui_cleanup' EXIT
file=$work/interference-motion.mitcad
"$cli" run "$here/ui-scripts/interference-motion.json" --save "$file" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; echo "FAIL: mitcad-cli: the door and the pipe"; exit 1; }
export MITCAD_TEST_WORK=$work
ui_start_display

# run_phase <script> [app arguments...]: one of the shared scripts on the
# design, Docked unless the arguments choose a layout.
run_phase() {
  local phase=$1
  shift
  export MITCAD_TEST_INPUT=$here/ui-scripts/$phase.mitcad-ui
  ui_start_app --ui=qt --no-mcp --open "$file" "$@"
  for _ in $(seq 1 1500); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$phase: driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$phase: the shared steps"
}

run_phase interference-motion
ui_expect_log 'Kept Interference as Interference1' 'the check over the motion kept'
ui_expect_log 'Motion position: 1 occurrence(s) moved' 'the position shown in the view'
ui_expect_log 'Browser analysis Interference1: the design has changed since' 'a kept check says the design has changed'
kept=$(jq -c '[.analyses[] | [.name, .motion.joint, .motion.motion, (.checked | type)]]' "$file") ||
  ui_fail "cannot read $file"
[ "$kept" = '[["Interference1","F5","rz","string"]]' ] || ui_fail "the saved check: $kept"
echo "ok   the check over the motion is in the saved file"

mkdir -p "$UI_CONFIG/Mitcad"
printf '[appearance]\ntheme=dark\n\n' > "$UI_CONFIG/Mitcad/Mitcad.conf"
run_phase interference-motion-dark --chrome=floating
for picture in interference-motion interference-motion-worst interference-motion-clear interference-motion-dark; do
  [ -s "$work/$picture.png" ] || ui_fail "no picture $picture.png"
done
echo "ok   pictures: $work/interference-motion*.png"
[ -n "$shot" ] && cp "$work/interference-motion-worst.png" "$shot"
ui_finish 'UI interference over a motion test'

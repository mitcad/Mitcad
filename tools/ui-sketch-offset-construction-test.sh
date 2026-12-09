#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SketchCommands.cpp app/framework/CommandSession.cpp
# check-all sources: app/framework/RememberedValues.cpp app/framework/TestDriver.cpp
# check-all sources: core/sketch core/model-api/src/sketch.rs tools/cli
# check-all sources: tools/ui-scripts/sketch-offset-construction.mitcad-ui tools/ui-scripts/sketch-offset-construction.json
# Offset's Maintain Source Construction Mode (mitcad#3835, GitHub
# mitcad/Mitcad#1335) through the real UI, the input script
# tools/ui-scripts/sketch-offset-construction.mitcad-ui, in three starts of
# the app that share one settings folder:
#   1. Floating, fresh settings: the check starts off, nothing remembered;
#      turned on, the construction circle's preview is a construction
#      circle, OK; Offset again starts with it on, and a Cancel with it off
#      keeps nothing; the ordinary line's copy is ordinary, OK with it on.
#   2. Docked, a new start: the check starts on, as the last OK left it;
#      the same steps, the line's OK with it off.
#   3. Floating, a new start: the check starts off, as the last OK left it.
#
# Runs headless on Xvfb (see ui-test-lib.sh), with the remembered values on
# (the library turns them off) in the run's own settings.
# Usage: tools/ui-sketch-offset-construction-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-sketch-offset-construction.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_STEP_MS=100
export MITCAD_REMEMBER_PANEL_VALUES=1
ui_start_display

check_click="click-logged '^Panel Offset input keep_construction at '"
remembered="Panel Offset keep_construction: remembered"

# offset_run NAME START END [app arguments]: the script's steps in one
# layout on a new copy of the design. START is how the check starts: fresh
# (off, nothing remembered), on or off (remembered); END is how the line's
# OK leaves it: on or off.
offset_run() {
  local name=$1 start=$2 end=$3
  shift 3
  echo "=== Offset's Maintain Source Construction Mode, $name"
  local files=$work/$name
  mkdir -p "$files"
  export MITCAD_TEST_WORK=$files
  local start_remembered start_preview start_turn_on end_turn_off
  case $start in
    fresh) start_remembered="expect-no-log '^$remembered'" ;;
    *) start_remembered="wait-log '^$remembered $start\$'" ;;
  esac
  if [ "$start" = on ]; then
    start_preview="wait-idle"
    start_turn_on="wait-idle"
  else
    start_preview="wait-log '^Preview Offset construction: none\$'"
    start_turn_on=$check_click
  fi
  if [ "$end" = off ]; then
    end_turn_off=$check_click
  else
    end_turn_off="wait-idle"
  fi
  export MITCAD_TEST_INPUT=$files/offset.mitcad-ui
  sed -e "s/^ENTER_SKETCH$/dblclick-logged '^Timeline Sketch1 at '/" \
    -e "s/^START_REMEMBERED$/$start_remembered/" \
    -e "s/^START_PREVIEW$/$start_preview/" \
    -e "s/^START_TURN_ON$/$start_turn_on/" \
    -e "s/^END_TURN_OFF$/$end_turn_off/" \
    "$here/ui-scripts/sketch-offset-construction.mitcad-ui" > "$MITCAD_TEST_INPUT"
  "$cli" run "$here/ui-scripts/sketch-offset-construction.json" --save "$files/offset.mitcad" || exit 1
  ui_start_app --ui=qt --no-mcp "$@" --open "$files/offset.mitcad"
  for _ in $(seq 1 1200); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the Offset driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Offset: Maintain Source Construction Mode = off' "$name: the check turned off before a Cancel"
  ui_expect_log 'TestDriver: done' \
    "$name: construction copies of construction curves, the check kept by OK and not by Cancel"
  grep -q "sketch.offset.keep_construction=$end" "$UI_CONFIG/Mitcad/Mitcad.conf" ||
    ui_fail "$name: the settings do not keep the check $end (commands/sketch.offset/keep_construction)"
  echo "ok   $name: the settings keep commands/sketch.offset/keep_construction=$end"
}

offset_run "Floating" fresh on --chrome=floating
offset_run "Docked" on off --chrome=docked
offset_run "Floating-again" off off --chrome=floating
ui_finish "UI sketch Offset's Maintain Source Construction Mode"

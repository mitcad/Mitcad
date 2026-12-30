#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: core/appinfo/src/unfinished.rs core/model-api/src/unfinished.rs core/ffi/src/appinfo.rs
# check-all sources: app/framework/Unfinished.hpp app/framework/UnfinishedStart.cpp app/framework/CommandLayout.cpp
# check-all sources: app/framework/CommandRegistry.cpp app/framework/TrialIdentity.hpp app/browser app/main.cpp
# check-all sources: app/simulate/MainWindowSimulate.cpp app/cloud/PipingLibraries.cpp
# check-all sources: tools/ui-scripts/experimental-off.mitcad-ui tools/ui-scripts/experimental-on.mitcad-ui
# check-all sources: tools/ui-scripts/simulate-loudspeaker.json
# MitCad without and with --experimental (mitcad#7998, docs/experimental.md)
# in the Floating and the Docked layout, on
# tools/ui-scripts/simulate-loudspeaker.json with a loudspeaker study added.
# Without it (tools/ui-scripts/experimental-off.mitcad-ui) no toolbar, menu,
# search or agent has anything of the unfinished features, and the design
# changed and saved has its study and its drivers as before; with it
# (experimental-on.mitcad-ui) all of them do, and the window's title says
# Experimental.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-experimental-test.sh
set -uo pipefail
export UI_SCREEN_WIDTH=1600 UI_SCREEN_HEIGHT=1000
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
trap ui_cleanup EXIT
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# In the test's own cache folder, which ui_cleanup takes away.
WORK=$UI_CACHE/ui-experimental
mkdir -p "$WORK"
export MITCAD_TEST_WORK=$WORK

# mitcad-cli with the option, its output shown only when it fails.
with_option() {
  "$CLI" --experimental "$@" > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli $1"; exit 1; }
}
printf '%s\n' '[{"cmd": "add_simulation_study", "kind": "loudspeaker", "name": "Loudspeaker1",
  "bodies": [{"body": "F2.b0"}, {"body": "F7.b0", "occurrence": "Woofer:1"},
             {"body": "F11.b0", "occurrence": "Tweeter:1"}]}]' > "$WORK/study.json"
printf '[]\n' > "$WORK/nothing.json"
printf '%s\n' '{"query": "simulation_studies"}' > "$WORK/studies.json"
printf '%s\n' '{"query": "driver_data"}' > "$WORK/drivers.json"
with_option run "$here/ui-scripts/simulate-loudspeaker.json" --save "$WORK/drivers.mitcad"
with_option run "$WORK/study.json" --open "$WORK/drivers.mitcad" --save "$WORK/design.mitcad"

# What a design has of the feature: its loudspeaker study and its drivers.
kept() {
  with_option run "$WORK/nothing.json" --open "$1" --query "$WORK/studies.json" "$WORK/studies-answer.json" \
    --query "$WORK/drivers.json" "$WORK/drivers-answer.json"
  jq -S '[.[] | select(.name == "Loudspeaker1")]' "$WORK/studies-answer.json"
  jq -S . "$WORK/drivers-answer.json"
}
kept "$WORK/design.mitcad" > "$WORK/before.txt"
grep -qF '"kind": "loudspeaker"' "$WORK/before.txt" || { ui_fail "the design has no loudspeaker study"; exit 1; }

ui_start_display

run_layout() {
  local option=$1 chrome=$2 design="$WORK/$1-$2.mitcad" options=() title
  echo "--- $option, $chrome"
  [ "$option" = on ] && options=(--experimental)
  export MITCAD_TEST_LAYOUT=$chrome
  export MITCAD_TEST_INPUT=$here/ui-scripts/experimental-$option.mitcad-ui
  cp "$WORK/design.mitcad" "$design"
  ui_start_app --ui=qt --no-mcp "${options[@]}" --chrome="$chrome" --open "$design"
  title=$(xdotool getwindowname "$UI_WINDOW" 2> /dev/null)
  case "$option:$title" in
    on:*' Experimental') echo "ok   the title: $title" ;;
    off:*Experimental*) ui_fail "$option, $chrome: the title is '$title'"; exit 1 ;;
    off:*' - MitCad '*) echo "ok   the title: $title" ;;
    *) ui_fail "$option, $chrome: the title is '$title'"; exit 1 ;;
  esac
  for _ in $(seq 1 600); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$option, $chrome: the driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$option, $chrome: the driver failed"; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$option, $chrome: the toolbar, the search, the shortcuts, the menus and the study"
}

run_both() {
  run_layout off "$1"
  kept "$WORK/off-$1.mitcad" > "$WORK/after-$1.txt"
  cmp "$WORK/before.txt" "$WORK/after-$1.txt" ||
    { diff "$WORK/before.txt" "$WORK/after-$1.txt" | head -40; ui_fail "$1: the study or the drivers changed"; exit 1; }
  echo "ok   the study and the drivers the same after a change and a save without the option ($1)"
  run_layout on "$1"
}

run_both floating
if ui_layout_part docked; then
  run_both docked
fi
ui_finish "UI without and with --experimental in both layouts"

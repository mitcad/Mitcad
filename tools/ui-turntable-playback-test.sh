#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/view/LiveTurntableView.cpp app/view/ViewTurntable.cpp
# check-all sources: app/MainWindowJoints.cpp app/MainWindowMotion.cpp app/MainWindowExplode.cpp
# check-all sources: app/framework/CommandSession.cpp app/framework/CommandSession.hpp
# check-all sources: app/motion/MotionStudyDialog.cpp app/motion/ExplodeViewDialog.cpp
# check-all sources: tools/ui-scripts/turntable-playback.mitcad-ui tools/ui-scripts/turntable-playback.json
# View › Turntable while an assembly plays (mitcad#3568, GitHub
# mitcad/Mitcad#1208) through the real UI: the shared input script
# tools/ui-scripts/turntable-playback.mitcad-ui (also run by
# tools/ui-windows-turntable-playback-test.ps1 and
# tools/ui-macos-turntable-playback-test.sh) on the linkage that mitcad-cli
# makes (tools/ui-scripts/turntable-playback.json), in the Floating and then
# the Docked layout, each with settings of its own: Animate Joint then the
# navigation bar's Turntable (the reported sequence), Turntable then Animate
# Joint, a Joint panel's Animate, a Motion Study's playback and an exploded
# view's playback each with the view turning on through the frames and the
# pose shown again after them, stopped by its own control while the other
# goes on, the design's revision unchanged.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-turntable-playback-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-turntable-playback.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/turntable-playback.mitcad-ui
"$cli" run "$here/ui-scripts/turntable-playback.json" --save "$work/turntable-playback.mitcad" || exit 1
ui_start_display
settings_root=$XDG_CONFIG_HOME
for chrome in floating docked; do
  ui_layout_pass "$chrome" || continue
  echo "=== View › Turntable while an assembly plays ($chrome)"
  # Settings of the round's own: the default pins and speed each time.
  export XDG_CONFIG_HOME=$settings_root/$chrome
  mkdir -p "$XDG_CONFIG_HOME"
  cp "$work/turntable-playback.mitcad" "$work/run-$chrome.mitcad" || { ui_fail 'the design could not be copied'; exit 1; }
  ui_start_app --ui=qt --no-mcp --chrome="$chrome" --open "$work/run-$chrome.mitcad"
  for _ in $(seq 1 1500); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$chrome: the driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$chrome: the driver failed"; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'View turntable: turns on while a playback poses the bodies' "$chrome: the turn went on through a playback"
  ui_expect_log 'Animation of Joint1 stopped: Animate Joint again' "$chrome: Animate Joint stopped by its own command"
  ui_expect_log 'Played Swing to step 20: ' "$chrome: the motion study played while the view turned"
  ui_expect_log 'Explode playback Explode1 ended assembled at 0.00 s' "$chrome: the exploded view played while the view turned"
  ui_expect_log 'TestDriver: done' "$chrome: View › Turntable while an assembly plays (mitcad#3568): every step of the script"
done
ui_finish 'UI turntable playback'

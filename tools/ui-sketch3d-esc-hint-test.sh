#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/Sketch3dTools.cpp app/sketch/Sketch3dFilletTool.cpp
# check-all sources: app/sketch/Sketch3dPalette.cpp app/sketch/Sketch3dController.hpp
# check-all sources: tools/ui-scripts/sketch3d-esc-hint.mitcad-ui
# How to leave a 3D sketch tool (mitcad#2721, GitHub mitcad/Mitcad#791):
# the shared input script tools/ui-scripts/sketch3d-esc-hint.mitcad-ui in
# the Floating layout and then in the Docked one, on an empty design. The
# 3D Sketch Palette's tool hint says that Esc leaves Point and Line and
# returns to selecting sketch geometry, that with a Line chain going Esc
# ends the chain and the next Esc leaves the tool, and that a field's Esc
# comes first; the Esc sequence (the field, the chain, the tool) follows
# it, the sketch staying open.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch3d-esc-hint-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
work=$root/build/ui-sketch3d-esc-hint${UI_PASS_SUFFIX-}
mkdir -p "$work"
trap 'ui_cleanup' EXIT
export MITCAD_TEST_WORK=$work
ui_start_display

for layout in floating docked; do
  ui_layout_pass "$layout" || continue
  echo "--- $layout: the tool hint and the Esc sequence"
  export MITCAD_TEST_INPUT=$here/ui-scripts/sketch3d-esc-hint.mitcad-ui
  ui_start_app --ui=qt --no-mcp --chrome="$layout"
  for _ in $(seq 1 1500); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$layout: the driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$layout: the driver failed"; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$layout: the script ran to its end"
  ui_expect_log 'Esc ends the chain and the tool waits for a new start; the next Esc leaves the tool' \
    "$layout: the chain's hint says Esc ends it, the next Esc leaves the tool"
  cp -f "$UI_LOG" "$work/$layout.log"
done
ui_finish 'UI 3D sketch Esc hint test'

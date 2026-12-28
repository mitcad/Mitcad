#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/view/LiveResize.hpp app/view/NavigationTiming.hpp
# check-all sources: app/framework/TestDriverDocumentWindows.cpp app/framework/TestDriverViewPixels.cpp
# check-all sources: tools/ui-scripts/view-resize-redraw.mitcad-ui
# The 3D view drawn again in full after each window resize and still
# answering afterwards (mitcad#2967, GitHub mitcad/Mitcad#980) through the
# real UI, the shared input script tools/ui-scripts/view-resize-redraw.mitcad-ui
# (also run by tools/ui-windows-view-resize-redraw-test.ps1 and
# tools/ui-macos-view-resize-redraw-test.sh) on the empty design MitCad
# starts with, in the Floating and the Docked layout: four resizes, each
# logged once its size rests as drawn again at the view's size, a maximize
# and a restore, then Top turns the camera, and the empty view orbits and
# pans, each timed as it ends ("View navigation timing:", printed). On
# Linux a resize keeps the view's samples, as on Windows and macOS: every
# "View resize:" line says so.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-view-resize-redraw-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
trap 'ui_cleanup' EXIT
export MITCAD_TEST_INPUT=$here/ui-scripts/view-resize-redraw.mitcad-ui
conf=$XDG_CONFIG_HOME/Mitcad/Mitcad.conf
ui_start_display

for layout in floating docked; do
  ui_layout_pass "$layout" || continue
  echo "=== $layout"
  rm -f "$conf"
  ui_start_app --ui=qt --no-mcp "--chrome=$layout"
  for _ in $(seq 1 600); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "view resize driver timed out ($layout)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$layout: the view drawn again after each resize, Top turns it"
  resizes=$(grep -c '^View resize: .* the view.s size$' "$UI_LOG")
  [ "$resizes" -ge 4 ] || ui_fail "$layout: $resizes resizes logged as drawn again at the view's size, not four or more"
  others=$(grep '^View resize: [0-9]' "$UI_LOG" | grep -vc ' frame(s) with 4 sample(s), .* with 4 sample(s) in ')
  [ "$others" = 0 ] || ui_fail "$layout: a resize on Linux did not keep the view's four samples: $(grep '^View resize: [0-9]' "$UI_LOG")"
  grep '^View resize: [0-9]' "$UI_LOG" | sed 's/^/     /'
  # The empty view's orbit and pan, timed (the script waited for both).
  for kind in orbit pan; do
    grep -q "^View navigation timing: $kind, " "$UI_LOG" ||
      ui_fail "$layout: the empty view's $kind was not timed"
  done
  grep -E '^View navigation timing: (orbit|pan), ' "$UI_LOG" | sed 's/^/     /'
done

ui_finish 'UI view resize redraw'

#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/view/LiveResize.hpp app/view/NavigationTiming.hpp
# check-all sources: app/framework/TestDriverDocumentWindows.cpp app/framework/TestDriverViewPixels.cpp
# check-all sources: tools/ui-scripts/view-resize-redraw.mitcad-ui
# The 3D view drawn again in full after each window resize and still
# answering afterwards (mitcad#2967, GitHub mitcad/Mitcad#980) in the macOS
# VM, through the Qt frontend: the driver script
# tools/ui-scripts/view-resize-redraw.mitcad-ui shared with the Linux and
# Windows tests, on the empty design MitCad starts with, in the Floating and
# the Docked layout. Four resizes, each logged once its size rests as drawn
# again at the view's size, a zoom and a restore, then Top turns the
# camera, and the empty view orbits and pans (their "View navigation
# timing:" lines printed). On macOS a resize keeps the view's samples, as
# on Linux and Windows.
# Usage: tools/ui-macos-view-resize-redraw-test.sh <app> <output directory>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ "$#" != 2 ]; then
  echo "usage: $0 <app> <output directory>" >&2
  exit 2
fi
ui_init "$1" "$2"
UI_TIMEOUT=180
export MITCAD_TEST_STEP_MS=100

for layout in floating docked; do
  echo "--- $layout: the view drawn again after each resize"
  find "$MITCAD_SETTINGS_DIR" -name '*.ini' -exec rm -f {} +
  MITCAD_TEST_INPUT=$here/ui-scripts/view-resize-redraw.mitcad-ui \
    ui_run_app "view-resize-redraw-$layout" --ui=qt --no-recovery --no-mcp "--chrome=$layout"
  ui_expect_log '^TestDriver: done' "$layout: the view drawn again after each resize, Top turns it"
  ui_expect_no_log 'TestDriver: FAIL' "$layout: no failed driver assertion"
  resizes=$(grep -c '^View resize: .* the view.s size$' "$UI_LOG_FILE")
  if [ "$resizes" -ge 4 ]; then
    ui_pass "$layout: $resizes resizes drawn again at the view's size"
  else
    ui_fail "$layout: $resizes resizes logged as drawn again at the view's size, not four or more"
  fi
  others=$(grep '^View resize: [0-9]' "$UI_LOG_FILE" | grep -vc ' frame(s) with 4 sample(s), .* with 4 sample(s) in ')
  if [ "$others" = 0 ]; then
    ui_pass "$layout: the resizes kept the view's four samples"
  else
    ui_fail "$layout: a resize did not keep the view's four samples: $(grep '^View resize: [0-9]' "$UI_LOG_FILE")"
  fi
  grep '^View resize: [0-9]' "$UI_LOG_FILE" | sed 's/^/     /'
  grep -E '^View navigation timing: (orbit|pan), ' "$UI_LOG_FILE" | sed 's/^/     /'
  [ "$UI_FAILURES" = 0 ] || exit 1
done

echo 'PASS: Qt: the view drawn again after each window resize'

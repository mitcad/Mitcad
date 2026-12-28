#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindow.cpp app/MainWindowStart.cpp app/MainWindowDocks.cpp app/files/StartPage.cpp
# check-all sources: app/drawings/DrawingWorkspace.cpp app/drawings/MainWindowDrawings.cpp app/framework/Ribbon.cpp
# check-all sources: app/framework/TitleBar.cpp app/framework/FloatingLayout.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/drawing-home.mitcad-ui tools/ui-scripts/drawing-home.json
# Home while a drawing or a cut sheet is open (mitcad#6381, GitHub
# mitcad/Mitcad#1890) through the real UI, the shared input script
# tools/ui-scripts/drawing-home.mitcad-ui (also run by
# tools/ui-windows-drawing-home-test.ps1) on a design that mitcad-cli makes
# (tools/ui-scripts/drawing-home.json), in the Floating and the Docked
# layout, which put the cards and the docks away in ways of their own: Home
# closes the drawing and shows the Start page, the design's tab leads back
# to the 3D view. In the Docked layout the Browser's dock, which shares its
# column with the Drawings dock while a drawing is open, has its size again
# afterwards.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-home-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-drawing-home.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_INPUT=$here/ui-scripts/drawing-home.mitcad-ui
"$cli" run "$here/ui-scripts/drawing-home.json" --save "$work/home.mitcad" || exit 1
ui_start_display

# browser_size: the Browser's dock as "<width> <height>" in the last
# "Window layout: " line of a 1280 x 800 window on the standard input.
browser_size() {
  sed -nE 's/^Window layout: window 1280x800,.*; browserDock -?[0-9]+,-?[0-9]+ ([0-9]+)x([0-9]+).*/\1 \2/p' | tail -1
}

# near a b: at most 2 px apart.
near() { [ $(($1 - $2)) -le 2 ] && [ $(($2 - $1)) -le 2 ]; }

for chrome in floating docked; do
  ui_layout_pass "$chrome" || continue
  ui_start_app --ui=qt --no-mcp --chrome="$chrome" --open "$work/home.mitcad"
  for _ in $(seq 1 600); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$chrome: the driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$chrome: the driver failed"; exit 1; }
  ui_expect_log 'TestDriver: done' "$chrome: Home leads from a drawing and a cut sheet to the Start page, the design's tab back"
  [ "$chrome" = docked ] || continue
  # Before the first drawing, and after the last return from the page.
  read -r width height <<< "$(sed '/^Drawing opened: /,$d' "$UI_LOG" | browser_size)"
  read -r width_after height_after <<< "$(browser_size < "$UI_LOG")"
  if [ -n "$height" ] && [ -n "$height_after" ] && near "$width" "$width_after" && near "$height" "$height_after"; then
    echo "ok   docked: the Browser's dock has its size again (${width_after}x$height_after)"
  else
    grep '^Window layout: ' "$UI_LOG" >&2
    ui_fail "docked: the Browser's dock was ${width}x$height, after the Start page it is ${width_after}x$height_after"
  fi
done
ui_finish 'UI drawing: Home shows the Start page'

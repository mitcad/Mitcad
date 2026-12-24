#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/ParametersDialog.cpp app/browser/ParametersDialog.hpp
# check-all sources: app/browser/ParameterColumns.cpp app/browser/ParameterColumns.hpp app/framework/FitToScreen.cpp
# check-all sources: app/framework/TestDriverWidgets.cpp tools/cli tools/ui-test-lib.sh
# check-all sources: tools/ui-scripts/parameters-window-place.mitcad-ui tools/ui-scripts/parameters-window-place-reopen.mitcad-ui
# check-all sources: tools/ui-scripts/parameters-window-place.json
# The Parameters window keeps its place, size and dragged column widths
# across closes, designs and restarts (mitcad#6043, GitHub
# mitcad/Mitcad#1867), through the real UI: the hidden display, 3200 x 1000
# logical pixels, is split into two screens of 1600 x 1000 (xrandr
# --setmonitor), the design's window on the left one.
#   - tools/ui-scripts/parameters-window-place.mitcad-ui: the first opening
#     ever at the default size; the window moved onto the right screen,
#     resized and Name's column dragged wider; closed and opened again, and
#     opened in a new design: at the same place and size with Name's
#     dragged width (the width the closed window logged).
#   - A restart (parameters-window-place-reopen.mitcad-ui): the same place,
#     size and width.
#   - A restart with the right screen gone: the kept size, wholly on the
#     left screen, with Name's dragged width.
#
# Runs headless on Xvfb (see ui-test-lib.sh) at device pixel ratio 1; needs
# xrandr, and is skipped (exit 0, a "skipped: xrandr missing" line) where it
# is not installed, as tools/ui-orbit-screens-test.sh is.
# Usage: tools/ui-parameters-window-place-test.sh
set -uo pipefail

if ! command -v xrandr > /dev/null; then
  echo "skipped: xrandr missing (apt-get install x11-xserver-utils); the two screens cannot be set up"
  exit 0
fi

# Two screens' width, split below.
UI_SCREEN_WIDTH=3200
UI_SCALE=1
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-parameters-window-place.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
"$cli" run "$here/ui-scripts/parameters-window-place.json" --save "$work/parameters-window-place.mitcad" \
  > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail "mitcad-cli: the design"; exit 1; }
ui_start_display
# The left screen has the display's output, so it is Qt's primary screen,
# where the design's window opens; the right one is a monitor beside it.
xrandr --setmonitor mitcad-left 1600/423x1000/265+0+0 screen > /dev/null &&
  xrandr --setmonitor mitcad-right 1600/423x1000/265+1600+0 none > /dev/null ||
  { ui_fail "the display could not be split into two screens (xrandr --setmonitor)"; exit 1; }
echo "     $(xrandr --listmonitors | tr '\n' ' ')"

run_script() {
  export MITCAD_TEST_INPUT=$here/ui-scripts/$1.mitcad-ui
  ui_start_app --ui=qt --no-mcp --open "$work/parameters-window-place.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the parameters window place driver timed out ($1)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "the parameters window place driver failed ($1)"; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "the steps of $1"
}

# How many lines of the log have this text.
log_count() { grep -cF -- "$1" "$UI_LOG"; }

run_script parameters-window-place
ui_expect_log 'Parameters window opened at ' 'the first opening'
ui_expect_log 'size 1200x530 (default size), wholly on a screen; dragged column widths: none' \
  'the first opening ever has the default size and no dragged widths'
# Name's width as the closed window had it after the drag.
name=$(grep -o 'Parameters window closed at 1700,100 size 1100x600; dragged column widths: name [0-9]*' "$UI_LOG" |
  head -1 | sed 's/.* name //')
[ -n "$name" ] || { ui_fail "no dragged width of Name was saved when the window closed"; exit 1; }
echo "     Name dragged to $name px"
kept="Parameters window opened at 1700,100 size 1100x600 (kept), wholly on a screen; dragged column widths: name $name"
[ "$(log_count "$kept")" -ge 2 ] ||
  { grep 'Parameters window' "$UI_LOG" >&2; ui_fail "opened again and in a new design: not at the place, size and Name's width it was closed with"; exit 1; }
echo "ok   opened again and in a new design at the place, size and Name's width it was closed with"

run_script parameters-window-place-reopen
ui_expect_log "$kept" 'after a restart: the place, size and Name width it was closed with'

# The right screen gone: Qt's screens are the left one alone.
xrandr --delmonitor mitcad-right > /dev/null ||
  { ui_fail "the right screen could not be taken away (xrandr --delmonitor)"; exit 1; }
echo "     $(xrandr --listmonitors | tr '\n' ' ')"
run_script parameters-window-place-reopen
opened=$(grep -o 'Parameters window opened at [0-9-]*,[0-9-]* size 1100x600 (kept), wholly on a screen; dragged column widths: name [0-9]*' "$UI_LOG" | head -1)
[ -n "$opened" ] || { grep 'Parameters window' "$UI_LOG" >&2; ui_fail "with the right screen gone: not at the kept size wholly on a screen"; exit 1; }
x=$(sed 's/.*opened at \([0-9-]*\),.*/\1/' <<< "$opened")
[ "$x" -ge 0 ] && [ $((x + 1100)) -le 1600 ] && [ "${opened##* name }" = "$name" ] ||
  { echo "     $opened" >&2; ui_fail "with the right screen gone: not on the left screen with Name's dragged width"; exit 1; }
echo "ok   with the right screen gone: on the left screen at the kept size, Name $name px"
ui_finish 'UI the Parameters window keeps its place, size and column widths'

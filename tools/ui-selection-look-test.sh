#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/view/SelectionLook.cpp app/view/SelectionLook.hpp
# check-all sources: app/view/ViewController.cpp app/MainWindow.cpp app/MainWindowSelection.cpp
# check-all sources: app/sketch/SketchOverlay.cpp app/sketch/PointMarkers.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/selection-look.mitcad-ui tools/ui-scripts/selection-look.json
# check-all sources: app/framework/TestDriverViewPixels.cpp app/view/BodyStencil.cpp
# check-all sources: app/framework/CommandSession.cpp
# The selection's look (mitcad#1803, GitHub mitcad/Mitcad#309): a selected
# edge's highlight is drawn Selected line width's logical pixels times the
# device pixel ratio wide, wider than a plain edge, in Preferences ›
# Display › Selection color; a change of either draws the selection anew,
# in the view and in sketch mode. Selected face color (mitcad#4295): a
# selected face filled in Selection color while it has none, in its own
# once chosen, its outline and a selected edge in Selection color. Through
# the real UI, the input script
# tools/ui-scripts/selection-look.mitcad-ui (also run by
# tools/ui-windows-selection-look-test.ps1) on a design that mitcad-cli
# makes (tools/ui-scripts/selection-look.json). The script also measures
# the lines in the view's own frame (view-line-width, mitcad#2063).
# Runs at device pixel ratio 1, again at 2 (UI_SCALE, QT_SCALE_FACTOR) and
# at the fractional 1.25 (mitcad#5943: SELECTION_LOOK_RATIO, QT_SCALE_FACTOR
# 1.25 on a screen of 2000 x 1250 device pixels, 1600 x 1000 logical, as
# tools/ui-pick-short-edges-reported-test.sh runs at 1.5): there the view's
# pixels are no whole multiple of its logical size, and the selection's
# fills (two faces at once and a command's pick among them, mitcad#5809)
# are checked for a pattern of their triangles as at the whole ratios. The
# Windows twin runs at 1.25 too, but only in the release build and with its
# own view panned on a small screen, so Linux runs it here as well.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-selection-look-test.sh
set -uo pipefail
if [ -z "${UI_SCALE:-}" ]; then
  UI_SCALE=1 bash "$0" "$@" || exit 1
  UI_SCALE=2 bash "$0" "$@" || exit 1
  UI_SCALE=1 SELECTION_LOOK_RATIO=1.25 bash "$0" "$@"
  exit
fi
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
# The run's device pixel ratio: UI_SCALE's whole number, or the fractional
# SELECTION_LOOK_RATIO (UI_SCALE stays 1 for the screen's size, which is
# set here in device pixels).
want_ratio=$UI_SCALE
if [ -n "${SELECTION_LOOK_RATIO:-}" ]; then
  want_ratio=$SELECTION_LOOK_RATIO
  UI_SCREEN_WIDTH=$(awk -v r="$want_ratio" 'BEGIN { printf "%d", 1600 * r + 0.5 }')
  UI_SCREEN_HEIGHT=$(awk -v r="$want_ratio" 'BEGIN { printf "%d", 1000 * r + 0.5 }')
  export QT_SCALE_FACTOR=$want_ratio UI_SCREEN_WIDTH UI_SCREEN_HEIGHT
fi
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-selection-look.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=30
export MITCAD_TEST_INPUT=$here/ui-scripts/selection-look.mitcad-ui
export MITCAD_TEST_PREFERENCES_DONE=Return # OK of the Preferences dialog
"$cli" run "$here/ui-scripts/selection-look.json" --save "$work/selection-look.mitcad" || exit 1
echo "=== Device pixel ratio $want_ratio"
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/selection-look.mitcad"
for _ in $(seq 1 1200); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'selection look driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'View selection look: color #1f7aff, line width normal; ' 'Normal and the selection blue by default'
ui_expect_log 'Preferences: selection color #d02090, line width normal' 'Selection color saved'
ui_expect_log 'Preferences: selection color #d02090, line width thick' 'Selected line width saved'
ui_expect_log 'View highlight fill: face #ffff00, boundaries #ffff00' 'no Selected face color: the face filled in Selection color'
ui_expect_log 'Preferences: selected face color #806000' 'Selected face color saved'
ui_expect_log 'View highlight fill: face #806000, boundaries #ffff00' 'the face filled in Selected face color, outlined in Selection color'
ui_expect_log 'TestDriver: done' 'the selection drawn in the chosen color and width, in the view and in sketch mode'

# Each "View highlight line: <kind> <px> px (<logical> x ratio <r>), color
# <#rrggbb>; plain edges <px> px": drawn at the logical width times this
# run's ratio, wider than a plain edge.
lines=$(grep -E '^View highlight line: ' "$UI_LOG")
[ -n "$lines" ] || ui_fail 'no highlight line logged'
while IFS= read -r line; do
  [ -n "$line" ] || continue
  if [[ $line =~ ^View\ highlight\ line:\ ([a-z ]+)\ ([0-9.]+)\ px\ \(([0-9.]+)\ x\ ratio\ ([0-9.]+)\),\ color\ (#[0-9a-f]{6})\;\ plain\ edges\ ([0-9.]+)\ px$ ]]; then
    kind=${BASH_REMATCH[1]} drawn=${BASH_REMATCH[2]} logical=${BASH_REMATCH[3]} ratio=${BASH_REMATCH[4]}
    color=${BASH_REMATCH[5]} plain=${BASH_REMATCH[6]}
    awk -v d="$drawn" -v l="$logical" -v r="$ratio" -v s="$want_ratio" -v p="$plain" \
      'BEGIN { exit !((d - l * r) ^ 2 < 1e-6 && (r - s) ^ 2 < 1e-6 && d > p) }' ||
      ui_fail "$kind drawn $drawn px: not $logical x the ratio $want_ratio, or not wider than a plain edge ($plain px)"
    echo "ok   $kind highlight $drawn px ($logical x ratio $ratio) in $color, plain edges $plain px"
  else
    ui_fail "unexpected highlight line: $line"
  fi
done <<< "$lines"
# The widths and the colors of the steps, in this order among the lines
# logged: Normal in the blue, in the chosen color, then Thick, then the
# sketch's line. The widths as the view logs them (5 and 7.5 at 1.25).
normal=$(awk -v r="$want_ratio" 'BEGIN { print 4 * r }')
thick=$(awk -v r="$want_ratio" 'BEGIN { print 6 * r }')
expected="edge $normal #1f7aff
edge $normal #d02090
edge $thick #d02090
edge $thick #ffff00
sketch curve $thick #ffff00"
seen=$(sed -n 's/^View highlight line: \([a-z ]*\) \([0-9.]*\) px .*, color \(#[0-9a-f]*\);.*/\1 \2 \3/p' "$UI_LOG")
missing=$(awk -v want="${expected//$'\n'/|}" 'BEGIN { n = split(want, w, "|"); i = 1 }
  i <= n && $0 == w[i] { i++ }
  END { if (i <= n) print w[i] }' <<< "$seen")
[ -z "$missing" ] || ui_fail "no highlight line '$missing' in its turn among
$seen"
echo "ok   the edge and the sketch line drawn $normal then $thick px at ratio $want_ratio"
ui_finish "UI selection look at device pixel ratio $want_ratio"

#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/view/SelectionLook.cpp app/view/SelectionLook.hpp
# check-all sources: app/view/ViewController.cpp app/MainWindow.cpp app/MainWindowSelection.cpp
# check-all sources: app/sketch/SketchOverlay.cpp app/sketch/PointMarkers.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/selection-look.mitcad-ui tools/ui-scripts/selection-look.json
# check-all sources: app/framework/TestDriverViewPixels.cpp app/view/BodyStencil.cpp
# check-all sources: tools/ui-windows-selection-look-test.ps1 app/framework/CommandSession.cpp
# The selection's look on the Windows build VM's screen, on Linux
# (mitcad#6037): the shared steps tools/ui-scripts/selection-look.mitcad-ui
# on the design that mitcad-cli makes (tools/ui-scripts/selection-look.json)
# run as tools/ui-windows-selection-look-test.ps1 runs them at device pixel
# ratio 1.25: a screen of 1024 x 768 device pixels (819 x 614 logical) with
# QT_SCALE_FACTOR 1.25, and the view panned 10 % left and 8 % down before
# step 4a (the same three lines, inserted before the same comment line;
# the ps1's header says why). There the 3D view is about 255 logical pixels
# wide beside the docks, and the release gate of 0.95.0 found the selected
# cylinder side stepped (expect-view-face-unstepped, two notches closer)
# while the same steps passed on a larger screen (at ratios 1 and 2; the
# ratio 1.25 is this test's alone on Linux). This
# run shows such a change before a Windows release; a failure of the step
# leaves the view's frame and the square enlarged beside the screen's
# picture (MITCAD_TEST_FAILURE_PICTURE.fail-<line>.view.png and
# .square.png, app/framework/TestDriver.hpp). The selection's look itself is
# checked as in the other runs: the highlight widths at the ratio (5 and
# 7.5 px), the colors and the steps' order.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-selection-look-small-screen-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
# The screen in device pixels (UI_SCALE stays 1), the ratio Qt's.
ratio=1.25
export QT_SCALE_FACTOR=$ratio UI_SCREEN_WIDTH=1024 UI_SCREEN_HEIGHT=768
unset MITCAD_USER_QT_SCALE_FACTOR
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-selection-look-small-screen.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
# The steps with the Windows run's pan before step 4a.
steps=$work/selection-look-panned.mitcad-ui
anchor='# 4a. Selected face color (mitcad#4295, GitHub mitcad/Mitcad#1452): none'
awk -v anchor="$anchor" '
  $0 == anchor && !done { print "view-navigation middle-pan"; print "drag 30 62 20 70 middle"; print "wait-idle"; done = 1 }
  { print }
  END { exit !done }' "$here/ui-scripts/selection-look.mitcad-ui" > "$steps" ||
  { echo "FAIL: the steps of selection-look.mitcad-ui have no line '$anchor'"; exit 1; }
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=30
export MITCAD_TEST_INPUT=$steps
export MITCAD_TEST_PREFERENCES_DONE=Return # OK of the Preferences dialog
"$cli" run "$here/ui-scripts/selection-look.json" --save "$work/selection-look.mitcad" || exit 1
echo "=== Device pixel ratio $ratio on a screen of 1024 x 768 device pixels"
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
ui_expect_log 'TestDriver: done' 'the selection drawn in the chosen color and width, its faces filled without steps'

# Each "View highlight line: <kind> <px> px (<logical> x ratio <r>), color
# <#rrggbb>; plain edges <px> px": drawn at the logical width times the
# ratio, wider than a plain edge.
lines=$(grep -E '^View highlight line: ' "$UI_LOG")
[ -n "$lines" ] || ui_fail 'no highlight line logged'
while IFS= read -r line; do
  [ -n "$line" ] || continue
  if [[ $line =~ ^View\ highlight\ line:\ ([a-z ]+)\ ([0-9.]+)\ px\ \(([0-9.]+)\ x\ ratio\ ([0-9.]+)\),\ color\ (#[0-9a-f]{6})\;\ plain\ edges\ ([0-9.]+)\ px$ ]]; then
    kind=${BASH_REMATCH[1]} drawn=${BASH_REMATCH[2]} logical=${BASH_REMATCH[3]} seen_ratio=${BASH_REMATCH[4]}
    color=${BASH_REMATCH[5]} plain=${BASH_REMATCH[6]}
    awk -v d="$drawn" -v l="$logical" -v r="$seen_ratio" -v s="$ratio" -v p="$plain" \
      'BEGIN { exit !((d - l * r) ^ 2 < 1e-6 && (r - s) ^ 2 < 1e-6 && d > p) }' ||
      ui_fail "$kind drawn $drawn px: not $logical x the ratio $ratio, or not wider than a plain edge ($plain px)"
    echo "ok   $kind highlight $drawn px ($logical x ratio $seen_ratio) in $color, plain edges $plain px"
  else
    ui_fail "unexpected highlight line: $line"
  fi
done <<< "$lines"
# The widths and the colors of the steps, in this order among the lines
# logged: Normal in the blue, in the chosen color, then Thick, then the
# sketch's line; the widths as the view logs them.
normal=$(awk -v r="$ratio" 'BEGIN { print 4 * r }')
thick=$(awk -v r="$ratio" 'BEGIN { print 6 * r }')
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
echo "ok   the edge and the sketch line drawn $normal then $thick px at ratio $ratio"
ui_finish "UI selection look at device pixel ratio $ratio on the small screen"

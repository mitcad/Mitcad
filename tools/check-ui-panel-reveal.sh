#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# The Linux UI test library wheels an input of a long command panel into
# the panel's view before it clicks it, in few rounds (mitcad#6805; the
# ctest repo.ui-panel-reveal). Each round waits for the panel's places
# logged whole, so one notch a round took 6 s for a check box far down a
# panel. Checked without the app: a small script sources the library
# (tools/ui-test-lib.sh) with stand-ins for Xvfb and xdotool. The xdotool
# one plays the panel: it keeps how far the panel is scrolled, answers the
# sync key, scrolls NOTCH px per wheel notch as far as the panel goes and
# logs the lines the app logs then, and notes each wheel round and click.
# The view is y 196 to 677 and the box's place far down y 1451, as in the
# measured run of Rectangular Pattern's panel:
#
# - below: a box just under the view: one notch, then the click;
# - far: a box many notches down: one notch, then the 13 missing at once,
#   and it stands where 14 single notches bring it;
# - above: a box above the view, its place negative: the same upwards;
# - long notch: a notch of 120 px: the count follows the notch measured;
# - inside: a box in the view is clicked at once, without the wheel;
# - short panel: a panel without a scroll bar: no wheel;
# - card row: a row of Place Component's options ("Placing options ..."),
#   which names no panel, is wheeled in the panel logged last (mitcad#7356).
#
# Usage: tools/check-ui-panel-reveal.sh [DIR]
#   its scratch files in DIR, overwritten by each run (default
#   build/ui-panel-reveal-self-test). The runs keep their failed logs in
#   DIR's kept/ (MITCAD_UI_LOG_DIR), so that none is left in /tmp.
set -u

ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
WORK=${1:-$ROOT/build/ui-panel-reveal-self-test}
mkdir -p "$WORK/bin" "$WORK/kept" || exit 2
WORK=$(cd "$WORK" && pwd)
failures=0

printf '#!/bin/sh\nexit 0\n' > "$WORK/bin/Xvfb"
cat > "$WORK/bin/xdotool" << 'EOF'
#!/usr/bin/env bash
# "key Pause": the app's answer to the sync key.
if [ "$1" = key ]; then
  echo "Sync $(($(grep -c '^Sync ' "$UI_LOG") + 1))" >> "$UI_LOG"
  exit 0
fi
# "mousemove x y [sleep s] click [--repeat n] [--delay ms] button".
[ "$1" = mousemove ] || exit 0
at_x=$2 at_y=$3 button=${!#} repeat=1
while [ "$#" -gt 1 ]; do
  [ "$1" = --repeat ] && repeat=$2
  shift
done
case $button in
  4 | 5)
    echo "wheel $button x$repeat at $at_x,$at_y" >> "$WORK/calls"
    at=$(cat "$WORK/scrolled")
    if [ "$button" = 5 ]; then to=$((at + NOTCH * repeat)); else to=$((at - NOTCH * repeat)); fi
    [ "$to" -gt "$LIMIT" ] && to=$LIMIT
    [ "$to" -lt 0 ] && to=0
    # At its end the panel logs nothing.
    [ "$to" = "$at" ] && exit 0
    echo "$to" > "$WORK/scrolled"
    {
      echo "$TEXT at 1176,$((PLACE - to))"
      echo "Panel Rectangular Pattern view y 196 to 677, scrolled $to of $LIMIT, bar at 1251,436"
    } >> "$UI_LOG"
    ;;
  *) echo "click $button at $at_x,$at_y" >> "$WORK/calls" ;;
esac
exit 0
EOF
chmod +x "$WORK/bin/Xvfb" "$WORK/bin/xdotool"

# The test script: the lines the app has logged, then the click.
cat > "$WORK/panel-reveal-child-test.sh" << 'EOF'
#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
source "$UI_TEST_LIB"
# The window's place on the screen (ui_start_app sets it).
X=100
Y=50
export UI_LOG
cat "$WORK/start.log" > "$UI_LOG"
ui_click_logged "$TEXT"
echo "went on after the step"
exit 0
EOF

BOX="Panel Rectangular Pattern input size_step_in_plane"

# run CASE NOTCH PLACE SCROLLED VIEW CALL...: a click on the box. NOTCH is how
# far a notch scrolls, PLACE the box's y in the window with the panel not
# scrolled, SCROLLED how far it is scrolled now, VIEW the end of the panel's
# logged view line (how far it goes, its scroll bar); the test must go on
# after exactly these wheel rounds and clicks.
run() {
  local case=$1 notch=$2 place=$3 scrolled=$4 view=$5 status want
  shift 5
  : > "$WORK/calls"
  echo "$scrolled" > "$WORK/scrolled"
  printf '%s\n' "$BOX at 1176,$((place - scrolled))" \
    "Panel Rectangular Pattern view y 196 to 677, scrolled $scrolled of $view" > "$WORK/start.log"
  env PATH="$WORK/bin:$PATH" TEXT="$BOX" NOTCH="$notch" PLACE="$place" LIMIT="${view%%,*}" WORK="$WORK" \
    UI_TEST_LIB="$ROOT/tools/ui-test-lib.sh" MITCAD_UI_LOG_DIR="$WORK/kept" DISPLAY= \
    bash "$WORK/panel-reveal-child-test.sh" > "$WORK/out" 2>&1
  status=$?
  want=$(printf '%s\n' "$@")
  if [ "$status" != 0 ] || ! grep -qF "went on after the step" "$WORK/out" ||
    [ "$(cat "$WORK/calls")" != "$want" ]; then
    echo "FAIL: $case: status $status, '$(tr '\n' '|' < "$WORK/calls")', not '$(tr '\n' '|' <<< "$want")'"
    cat "$WORK/out"
    failures=$((failures + 1))
  fi
}

# The wheel turns over the panel's scroll bar, 1251,436 in the window. The
# box is in the view from y 208 to 665.
SCROLLS="931, bar at 1251,436"
run below 60 700 0 "$SCROLLS" "wheel 5 x1 at 1351,486" "click 1 at 1276,690"
run far 60 1451 0 "$SCROLLS" "wheel 5 x1 at 1351,486" "wheel 5 x13 at 1351,486" "click 1 at 1276,661"
run above 60 500 840 "$SCROLLS" "wheel 4 x1 at 1351,486" "wheel 4 x9 at 1351,486" "click 1 at 1276,310"
run "long notch" 120 1451 0 "$SCROLLS" "wheel 5 x1 at 1351,486" "wheel 5 x6 at 1351,486" "click 1 at 1276,661"
run inside 60 600 0 "$SCROLLS" "click 1 at 1276,650"
run "short panel" 60 670 0 "0" "click 1 at 1276,720"
BOX="Placing options articles"
run "card row" 60 700 0 "$SCROLLS" "wheel 5 x1 at 1351,486" "click 1 at 1276,690"

if [ "$failures" != 0 ]; then
  echo "$failures check(s) failed"
  exit 1
fi
echo "ok   an input of a long panel is wheeled into its view in few rounds before a click"

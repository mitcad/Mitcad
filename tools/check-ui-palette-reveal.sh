#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# The Linux UI test library wheels a box of the Sketch Palette into the
# palette's view before it clicks it (mitcad#6078; the ctest
# repo.ui-palette-reveal). The app logs a box's place also when the palette
# has scrolled it away, and ui_click_logged clicked there: under the card's
# Finish Sketch row, where no box took the click. Checked without the app:
# a small script sources the library (tools/ui-test-lib.sh) with stand-ins
# for Xvfb and xdotool. The xdotool one plays the palette: it keeps how far
# the palette is scrolled, answers the sync key, scrolls 60 px per wheel
# notch over the view as far as the palette goes and logs the lines the app
# logs then, and notes each click. The view is 478 px high from y 196, as
# in the reported run, where the box's place was y 684:
#
# - below: the box under the view: wheeled down, then clicked in the view;
# - far: a box several notches down;
# - above: the box above the view: wheeled up;
# - inside: a box in the view is clicked at once, without the wheel;
# - grown: the view logged again higher, without a scroll: the last view
#   counts, no wheel;
# - edge: a box at the view's last pixels with the palette at its end is
#   clicked where it is;
# - stuck: a box outside the view of a palette that does not scroll ends
#   the test at its step, without a click;
# - other: a name that is no box (Palette Finish Sketch) is clicked where
#   it was logged, without the wheel.
#
# Usage: tools/check-ui-palette-reveal.sh [DIR]
#   its scratch files in DIR, overwritten by each run (default
#   build/ui-palette-reveal-self-test). The runs keep their failed logs in
#   DIR's kept/ (MITCAD_UI_LOG_DIR), so that none is left in /tmp.
set -u

ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
WORK=${1:-$ROOT/build/ui-palette-reveal-self-test}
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
# "mousemove x y [sleep s] click button".
[ "$1" = mousemove ] || exit 0
button=${!#}
case $button in
  4 | 5)
    echo "wheel $button at $2,$3" >> "$WORK/calls"
    at=$(cat "$WORK/scrolled")
    if [ "$button" = 5 ]; then to=$((at + 60)); else to=$((at - 60)); fi
    [ "$to" -gt "$LIMIT" ] && to=$LIMIT
    [ "$to" -lt 0 ] && to=0
    # At its end the palette logs nothing.
    [ "$to" = "$at" ] && exit 0
    echo "$to" > "$WORK/scrolled"
    {
      echo "Palette scrolled to $to of $LIMIT (view 478 high, palette $((478 + LIMIT)))"
      echo "Palette palette3dSketch at 1007,$((PLACE - to))"
      echo "Palette view at 980,196 size 274x478"
    } >> "$UI_LOG"
    ;;
  *) echo "click $button at $2,$3" >> "$WORK/calls" ;;
esac
exit 0
EOF
chmod +x "$WORK/bin/Xvfb" "$WORK/bin/xdotool"

# The test script: the lines the app has logged, then the click.
cat > "$WORK/palette-reveal-child-test.sh" << 'EOF'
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

fail() {
  echo "FAIL: $1"
  failures=$((failures + 1))
}

# run TEXT PLACE SCROLLED LIMIT LINE…: a click on TEXT. PLACE is the box's y
# in the window with the palette not scrolled, SCROLLED how far it is now,
# LIMIT how far it goes; the lines are the app's log before the click. The
# script's output in $WORK/out, its status in $status, the wheel's notches
# and the clicks in $WORK/calls.
status=0
run() {
  local text=$1 place=$2 scrolled=$3 limit=$4
  shift 4
  : > "$WORK/calls"
  echo "$scrolled" > "$WORK/scrolled"
  printf '%s\n' "$@" > "$WORK/start.log"
  env PATH="$WORK/bin:$PATH" TEXT="$text" PLACE="$place" LIMIT="$limit" WORK="$WORK" \
    UI_TEST_LIB="$ROOT/tools/ui-test-lib.sh" MITCAD_UI_LOG_DIR="$WORK/kept" DISPLAY= \
    bash "$WORK/palette-reveal-child-test.sh" > "$WORK/out" 2>&1
  status=$?
}

# expect_calls CASE LINE…: the test went on, after these notches and clicks.
expect_calls() {
  local case=$1 want
  shift
  want=$(printf '%s\n' "$@")
  [ "$status" = 0 ] || fail "$case: status $status, not 0 ($(grep -m1 "^FAIL" "$WORK/out"))"
  [ "$(cat "$WORK/calls")" = "$want" ] ||
    fail "$case: '$(tr '\n' '|' < "$WORK/calls")', not '$(tr '\n' '|' <<< "$want")'"
  grep -qF "went on after the step" "$WORK/out" || fail "$case: the test did not go on after the click"
}

BOX="Palette palette3dSketch"
VIEW="Palette view at 980,196 size 274x478"

# The wheel turns at the view's left edge and middle: 980 + 12, 196 + 239.
run "$BOX" 684 0 423 "$BOX at 1007,684" "$VIEW"
expect_calls below "wheel 5 at 1092,485" "click 1 at 1107,674"
run "$BOX" 810 0 423 "$BOX at 1007,810" "$VIEW"
expect_calls far "wheel 5 at 1092,485" "wheel 5 at 1092,485" "wheel 5 at 1092,485" "click 1 at 1107,680"
run "$BOX" 300 150 423 "$BOX at 1007,150" "$VIEW"
expect_calls above "wheel 4 at 1092,485" "click 1 at 1107,260"
run "$BOX" 625 0 423 "$BOX at 1007,625" "$VIEW"
expect_calls inside "click 1 at 1107,675"
run "$BOX" 684 0 423 "$BOX at 1007,684" "$VIEW" "Palette view at 980,196 size 274x530"
expect_calls grown "click 1 at 1107,734"
run "$BOX" 670 0 0 "$BOX at 1007,670" "$VIEW"
expect_calls edge "wheel 5 at 1092,485" "click 1 at 1107,720"
run "Palette Finish Sketch" 0 0 423 "Palette Finish Sketch at 1080,689" "$VIEW"
expect_calls other "click 1 at 1180,739"

run "$BOX" 684 0 0 "$BOX at 1007,684" "$VIEW"
[ "$status" = 1 ] || fail "stuck: status $status, not 1"
grep -qF "FAIL: the Sketch Palette did not scroll '$BOX' into its view" "$WORK/out" ||
  fail "stuck: no FAIL line naming the box"
! grep -qF "went on after the step" "$WORK/out" || fail "stuck: the test went on after the failed step"
! grep -q "^click " "$WORK/calls" || fail "stuck: clicked all the same ($(tr '\n' '|' < "$WORK/calls"))"

if [ "$failures" != 0 ]; then
  echo "$failures check(s) failed; the last case's output:"
  cat "$WORK/out"
  exit 1
fi
echo "ok   a Sketch Palette box is wheeled into the palette's view before a click"

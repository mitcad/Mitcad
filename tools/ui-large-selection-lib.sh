# SPDX-License-Identifier: MIT
# What the UI tests of a whole large design selected and cleared share
# (mitcad#1631): tools/ui-large-selection-test.sh (a design made for it),
# tools/ui-large-selection-nested-test.sh (nested repeated components),
# tools/ui-large-selection-reported-test.sh (the reported one) and
# tools/ui-large-selection-quarters-reported-test.sh (GitHub #1799); each
# declares this file in its "check-all sources" lines. Sourced after
# ui-test-lib.sh.

# expect_new_match regex description [seconds]: a line matching the
# extended regex in the log since the mark, within the time (default 30 s).
expect_new_match() {
  local i
  for i in $(seq 1 $((${3:-30} * 5))); do
    # (No pipeline into grep -q under pipefail: ui_expect_new.)
    grep -qE -- "$1" < <(tail -n +$((UI_MARK + 1)) "$UI_LOG") && { echo "ok   $2"; return; }
    sleep 0.2
  done
  ui_fail "$2: /$1/ not in the log since the mark"
}

# last_new regex: the last line since the mark that matches, cut to 160
# characters ("none" when there is none).
last_new() {
  local line
  line=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -E -- "$1" | tail -1 | cut -c1-160)
  echo "${line:-none}"
}

# timings: the selection's timings logged since the mark.
timings() {
  echo "     $(last_new '^Selected: ')"
  echo "     $(last_new '^Timing window pick: ')"
  echo "     $(last_new '^Selection timing: ')"
  echo "     $(last_new '^View highlights drawn: ')"
  echo "     $(last_new '^Selection through the bodies: ')"
}

# clear_of_cube x% y%: where a window towards the middle of the 3D view may
# start instead of that point ("x% y%"): the point itself, unless it lies in
# the square of the orientation cube, where a press takes the cube, its
# buttons or its axes and turns the view (mitcad#6178). The square is the one
# the app logged last ("Orientation cube place: ... shown at x,y WxH"), as a
# share of the height that is clear of it in one layout is on it in another:
# under a docked toolbar the view starts at the cube's top, in the Floating
# layout at the window's. Then the start is right below the square, at the
# same x, when at least half of the window's height is left there, else left
# of the square, at the same y. Whole percents, as ui_view_drag takes them.
clear_of_cube() {
  local area place vx vy vw vh cx cy cw ch px py below left gap=8
  area=$(grep -o "View area [0-9]* [0-9]* [0-9]* [0-9]*" "$UI_LOG" | tail -1)
  [ -n "$area" ] || ui_fail "the app did not log its view area"
  read -r _ _ vx vy vw vh <<< "$area"
  place=$(grep -oE '^Orientation cube place: .* shown at -?[0-9]+,-?[0-9]+ [0-9]+x[0-9]+' "$UI_LOG" | tail -1 |
    sed -E 's/.* shown at (-?[0-9]+),(-?[0-9]+) ([0-9]+)x([0-9]+)$/\1 \2 \3 \4/')
  [ -n "$place" ] || ui_fail "the app did not log the orientation cube's place"
  read -r cx cy cw ch <<< "$place"
  px=$((vx + vw * $1 / 100))
  py=$((vy + vh * $2 / 100))
  if [ "$px" -lt $((cx - gap)) ] || [ "$px" -ge $((cx + cw + gap)) ] ||
    [ "$py" -lt $((cy - gap)) ] || [ "$py" -ge $((cy + ch + gap)) ]; then
    echo "$1 $2"
    return
  fi
  # Rounded away from the square: below it up, left of it down.
  below=$((((cy + ch + gap - vy) * 100 + vh - 1) / vh))
  left=$(((cx - gap - vx) * 100 / vw))
  if [ $((2 * (50 - below))) -ge $((50 - $2)) ] && [ "$below" -lt 50 ]; then
    echo "$1 $below"
  elif [ "$left" -gt 50 ]; then
    echo "$left $2"
  else
    ui_fail "no place beside the orientation cube ($place) for a window from $1%,$2% of the view ($vx $vy $vw $vh)"
  fi
}

# select_all_and_clear what: a window over the whole view, then Esc; the
# timings of both printed.
select_all_and_clear() {
  ui_mark
  ui_step "window over $1"                 ui_view_drag 1 3 3 97 97
  expect_new_match "^Selected: [0-9]+ " "the window selected $1" 120
  expect_new_match "^Selection through the bodies: .*; [1-9][0-9]* copies, nothing meshed$"     "$1 drawn through the bodies, nothing meshed" 120
  ui_wait_idle
  ui_sync
  timings
  ui_mark
  ui_step "clear the selection (Esc)"      ui_key Escape
  ui_expect_new "Selected: nothing" "Esc cleared the selection" 60
  ui_sync
  timings
}

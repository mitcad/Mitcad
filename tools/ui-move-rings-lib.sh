# SPDX-License-Identifier: MIT
# Free Move's rings dragged round (mitcad#6118), for the tests that source
# ui-test-lib.sh first: ui-move-free-rings-test.sh on a design mitcad-cli
# makes, ui-move-free-rings-reported-test.sh on the reported one. This file
# is not a script. The test sets WORK, its folder.

# ring_path camera tx ty tz key cx cy scale degrees...: where a drag of the
# ring `key` (rx, ry or rz) goes on the screen. The first line is the press:
# the place on the ring's line farthest from the other rings' lines and from
# the arrows. Then a line for every 15 degrees or less along the ring to each
# of the angles in turn (from the press), and "sync" at each angle and at
# least every 90 degrees on the way. `camera` is "dx dy dz ux uy uz", the
# view's direction and its up; tx, ty and tz the arrows' directions "x y z";
# cx, cy the rings' centre on the screen. A ring's radius is 100 px and an
# arrow 130 px long (ManipulatorOverlay.cpp, sizeOf).
ring_path() {
  local camera=$1 tx=$2 ty=$3 tz=$4 key=$5 cx=$6 cy=$7 scale=$8
  shift 8
  awk -v camera="$camera" -v axes="$tx $ty $tz" -v key="$key" -v cx="$cx" -v cy="$cy" \
    -v scale="$scale" -v legs="$*" '
    # The point of ring r (1 to 3, about the arrow r) at an angle, from the
    # centre: PX, PY.
    function place(r, degrees,   a, b, angle) {
      a = r % 3 + 1; b = a % 3 + 1; angle = degrees * atan2(1, 1) / 45
      PX = 100 * scale * (cos(angle) * sx[a] + sin(angle) * sx[b])
      PY = 100 * scale * (cos(angle) * sy[a] + sin(angle) * sy[b])
    }
    # How far (x, y) is from the other rings and from the arrows.
    function clearance(ring, x, y,   r, i, d, least, length2) {
      least = 1e9
      for (r = 1; r <= 3; r++) {
        for (i = 0; r != ring && i < 360; i += 3) {
          place(r, i)
          d = sqrt((PX - x) ^ 2 + (PY - y) ^ 2)
          if (d < least) least = d
        }
        length2 = sqrt(sx[r] ^ 2 + sy[r] ^ 2)
        for (i = 0; length2 > 0.01 && i <= 130; i += 5) {
          d = sqrt((i * scale * sx[r] / length2 - x) ^ 2 + (i * scale * sy[r] / length2 - y) ^ 2)
          if (d < least) least = d
        }
      }
      return least
    }
    BEGIN {
      if (split(camera, c, " ") != 6 || split(axes, v, " ") != 9) exit 1
      # The view: its right is its direction x its up; y goes down.
      right[1] = c[2] * c[6] - c[3] * c[5]
      right[2] = c[3] * c[4] - c[1] * c[6]
      right[3] = c[1] * c[5] - c[2] * c[4]
      for (r = 1; r <= 3; r++) {
        sx[r] = 0; sy[r] = 0
        for (i = 1; i <= 3; i++) {
          sx[r] += v[3 * (r - 1) + i] * right[i]
          sy[r] -= v[3 * (r - 1) + i] * c[3 + i]
        }
      }
      ring = index("xyz", substr(key, 2))
      best = -1
      for (i = 0; i < 360; i += 5) {
        place(ring, i)
        d = clearance(ring, PX, PY)
        if (d > best) { best = d; from = i }
      }
      # Within reach of the ring, 12 px, and nearer to it than to the rest.
      if (best < 14 * scale) exit 1
      place(ring, from)
      start = sprintf("%.0f %.0f", cx + PX, cy + PY)
      print start
      n = split(legs, leg, " "); at = 0
      for (l = 1; l <= n; l++) {
        far = leg[l] - at; size = far < 0 ? -far : far
        steps = int(size / 15 + 0.999)
        for (i = 1; i <= steps; i++) {
          turn = at + far * i / steps
          place(ring, from + turn)
          # A whole turn ends on the very pixel of the press.
          if (i == steps && leg[l] % 360 == 0) print start
          else printf "%.0f %.0f\n", cx + PX, cy + PY
          if (i == steps || i % 6 == 0) print "sync"
        }
        at = leg[l]
      } }'
}

# ring_round command key degrees...: one held drag of a ring, pressed on its
# line clear of the other handles, along the ring to each of the angles in
# turn (from where it was pressed), then the release. Not by its knob: with
# the Y Angle at 0 the X and the Y ring's knobs lie on one place, seen from
# the default view, and a press there takes the X ring. The application
# joins the moves that wait for it, at worst all of them into one, and a
# turn of more than half a ring between two moves reads the other way round:
# the drag waits for it at least every 90 degrees (ring_path's "sync").
ring_round() {
  local command=$1 key=$2 centre cx cy camera path x y arrow
  local -a ways=() args=()
  shift 2
  centre=$(ui_logged_at "Ring centre $command $key") || ui_failed_within "$centre"
  read -r cx cy <<< "$centre"
  camera=$(sed -nE 's/^Camera direction ([^ ]+ [^ ]+ [^ ]+) up ([^ ]+ [^ ]+ [^ ]+) .*/\1 \2/p' "$UI_LOG" | tail -1)
  for arrow in tx ty tz; do
    ways+=("$(sed -nE "s#^Arrow direction $command $arrow: ([^,]+),([^,]+),([^,]+)\$#\\1 \\2 \\3#p" "$UI_LOG" | tail -1)")
  done
  path=$(ring_path "$camera" "${ways[@]}" "$key" "$cx" "$cy" "$UI_SCALE" "$@") ||
    ui_fail "no place of the $key ring clear of the other handles (camera $camera; arrows ${ways[*]})"
  read -r x y <<< "$path"
  ui_apart "$x" "$y"
  xdotool mousemove "$x" "$y" mousedown 1
  while read -r x y; do
    if [ "$x" = sync ]; then
      xdotool "${args[@]}"
      args=()
      ui_sync < /dev/null
    else
      args+=(mousemove "$x" "$y" sleep 0.016)
    fi
  done < <(tail -n +2 <<< "$path")
  xdotool mouseup 1
  ui_expect_new "Handle drag $command $key: " "$command: the press took the $key ring"
}

# y_ring_x_angles command: the X Angle (degrees) of each step of the Y
# ring's drag since the mark, a line each. The drag may change the X Angle
# alone, the Y Angle reading its start, 0: any other line is a swap to the
# other three angles that make the same turn.
y_ring_x_angles() {
  local lines swapped
  lines=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -F "Panel $1: the drag of ry to ")
  swapped=$(grep -vE ' to 0( deg|°) sets rx -?[0-9.]+( deg|°)$' <<< "$lines" | head -1)
  [ -z "$swapped" ] || ui_fail "$1: the Y ring's drag changed more than the X Angle: $swapped"
  sed -E 's/.* sets rx (-?[0-9.]+).*/\1/' <<< "$lines"
}

# y_ring_after_quarter_turn command: the Z Angle set to -90 deg, the other
# angles 0; then the Y ring dragged past 140 deg and back to where it
# began, and once all the way round. Each drag changes the X Angle alone;
# the first ends with it at 0, the second with it a whole turn on.
y_ring_after_quarter_turn() {
  local angles
  ui_mark
  ui_step "Z Angle -90"                  ui_type_in "Panel $1 input rz" "-90"
  ui_wait_idle
  ui_expect_log "Manipulator $1 ry at " "$1: the Y ring" > /dev/null
  ui_focus_main
  ui_mark
  ring_round "$1" ry 165 0
  ui_expect_new "Manipulator $1 ry dragged to " "$1: the Y ring turned there and back" 20
  ui_wait_idle
  angles=$(y_ring_x_angles "$1") || ui_failed_within "$angles"
  awk '{ a = $1 < 0 ? -$1 : $1; if (a > far) far = a; last = $1 }
    END { printf "%d steps, X Angle to %s deg and back to %s\n", NR, far, last; exit !(far >= 140 && last == 0) }' \
    <<< "$angles" > "$WORK/there-and-back" ||
    ui_fail "$1: the Y ring there and back: $(cat "$WORK/there-and-back")"
  echo "ok   $1: the Y ring there and back changes the X Angle alone ($(cat "$WORK/there-and-back"))"
  ui_focus_main
  ui_mark
  ring_round "$1" ry 360
  ui_expect_new "Manipulator $1 ry dragged to " "$1: the Y ring turned all the way round" 20
  ui_wait_idle
  angles=$(y_ring_x_angles "$1") || ui_failed_within "$angles"
  awk '{ last = $1 } END { exit !(last == 360 || last == -360) }' <<< "$angles" ||
    ui_fail "$1: after a whole turn of the Y ring the X Angle reads $(tail -1 <<< "$angles") deg"
  echo "ok   $1: a whole turn of the Y ring leaves the Y Angle at 0 and the Z Angle at -90 deg"
}

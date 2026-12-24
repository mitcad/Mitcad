#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/view/OrbitTurn.hpp app/view/Navigation.hpp
# check-all sources: app/view/NavigationPreferences.hpp app/view/ViewController.cpp
# The orbit style (mitcad#5956, GitHub mitcad/Mitcad#1845; `view/orbitStyle`)
# with the default mouse mapping (Shift + middle drag orbits), the app
# started once with each style:
#   - Free, Turntable (Z stays up), Trackball Classic, Trackball and Rounded
#     Arcball: a horizontal orbit drag in the middle of the view turns the
#     view (its direction changes); a style other than Free is logged as the
#     view takes it ("View orbit style: <id>");
#   - a closed square drag (right, down, left, up back to the press): Free
#     and Turntable give the view back as it was (both turn the view at the
#     press by the pointer's offset from the press); Trackball Classic,
#     Trackball and Rounded Arcball turn move by move, so the view ends
#     turned (Trackball Classic: rolled about its line of sight);
#   - Turntable keeps Z up: after its drags the camera's up vector has no
#     sideways tilt (it lies in the vertical plane through the direction).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-orbit-style-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

ROOT=$(cd "$(dirname "$0")/.." && pwd)
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-orbit-style.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT

cat > "$WORK/block.json" << 'EOF'
[{"cmd": "add_feature", "def": {"type": "box", "plane": {"type": "origin", "plane": "xy"},
  "corner": [0, 0], "length": 60, "width": 40, "height": 20, "operation": "new_body"}}]
EOF
"$CLI" run "$WORK/block.json" --save "$WORK/block.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

# camera: the last camera line logged, as "dx dy dz ux uy uz".
camera() {
  grep -o 'Camera direction [-0-9.]* [-0-9.]* [-0-9.]* up [-0-9.]* [-0-9.]* [-0-9.]*' "$UI_LOG" | tail -1 |
    awk '{print $3, $4, $5, $7, $8, $9}'
}

# settled_camera: the last camera line once no new one came for a second.
settled_camera() {
  local last now same=0
  last=$(camera)
  for _ in $(seq 1 40); do
    ui_sync
    sleep 0.25
    now=$(camera)
    if [ "$now" = "$last" ]; then
      same=$((same + 1))
      [ "$same" -ge 4 ] && break
    else
      same=0
      last=$now
    fi
  done
  echo "$last"
}

# orbit_path x% y% x% y% ...: a Shift + middle drag in the view (an orbit in
# the default mapping) through the points given, in percent of the view,
# five moves between each two.
orbit_path() {
  local at i fx fy tx ty
  fx=$1 fy=$2
  shift 2
  at=$(ui_view_at "$fx" "$fy") || ui_failed_within "$at"
  ui_apart $at
  xdotool mousemove $at keydown shift mousedown 2
  while [ $# -ge 2 ]; do
    tx=$1 ty=$2
    shift 2
    for i in 1 2 3 4 5; do
      xdotool mousemove $(ui_view_at $((fx + (tx - fx) * i / 5)) $((fy + (ty - fy) * i / 5)))
      sleep 0.04
    done
    fx=$tx fy=$ty
  done
  xdotool mouseup 2 keyup shift
}

# compare before after: "same" when every component moved less than 0.003,
# "moved" otherwise; then whether the direction changed ("turned"/"kept").
compare() {
  awk -v a="$1" -v b="$2" 'BEGIN {
    split(a, p, " "); split(b, q, " ");
    moved = 0; turned = 0;
    for (i = 1; i <= 6; i++) { d = p[i] - q[i]; if (d < 0) d = -d; if (d > 0.003) moved = 1;
      if (i <= 3 && d > 0.003) turned = 1 }
    printf "%s %s\n", (moved ? "moved" : "same"), (turned ? "turned" : "kept")
  }'
}

# tilt camera: the up vector's share across the vertical plane through the
# direction (0 while Z is up: the up vector, the direction and Z in a plane).
tilt() {
  awk -v a="$1" 'BEGIN {
    split(a, p, " ");
    nx = p[2]; ny = -p[1];                # Z x direction: horizontal, across the view
    n = sqrt(nx * nx + ny * ny); if (n < 1e-9) { print 0; exit }
    t = (p[4] * nx + p[5] * ny) / n; if (t < 0) t = -t; printf "%.3f\n", t
  }'
}

mkdir -p "$UI_CONFIG/Mitcad"
touch "$UI_CONFIG/Mitcad/Mitcad.conf"
cp "$UI_CONFIG/Mitcad/Mitcad.conf" "$WORK/base.conf"

ui_start_display
for style in free turntable trackballClassic trackball roundedArcball; do
  echo "--- Orbit style $style"
  cp "$WORK/base.conf" "$UI_CONFIG/Mitcad/Mitcad.conf"
  printf '\n[view]\norbitStyle=%s\n' "$style" >> "$UI_CONFIG/Mitcad/Mitcad.conf"
  ui_start_app --open "$WORK/block.mitcad"
  ui_expect_log "Opened $WORK/block.mitcad" "the block opened ($style)"
  if [ "$style" != free ]; then
    ui_expect_log "View orbit style: $style" "the view takes the orbit style $style"
  fi
  ui_step "fit (F6)"                       ui_key F6
  BEFORE=$(settled_camera)
  [ -n "$BEFORE" ] || ui_fail "no camera line logged ($style)"
  echo "ok   camera before: $BEFORE"

  ui_step "Shift + middle drag to the right" orbit_path 40 50 60 50
  AFTER=$(settled_camera)
  read -r MOVED TURN <<< "$(compare "$BEFORE" "$AFTER")"
  [ "$TURN" = turned ] || ui_fail "$style: the horizontal drag did not orbit ($BEFORE -> $AFTER)"
  echo "ok   $style: the horizontal drag orbits ($AFTER)"
  BEFORE=$AFTER

  ui_step "Shift + middle drag round a square" orbit_path 46 45 54 45 54 55 46 55 46 45
  AFTER=$(settled_camera)
  read -r MOVED TURN <<< "$(compare "$BEFORE" "$AFTER")"
  case $style in
  free | turntable)
    [ "$MOVED" = same ] || ui_fail "$style: the square drag did not give the view back ($BEFORE -> $AFTER)"
    echo "ok   $style: the square drag gives the view back"
    ;;
  *)
    [ "$MOVED" = moved ] || ui_fail "$style: the square drag left the view as it was ($BEFORE -> $AFTER)"
    echo "ok   $style: the square drag leaves the view turned ($AFTER)"
    ;;
  esac
  if [ "$style" = turntable ]; then
    TILT=$(tilt "$AFTER")
    awk -v v="$TILT" 'BEGIN { exit !(v < 0.01) }' || ui_fail "turntable: Z did not stay up (tilt $TILT; $AFTER)"
    echo "ok   turntable: Z stays up"
  fi
  ui_crashed && ui_fail "the application crashed ($style)"
  ui_stop_app
done

ui_finish "UI orbit styles turn the view as their tooltips say"

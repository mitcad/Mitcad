#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/view/OrbitRoll.hpp app/view/Navigation.hpp
# check-all sources: app/view/NavigationPreferences.hpp
# Roll near the edge (mitcad#5006, GitHub mitcad/Mitcad#1650), with the
# setting on (`view/orbitEdgeRoll`) and the default mouse mapping (Shift +
# middle drag orbits):
#   - an orbit drag pressed near the right edge of the 3D view and moving
#     down rolls the view clockwise: the camera's direction stays, its up
#     vector turns towards the view's left (the content turns clockwise);
#   - an orbit drag pressed in the middle of the view orbits as before: the
#     direction turns, no roll is logged;
#   - with Constrained orbit on (the app started again with it), the same
#     edge drag orbits with Z up and does not roll.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-orbit-edge-roll-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

ROOT=$(cd "$(dirname "$0")/.." && pwd)
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-orbit-edge-roll.XXXXXX") || exit 2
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

# rested_camera before: waits for a camera line other than `before` and
# prints it.
rested_camera() {
  local now
  for _ in $(seq 1 50); do
    ui_sync
    now=$(camera)
    [ -n "$now" ] && [ "$now" != "$1" ] && { echo "$now"; return 0; }
    sleep 0.1
  done
  echo "$1"
}

# orbit_drag from-x% from-y% to-x% to-y%: a Shift + middle drag in the view
# (an orbit in the default mapping), in ten steps.
orbit_drag() {
  local i at
  at=$(ui_view_at "$1" "$2") || ui_failed_within "$at"
  ui_apart $at
  xdotool mousemove $at keydown shift mousedown 2
  for i in $(seq 1 10); do
    xdotool mousemove $(ui_view_at $(($1 + ($3 - $1) * i / 10)) $(($2 + ($4 - $2) * i / 10)))
    sleep 0.05
  done
  xdotool mouseup 2 keyup shift
}

# compare before after: "same|turned" for the direction, then the up
# vector's component along the old view's right (direction x old up):
# negative when the up vector turned to the left, the view clockwise.
compare() {
  awk -v a="$1" -v b="$2" 'BEGIN {
    split(a, p, " "); split(b, q, " ");
    moved = 0;
    for (i = 1; i <= 3; i++) { d = p[i] - q[i]; if (d < 0) d = -d; if (d > 0.002) moved = 1 }
    rx = p[2] * p[6] - p[3] * p[5]; ry = p[3] * p[4] - p[1] * p[6]; rz = p[1] * p[5] - p[2] * p[4];
    printf "%s %.3f\n", (moved ? "turned" : "same"), q[4] * rx + q[5] * ry + q[6] * rz
  }'
}

mkdir -p "$UI_CONFIG/Mitcad"
printf '\n[view]\norbitEdgeRoll=true\n' >> "$UI_CONFIG/Mitcad/Mitcad.conf"

ui_start_display
ui_start_app --open "$WORK/block.mitcad"
ui_expect_log "Opened $WORK/block.mitcad" "the block opened"
ui_step "fit (F6)"                         ui_key F6
ui_sync
BEFORE=$(rested_camera "")
[ -n "$BEFORE" ] || ui_fail "no camera line logged"
echo "ok   camera before: $BEFORE"

echo "--- An orbit drag pressed near the right edge, moving down"
ui_mark
ui_step "Shift + middle drag down the right edge" orbit_drag 96 45 96 70
ui_expect_new "View orbit rolls: pressed near the edge" "the drag rolls"
AFTER=$(rested_camera "$BEFORE")
read -r TURN UP_RIGHT <<< "$(compare "$BEFORE" "$AFTER")"
[ "$AFTER" != "$BEFORE" ] || ui_fail "the edge drag did not move the camera"
[ "$TURN" = same ] || ui_fail "the edge drag turned the direction ($BEFORE -> $AFTER)"
awk -v v="$UP_RIGHT" 'BEGIN { exit !(v < -0.05) }' ||
  ui_fail "the view did not roll clockwise (up along the old right $UP_RIGHT; $BEFORE -> $AFTER)"
echo "ok   rolled clockwise: the direction stays, the up vector turned left ($AFTER)"
BEFORE=$AFTER

echo "--- An orbit drag pressed in the middle"
ui_mark
ui_step "Shift + middle drag in the middle" orbit_drag 45 50 60 50
AFTER=$(rested_camera "$BEFORE")
read -r TURN _ <<< "$(compare "$BEFORE" "$AFTER")"
[ "$TURN" = turned ] || ui_fail "the drag in the middle did not orbit ($BEFORE -> $AFTER)"
if tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -qF "View orbit rolls"; then
  ui_fail "the drag in the middle rolled"
fi
echo "ok   the drag in the middle orbits ($AFTER)"

echo "--- Constrained orbit on: the edge drag orbits"
ui_stop_app
printf '\n[view]\nconstrainedOrbit=true\n' >> "$UI_CONFIG/Mitcad/Mitcad.conf"
ui_start_app --open "$WORK/block.mitcad"
ui_expect_log "Opened $WORK/block.mitcad" "the block opened again"
ui_step "fit (F6)"                         ui_key F6
ui_sync
BEFORE=$(rested_camera "")
[ -n "$BEFORE" ] || ui_fail "no camera line logged after the restart"
ui_mark
ui_step "Shift + middle drag down the right edge" orbit_drag 96 45 96 70
AFTER=$(rested_camera "$BEFORE")
read -r TURN _ <<< "$(compare "$BEFORE" "$AFTER")"
[ "$TURN" = turned ] || ui_fail "with Constrained orbit the edge drag did not orbit ($BEFORE -> $AFTER)"
if tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -qF "View orbit rolls"; then
  ui_fail "with Constrained orbit the edge drag rolled"
fi
echo "ok   with Constrained orbit the edge drag orbits ($AFTER)"
ui_crashed && ui_fail "the application crashed"

ui_finish "UI orbit drag near the edge rolls the view"

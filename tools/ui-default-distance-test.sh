#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/DefaultDistance.cpp app/framework/CommandSession.cpp app/framework/RememberedValues.cpp
# check-all sources: app/commands/ExtrudeCommands.cpp app/commands/FilletCommands.cpp app/commands/FaceCommands.cpp
# check-all sources: app/commands/ConstructCommands.cpp tools/cli
# check-all sources: tools/ui-scripts/extrude-start-default.mitcad-ui tools/ui-scripts/extrude-start-default.json
# Preferences › General › Default distance (mitcad#3245, GitHub
# mitcad/Mitcad#854), through the real UI, the setting written into the
# run's own settings as Preferences keeps it (panels/defaultDistance, a
# length with its unit: 0.5 in):
#   - In the Floating and the Docked layout, a design in mm: new Extrude,
#     Press Pull, Chamfer, Offset Face and Offset Plane panels start their
#     Distance at 12.7 mm, the same length; editing the extrusion loads its
#     own 20 mm.
#   - After a restart, a design in inches: Offset Face and Chamfer start at
#     0.5 in.
#   - With remembered values on and a remembered Chamfer distance of 3 mm:
#     the default distance comes first; set to 0 (Off), Extrude starts at
#     0 mm again and Chamfer at its remembered 3 mm.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-default-distance-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
WORK=$(mktemp -d /tmp/mitcad-ui-default-distance.XXXXXX)
trap 'ui_cleanup; rm -rf "$WORK"' EXIT
R='r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}'

# A 60 x 40 x 20 block extruded from a sketch (Extrude1) and a second
# sketch with a free rectangle beside it, for a new Extrude.
cat > "$WORK/block.json" << EOF
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 60, "height": 40},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": "$R"}],
    "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [80, 0], "width": 20, "height": 20}
]
EOF
"$CLI" run "$WORK/block.json" --save "$WORK/block.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }
# The same design in inches: its unit set after the block, which keeps its
# size in mm.
sed 's/^]$/  ,{"cmd": "set_units", "length": "in"}\n]/' "$WORK/block.json" > "$WORK/block-inch.json"
"$CLI" run "$WORK/block-inch.json" --save "$WORK/block-inch.mitcad" > "$WORK/cli-inch.log" 2>&1 ||
  { cat "$WORK/cli-inch.log"; ui_fail "mitcad-cli (inches)"; }

CONF=$UI_CONFIG/Mitcad/Mitcad.conf
mkdir -p "$UI_CONFIG/Mitcad"
# A Chamfer distance of 3 mm kept by an earlier OK (mitcad#1028), read only
# while remembered values are on.
printf '[commands]\nsolid.chamfer\\distance=3 mm\n\n[panels]\ndefaultDistance=0.5 in\n' >> "$CONF"

# default_distance text: the kept default distance, as Preferences keeps it,
# for the next start.
default_distance() {
  sed -i "s/^defaultDistance=.*/defaultDistance=$1/" "$CONF"
  grep -qx "defaultDistance=$1" "$CONF" || ui_fail "the default distance $1 not in the settings"
}

# opened command field text description: the command's panel opens with
# its Distance field at the text, which the default distance gave it, then
# Esc cancels it.
opened() {
  ui_mark
  ui_step "$1 (search)"                    ui_command "$1"
  ui_expect_new "Panel $1 $2: default distance $3" "$4: the default distance"
  ui_expect_new "$1 Distance: $3 = " "$4: the panel's Distance"
  cancel "$1"
}

# cancel command: Esc ends the command's panel.
cancel() {
  ui_wait_idle
  ui_focus_main
  ui_mark
  ui_step "cancel (Esc)"                   ui_key Escape
  ui_expect_new "Command $1 cancelled" "$1 cancelled"
}

# metric_round [app arguments]: the five commands in a design in mm.
metric_round() {
  ui_start_app --open "$WORK/block.mitcad" "$@"
  ui_step "fit (F6)"                       ui_key F6
  opened "Extrude" distance "12.7 mm" "Extrude"
  opened "Press Pull" distance "12.7 mm" "Press Pull"
  opened "Chamfer" distance "12.7 mm" "Chamfer"
  opened "Offset Face" distance "12.7 mm" "Offset Face"
  opened "Offset Plane" distance "12.7 mm" "Offset Plane"

  echo "--- Editing the extrusion keeps its own distance"
  ui_double_click_expect "Timeline Extrude1" " with Extrude" "editing Extrude1"
  ui_expect_new "Extrude Distance: 20" "the saved 20 mm in the panel"
  tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -q "Panel Extrude distance: default distance" &&
    ui_fail "the edit started at the default distance"
  echo "ok   no default distance in the edit"
  cancel "Extrude"
  grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"
  ui_stop_app
}

ui_start_display

echo "=== A design in mm, Floating"
metric_round --chrome=floating
echo "=== A design in mm, Docked"
metric_round

echo "=== After a restart, a design in inches"
ui_start_app --open "$WORK/block-inch.mitcad"
ui_step "fit (F6)"                         ui_key F6
opened "Offset Face" distance "0.5 in" "Offset Face in inches"
opened "Chamfer" distance "0.5 in" "Chamfer in inches"
ui_stop_app

echo "=== Ahead of a remembered value; Off gives it back"
export MITCAD_REMEMBER_PANEL_VALUES=1
ui_start_app --open "$WORK/block.mitcad"
ui_step "fit (F6)"                         ui_key F6
opened "Chamfer" distance "12.7 mm" "Chamfer with a remembered 3 mm"
grep -q "Panel Chamfer distance: remembered" "$UI_LOG" && ui_fail "the remembered distance came first"
echo "ok   the default distance ahead of the remembered one"
ui_stop_app
default_distance "0 mm"
ui_start_app --open "$WORK/block.mitcad"
ui_step "fit (F6)"                         ui_key F6
ui_mark
ui_step "chamfer (search)"                 ui_command "Chamfer"
ui_expect_new "Panel Chamfer distance: remembered 3 mm" "Off: the remembered 3 mm"
ui_expect_new "Chamfer Distance: 3 mm = " "the panel's Distance is 3 mm"
cancel "Chamfer"
ui_mark
ui_step "extrude (search)"                 ui_command "Extrude"
ui_expect_new "Extrude Distance: 0 mm = " "Off: Extrude starts at zero"
cancel "Extrude"
grep -q ": default distance" "$UI_LOG" && ui_fail "a default distance while it is Off"
echo "ok   no default distance while it is Off"
grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"
ui_stop_app
export MITCAD_REMEMBER_PANEL_VALUES=0

here=$(cd "$(dirname "$0")" && pwd)
"$CLI" run "$here/ui-scripts/extrude-start-default.json" --save "$WORK/start-offset.mitcad" \
  > "$WORK/cli-start-offset.log" 2>&1 || { cat "$WORK/cli-start-offset.log"; exit 1; }
for layout in floating docked; do
  echo "=== Extrude's start Offset, $layout"
  MITCAD_TEST_INPUT=$here/ui-scripts/extrude-start-default.mitcad-ui MITCAD_TEST_STEP_MS=100 \
    ui_start_app --ui=qt --no-mcp --chrome="$layout" --open "$WORK/start-offset.mitcad"
  for _ in $(seq 1 1500); do
    kill -0 "$UI_RUNNER" 2>/dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2>/dev/null && { ui_fail "start Offset driver timed out ($layout)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  # ui_expect_log matches fixed text here, not a pattern: no '^' anchor.
  ui_expect_log 'TestDriver: done' "start Offset driver completed ($layout)"
done
ui_finish "UI default distance test"

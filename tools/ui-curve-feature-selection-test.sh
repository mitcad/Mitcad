#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindow.cpp app/OcctViewer.cpp app/framework/Selection.cpp
# check-all sources: app/browser/BrowserPanel.cpp app/browser/DocumentSnapshot.hpp tools/cli
# A curve feature selected on its Browser row with no command open
# (mitcad#3074, GitHub mitcad/Mitcad#1080), through the real UI: the
# selection keeps it, and the view draws its curve as a selected line
# where the view shows the curve.
#   - A Helix Curve of a component placed 60 mm along X: selected, its
#     curve highlighted about x = 60 as a selected line (wider than a plain
#     edge); Escape clears it and its highlight.
#   - A Helix Curve of the root: highlighted about the origin; with it
#     selected, Pipe starts with it as its path.
#   - An Isoparametric Curve (another curve feature): highlighted where its
#     circle is.
#   - Ordinary solid features picked on the timeline as before: a cylinder
#     joined to a body (no body of its own) highlights the faces it made;
#     a cylinder that made a body selects its body.
#   - A plane and a sketch of a component that Remove Component took out
#     (mitcad#8216) are not drawn at the design's origin.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-curve-feature-selection-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
WORK=$(mktemp -d /tmp/mitcad-ui-curve-feature-selection.XXXXXX)
FILE=$WORK/curves.mitcad
trap 'ui_cleanup; rm -rf "$WORK"' EXIT

# expect_place "kind owner" x y z description: the newest "View highlight
# places:" line has the highlight "<kind> <owner>... at x,y,z" within 1 mm
# of the point (the middle of the curve's bounding box).
expect_place() {
  local line at
  line=$(grep "View highlight places: " "$UI_LOG" | tail -1)
  at=$(printf '%s\n' "$line" | sed 's/^.*View highlight places: //' | tr ';' '\n' |
    grep -F -- "$1 " | head -1 | sed -n 's/.* at \([-0-9.]*,[-0-9.]*,[-0-9.]*\)$/\1/p')
  [ -n "$at" ] || ui_fail "$5: no highlight of '$1' logged: $line"
  awk -v at="$at" -v x="$2" -v y="$3" -v z="$4" 'BEGIN {
    split(at, p, ",")
    d = (p[1] - x) ^ 2 + (p[2] - y) ^ 2 + (p[3] - z) ^ 2
    exit d <= 1.0 ? 0 : 1
  }' || ui_fail "$5: '$1' highlighted at $at, expected $2,$3,$4"
  echo "ok   $5 ($at)"
}

# expect_line description: the newest "View highlight line:" since the mark
# is a curve feature's, drawn wider than a plain edge (as a selected edge).
expect_line() {
  local line
  line=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -E '^View highlight line: ' | tail -1)
  [ -n "$line" ] || ui_fail "$1: no highlight line logged"
  if [[ $line =~ ^View\ highlight\ line:\ feature\ ([0-9.]+)\ px\ .*\;\ plain\ edges\ ([0-9.]+)\ px$ ]]; then
    awk -v d="${BASH_REMATCH[1]}" -v p="${BASH_REMATCH[2]}" 'BEGIN { exit !(d > p) }' ||
      ui_fail "$1: drawn ${BASH_REMATCH[1]} px, not wider than a plain edge (${BASH_REMATCH[2]} px)"
    echo "ok   $1: $line"
  else
    ui_fail "$1: not a feature's selected line: $line"
  fi
}

# expect_cleared description: within 6 s the newest "View highlight
# places:" line is "none" (a cancelled command may already have left the
# selection empty, so no new line need come).
expect_cleared() {
  local line
  for _ in $(seq 1 30); do
    line=$(grep "View highlight places: " "$UI_LOG" | tail -1)
    [[ $line == *"View highlight places: none" ]] && { echo "ok   $1"; return; }
    sleep 0.2
  done
  ui_fail "$1: the newest highlight places are '$line'"
}

# Spring:1 (O1, C1) placed at x = 60: Cylinder1 (F1, the body Spring) 20
# mm diameter, 20 high about the component's Z axis; HelixCurve1 (F2) on
# its side, 4 turns of 5 from (10, 0, 0) up to (10, 0, 20) in the
# component.
# The root: Cylinder2 (F3, Body1) the same about the design's Z axis,
# HelixCurve2 (F4) on its side the same; IsoparametricCurve1 (F5) the circle
# a quarter of the way up its side (radius 10 at z = 5); Cylinder3 (F6) a
# 10 mm boss 10 high on Cylinder2's top, joined to Body1: its side and top.
cat > "$WORK/model.json" << 'EOF'
[
  {"cmd": "create_component", "name": "Spring", "transform": {"translation": [60, 0, 0]}},
  {"cmd": "add_feature", "def": {"type": "cylinder", "plane": {"type": "origin", "plane": "xy"},
    "center": [0, 0], "diameter": 20, "height": 20, "operation": "new_body"}},
  {"cmd": "add_feature", "def": {"type": "helix_curve", "axis": {"body": "F1.b0", "face": "F1:side0"},
    "pitch": 5, "revolutions": 4}},
  {"cmd": "activate_component", "component": "Root"},
  {"cmd": "add_feature", "def": {"type": "cylinder", "plane": {"type": "origin", "plane": "xy"},
    "center": [0, 0], "diameter": 20, "height": 20, "operation": "new_body"}},
  {"cmd": "add_feature", "def": {"type": "helix_curve", "axis": {"body": "F3.b0", "face": "F3:side0"},
    "pitch": 5, "revolutions": 4}},
  {"cmd": "add_feature", "def": {"type": "isoparametric_curve", "face": {"body": "F3.b0", "face": "F3:side0"},
    "direction": "v", "position": 0.25}},
  {"cmd": "add_feature", "def": {"type": "cylinder", "plane": {"body": "F3.b0", "face": "F3:top"},
    "center": [0, 0], "diameter": 10, "height": 10, "operation": "join", "participants": ["F3.b0"]}},
  {"cmd": "create_component", "name": "Gone", "transform": {"translation": [0, 90, 0]}},
  {"cmd": "add_feature", "def": {"type": "construction_plane",
    "definition": {"type": "offset", "plane": "xz", "distance": 30}}},
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F8", "corner": [30, 30], "width": 10, "height": 10},
  {"cmd": "activate_component", "component": "Root"},
  {"cmd": "remove_component", "occurrence": "Gone:1"}
]
EOF
"$CLI" run "$WORK/model.json" --save "$FILE" > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

ui_start_display
ui_start_app --open "$FILE"
ui_expect_log "Bodies shown: " "the bodies shown"
ui_expect_log "Construction shown: " "the curves drawn"
grep "Construction shown: " "$UI_LOG" | tail -1 | grep -qF "HelixCurve1 in O1" ||
  ui_fail "HelixCurve1 is not drawn in Spring:1"
echo "ok   HelixCurve1 drawn in Spring:1"
grep "Construction shown: " "$UI_LOG" | tail -1 | grep -q "Plane" &&
  ui_fail "the removed component's plane is drawn"
grep -q "Sketches shown: F" "$UI_LOG" && ui_fail "the removed component's sketch is drawn"
echo "ok   nothing of the removed component is drawn"
ui_step "fit (F6)"                         ui_key F6

echo "--- The placed component's Helix Curve, picked on its Browser row"
ui_step "reveal its row"                   ui_browser_reveal "Browser Root/Spring:1/Construction/HelixCurve1"
ui_mark
ui_step "click HelixCurve1's row"          ui_click_logged "Browser Root/Spring:1/Construction/HelixCurve1"
ui_expect_new "Selected: 1 feature [feature F2 in O1]" "the curve feature stays selected"
ui_expect_new "View highlight places: feature F2 in O1 at" "its highlight drawn"
expect_place "feature F2 in O1" 60 0 10 "highlighted on the placed curve (x = 60), not at the component's own place"
expect_line "drawn as a selected line"
ui_mark
ui_step "clear (Escape)"                   ui_key Escape
ui_expect_new "Selected: nothing" "the selection cleared"
expect_cleared "the highlight cleared"

echo "--- The root's Helix Curve, then Pipe along it"
ui_step "reveal its row"                   ui_browser_reveal "Browser Root/Construction/HelixCurve2"
ui_mark
ui_step "click HelixCurve2's row"          ui_click_logged "Browser Root/Construction/HelixCurve2"
ui_expect_new "Selected: 1 feature [feature F4]" "the curve feature stays selected"
ui_expect_new "View highlight places: feature F4 at" "its highlight drawn"
expect_place "feature F4" 0 0 10 "highlighted about the origin"
expect_line "drawn as a selected line"
ui_mark
ui_step "pipe (search)"                    ui_command "Pipe"
ui_expect_new "Pipe Path: 1 feature [feature F4]" "the selected curve taken as the path"
ui_step "cancel (Escape)"                  ui_key Escape
ui_expect_new "Command Pipe cancelled" "Pipe cancelled"
ui_mark
ui_step "clear (Escape)"                   ui_key Escape
expect_cleared "the highlight cleared"

echo "--- Another curve feature: the Isoparametric Curve"
ui_step "reveal its row"                   ui_browser_reveal "Browser Root/Construction/IsoparametricCurve1"
ui_mark
ui_step "click its row"                    ui_click_logged "Browser Root/Construction/IsoparametricCurve1"
ui_expect_new "Selected: 1 feature [feature F5]" "the curve feature stays selected"
ui_expect_new "View highlight places: feature F5 at" "its highlight drawn"
expect_place "feature F5" 0 0 5 "highlighted where its circle is"
expect_line "drawn as a selected line"
ui_mark
ui_step "clear (Escape)"                   ui_key Escape
expect_cleared "the highlight cleared"

echo "--- Ordinary solid features on the timeline, as before"
# A feature without a body of its own is selected as the faces it made
# (mitcad#28); one that made a body selects the body (featureItems).
ui_mark
ui_step "click Cylinder3"                  ui_click_logged "Timeline Cylinder3"
ui_expect_new "Selected: 1 feature [feature F6]" "the joined cylinder selected as a feature"
ui_expect_new "Feature faces highlighted: F6 " "its faces highlighted"
faces=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" | sed -n 's/^.*Feature faces highlighted: F6 \([0-9]*\)$/\1/p' | tail -1)
[ "${faces:-0}" -gt 0 ] || ui_fail "the joined cylinder highlights no faces (${faces:-none})"
echo "ok   the joined cylinder's $faces faces highlighted"
ui_mark
ui_step "clear (Escape)"                   ui_key Escape
ui_expect_new "Feature faces highlighted: none" "the faces' highlight cleared"
ui_mark
ui_step "click Cylinder2"                  ui_click_logged "Timeline Cylinder2"
ui_expect_new "Selected: 1 body [body F3.b0]" "the cylinder that made Body1 selects its body"
ui_mark
ui_step "clear (Escape)"                   ui_key Escape
ui_expect_new "Selected: nothing" "the selection cleared"

grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"
ui_finish "UI curve feature selection test"

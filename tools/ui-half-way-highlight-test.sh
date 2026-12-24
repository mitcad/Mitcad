#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/view/ViewLighting.cpp app/view/ViewLighting.hpp
# check-all sources: app/framework/AppTheme.cpp app/framework/Theme.cpp tools/cli
# The bodies' highlight in the modeling view (mitcad#4846, follow-up of
# mitcad#4698, GitHub mitcad/Mitcad#1630: "when rotating a part sideways,
# some faces become completely white") through the real UI, with the
# default lighting and the default appearance. Two blocks that mitcad-cli
# makes: the top face of the first (F1) is turned so that, seen from the
# Front view (orthographic), it faces the Main light's half-way vector
# (the light at -45° and 30°, the viewer at 0°: about 21° left of and 16°
# above the view direction); the top face of the second (F2) is turned 5°
# from it, as a small relief beside it would be. In the light theme and in
# the dark one (Brightness in Dark's default 75 %):
#   - F1's top face is not white: its darkest channel stays under 240
#     (OCCT's default material's highlight, before mitcad#4846, washed it
#     out to 255 in every channel for about 7° each way);
#   - F2's top face stays apart from it by a color distance of at least 6
#     (all three channels, as tools/ui-hover-test.sh measures; both were
#     white before).
# A folder as the argument keeps the view's pictures there
# (half-way-light.png, half-way-dark.png), for comparing the look.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-half-way-highlight-test.sh [picture folder]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
STATS="$here/ui-image-stats.py"
SHOTS=${1:-}
# The design and the screen dumps in build/ui-half-way-highlight/
# (overwritten by the next run).
WORK=$root/build/ui-half-way-highlight
mkdir -p "$WORK"
# Without the design locks of a run stopped while its design was open (mitcad#6030).
ui_clear_design_locks "$WORK"
trap 'ui_cleanup' EXIT
export MITCAD_LOG_ORIENTATION_CUBE=1
unset GTK_THEME MITCAD_TEST_COLOR_SCHEME
FACING='face F1.b0/F1:top'
TURNED='face F2.b0/F2:top'

# The Main light's half-way vector in the camera's frame (x right, y up, z
# to the viewer) is (-0.3410, 0.2784, 0.8979); seen from the Front view
# (looking along +y, z up) that is (-0.3410, -0.8979, 0.2784) in the
# design. F2's normal is it turned 5° about the planes' common x axis.
cat > "$WORK/blocks.json" << EOF
[
  {"cmd": "add_feature", "def": {"type": "box",
    "plane": {"origin": [0, 0, 0], "normal": [-0.3410, -0.8979, 0.2784], "x_axis": [0.9348, -0.3551, 0]},
    "corner": [0, 0], "length": 40, "width": 40, "height": 10, "operation": "new_body"}},
  {"cmd": "add_feature", "def": {"type": "box",
    "plane": {"origin": [46.74, -17.755, 0], "normal": [-0.3311, -0.8718, 0.3611], "x_axis": [0.9348, -0.3551, 0]},
    "corner": [0, 0], "length": 40, "width": 40, "height": 10, "operation": "new_body"}}
]
EOF
"$CLI" run "$WORK/blocks.json" --save "$WORK/blocks.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

# dump name: a dump of the screen.
dump() {
  ui_sync
  xwd -root -silent > "$WORK/$1.xwd" || ui_fail "no screenshot"
}

# mean name x y w h: the region's mean colour in the dump, "r g b".
mean() {
  python3 -c '
import importlib.util, sys
spec = importlib.util.spec_from_file_location("stats", sys.argv[1])
stats = importlib.util.module_from_spec(spec)
spec.loader.exec_module(stats)
rows = stats.region_rows(sys.argv[2], *[int(v) for v in sys.argv[3:7]])
pixels = [p for row in rows for p in row]
print(" ".join("%.1f" % (sum(p[i] for p in pixels) / len(pixels)) for i in range(3)))' \
    "$STATS" "$WORK/$1.xwd" "$2" "$3" "$4" "$5"
}

# look theme: the Front view fitted, the pick places of the two top faces
# (Fillet's Edges input logs them; cancelled), the pointer off the blocks;
# the faces' colors measured around those places.
look() {
  local fx fy tx ty facing turned verdict
  echo "--- The $1 theme"
  ui_mark
  ui_step "the orientation cube's front" ui_click_logged "Orientation cube front"
  ui_expect_new "Camera direction 0 1 0 " "seen from the front"
  ui_step "fit (F6)" ui_key F6
  ui_mark
  ui_step "fillet (F)" ui_key f
  ui_expect_new "Pick $FACING at" "the facing face's pick place is logged"
  ui_expect_new "Pick $TURNED at" "the turned face's pick place is logged"
  read -r fx fy <<< "$(ui_pick_at "$FACING")"
  read -r tx ty <<< "$(ui_pick_at "$TURNED")"
  ui_step "cancel (Esc)" ui_key Escape
  ui_step "pointer off the blocks" xdotool mousemove $(ui_view_at 3 50)
  dump "$1"
  [ -z "$SHOTS" ] || { mkdir -p "$SHOTS" && ui_capture "$SHOTS/half-way-$1.png"; }
  facing=$(mean "$1" $((fx - 5)) $((fy - 5)) 10 10)
  turned=$(mean "$1" $((tx - 5)) $((ty - 5)) 10 10)
  echo "     $1 theme: the face at the half-way vector $facing, the face turned 5° from it $turned"
  verdict=$(python3 -c '
import math, sys
facing = [float(v) for v in sys.argv[1].split()]
turned = [float(v) for v in sys.argv[2].split()]
apart = math.sqrt(sum((a - b) ** 2 for a, b in zip(facing, turned)))
if min(facing) >= 240:
    print("the face at the half-way vector is washed out to white (%s)" % sys.argv[1])
elif apart < 6:
    print("the face turned 5 degrees from it is only %.1f apart from it: no detail" % apart)
else:
    print("ok darkest channel %.0f, the turned face %.1f apart" % (min(facing), apart))' \
    "$facing" "$turned")
  [ "${verdict#ok }" != "$verdict" ] || ui_fail "$1 theme: $verdict"
  echo "ok   $1 theme: ${verdict#ok }"
}

ui_start_display
mkdir -p "$UI_CONFIG/Mitcad"
# The Theme Light, the view's background following it.
printf '[appearance]\ntheme=light\n\n' > "$UI_CONFIG/Mitcad/Mitcad.conf"
ui_start_app --open "$WORK/blocks.mitcad" --chrome=floating --no-native-dialogs
ui_expect_log "Theme: light (preference" "the light theme is taken"
ui_expect_log "Opened $WORK/blocks.mitcad" "the blocks opened"
# Without the layout grid, whose lines would cross the faces.
ui_step "hide the layout grid" ui_command "Layout Grid"
look light

ui_stop_app
# The Theme Dark, written afresh (mitcad#2196); no Brightness in Dark saved:
# its default, 75 %.
printf '[appearance]\ntheme=dark\n\n' > "$UI_CONFIG/Mitcad/Mitcad.conf"
ui_open_in_current_window
ui_start_app --open "$WORK/blocks.mitcad" --chrome=floating --no-native-dialogs
ui_expect_log "Theme: dark (preference" "the dark theme is taken"
ui_expect_log "View shaded brightness: 75%" "lit at Brightness in Dark's default"
ui_expect_log "Opened $WORK/blocks.mitcad" "the blocks opened"
ui_step "hide the layout grid" ui_command "Layout Grid"
look dark

ui_finish "the bodies' highlight at the Main light's half-way vector"

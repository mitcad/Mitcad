#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/view/TexturedBody.hpp app/OcctViewer.cpp app/browser/AppearanceDialog.cpp app/browser/AppearanceDialog.hpp
# check-all sources: app/render/CyclesRenderer.cpp app/render/RenderScene.cpp app/framework/Appearances.cpp core/model-base/src/appearance.rs
# A texture's tint (mitcad#3712, mitcad#3759) through the real UI, on a
# private Xvfb display: two equal boxes 300 x 150 x 200 mm side by side
# (F1.b0 left, F2.b0 right), both Wood - Cherry, made by mitcad-cli:
#   - The shaded view draws both with Cherry's texture, and where it shows
#     them their colours are alike (a control: the same faces, the same
#     light, each box its own part of the grain).
#   - Edit Appearances: New on Wood - Cherry makes its copy (its texture
#     kept, `based_on`), whose Tint (the field beside Base color while the
#     appearance has a texture) is typed as a walnut brown, #5c3d26 (the
#     reported [0.36, 0.24, 0.15]); the Appearance tool gives the copy to
#     the right box.
#   - The shaded view still draws the right box with the texture, now
#     clearly darker than the untinted Cherry on the left and still a warm
#     brown (red clearly above green and blue), not grey or black; the
#     left box keeps its colour.
#   - The rendered view sends the right box in the copy, draws every
#     texture image, and renders it darker than the Cherry too, warm (its
#     neutral reflection of the surroundings taken into account).
#   - The saved design keeps the tint in the copy's texture.
# The pictures (shaded-cherry.png, tint-dialog.png, shaded-tinted.png,
# rendered-tinted.png) stay in build/ui-texture-tint-pictures (UI_PICTURES),
# for the ticket; tools/ui-texture-tint-look.sh takes them with more render
# samples.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-texture-tint-test.sh
# check-all sources: tools/cli

set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
UI_APP=${UI_APP:-$(cd "$here/.." && pwd)/build/dev/app/mitcad}
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(dirname "$UI_APP")/../tools/cli/mitcad-cli}
ROOT=$(cd "$here/.." && pwd)
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-texture-tint.XXXXXX")
PICTURES=${UI_PICTURES:-$ROOT/build/ui-texture-tint-pictures}
mkdir -p "$PICTURES"
FILE=$WORK/boxes.mitcad
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_RENDER_SAMPLES=${UI_RENDER_SAMPLES:-16}

# Two boxes 300 long, 150 deep and 200 high, 500 mm apart along X so that
# the isometric view shows a wide gap between them; both Wood - Cherry,
# which the design names by its id only.
cat > "$WORK/model.json" << 'EOF'
[
  {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
    "length": 300, "width": 150, "height": 200, "operation": "new_body"}},
  {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [800, 0],
    "length": 300, "width": 150, "height": 200, "operation": "new_body"}},
  {"cmd": "set_body_appearance", "uid": "F1.b0", "appearance": "wood_cherry"},
  {"cmd": "set_body_appearance", "uid": "F2.b0", "appearance": "wood_cherry"}
]
EOF
"$CLI" run "$WORK/model.json" --save "$FILE" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

# view_region: the room no card covers (ui_free_area, mitcad#5991: the
# cards' pixels would count as the boxes'), in screen coordinates, and the
# orientation cube's square in it ("Orientation cube place: ... shown at
# x,y wxh", window coordinates), which colors leaves out: below the cube
# the room may be too short for the boxes.
view_region() {
  local free fx fy fw fh cube cx cy cw ch
  free=$(ui_free_area) || ui_fail "the app did not log its view area"
  read -r fx fy fw fh <<< "$free"
  cube=$(grep -o "^Orientation cube place: .* shown at [0-9]*,[0-9]* [0-9]*x[0-9]*" "$UI_LOG" | tail -1 |
    sed 's/.* shown at \([0-9]*\),\([0-9]*\) \([0-9]*\)x\([0-9]*\)$/\1 \2 \3 \4/')
  [ -n "$cube" ] || ui_fail "the app did not log the orientation cube's place"
  read -r cx cy cw ch <<< "$cube"
  echo $((X + fx + 10)) $((Y + fy + 10)) $((fw - 20)) $((fh - 20)) $((X + cx)) $((Y + cy)) "$cw" "$ch"
}

# shot name: a screen dump of the test display, and its picture; the
# pointer out of the view first, so that no body is highlighted.
shot() {
  xdotool mousemove $(ui_at 1 99)
  ui_sync
  sleep 1
  ui_sync
  xwd -root -silent > "$WORK/$1.xwd" || ui_fail "no screenshot"
  python3 "$here/xwd2png.py" "$WORK/$1.xwd" "$PICTURES/$1.png"
}

# colors mask pixels: JSON with the median colour and luminance of each
# box's pixels in the dump `pixels`, taken where the shaded dump `mask`
# shows an object, a few pixels inside its outline: left of the objects'
# widest gap the left box, right of it the right one.
colors() {
  python3 - "$here" "$WORK/$1.xwd" "$WORK/$2.xwd" $(view_region) << 'EOF'
import importlib.util, json, statistics, sys
spec = importlib.util.spec_from_file_location("stats", sys.argv[1] + "/ui-image-stats.py")
stats = importlib.util.module_from_spec(spec)
spec.loader.exec_module(stats)
region = [int(v) for v in sys.argv[4:8]]
cx, cy, cw, ch = [int(v) for v in sys.argv[8:12]]
# The orientation cube's square, with a margin, in the region's frame.
cube_x0, cube_y0 = cx - region[0] - 10, cy - region[1] - 10
cube_x1, cube_y1 = cube_x0 + cw + 20, cube_y0 + ch + 20
mask = {(x, y) for x, y in stats.object_mask(stats.region_rows(sys.argv[2], *region))
        if not (cube_x0 <= x < cube_x1 and cube_y0 <= y < cube_y1)}
rows = stats.region_rows(sys.argv[3], *region)
inside = {(x, y) for x, y in mask
          if all((x + dx, y + dy) in mask for dx in (-4, 0, 4) for dy in (-4, 0, 4))}
# The widest run of columns without an object between the two, of the
# columns with at least 20 pixels well inside objects (thin things, the
# view's text in its corner, the axes drop out).
counts = {}
for x, _ in inside:
    counts[x] = counts.get(x, 0) + 1
columns = sorted(x for x, n in counts.items() if n >= 20)
gap, split = 0, region[2] // 2
for a, b in zip(columns, columns[1:]):
    if b - a > gap:
        gap, split = b - a, (a + b) // 2
lum = lambda c: 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
result = {"gap": gap}
for side, keep in (("left", lambda x: x < split), ("right", lambda x: x >= split)):
    colours = [rows[y][x] for x, y in inside if keep(x) and counts.get(x, 0) >= 20]
    if not colours:
        result[side] = None
        continue
    result[side] = {"pixels": len(colours),
                    "median": [statistics.median(c[i] for c in colours) for i in range(3)],
                    "luminance": round(statistics.median(lum(c) for c in colours), 1)}
print(json.dumps(result))
EOF
}

# expect_colors json mode what [darker]: `alike` both boxes Cherry's colour
# (luminance within a quarter of each other, warm); `tinted` the right box
# clearly darker than the left one (below `darker`, default 0.6, of its
# luminance) and both warm (red at least 5 above green and 15 above blue:
# a grey or black box with a neutral reflection has its channels near each
# other), the right one not black. The rendered view adds the same neutral
# reflection of the surroundings to both boxes, which lifts the dark
# tinted brown more than the Cherry (bundle-dev-584: tinted [71, 49, 45],
# luminance 53, against Cherry's 96; the shaded view 22 against 71), so
# it is checked with 0.7: an untinted box measures about 1.
expect_colors() {
  local verdict
  verdict=$(python3 -c '
import json, sys
d, mode, darker = json.loads(sys.argv[1]), sys.argv[2], float(sys.argv[3])
left, right = d["left"], d["right"]
warm = lambda c: c["median"][0] >= c["median"][1] + 5 and c["median"][0] >= c["median"][2] + 15
if not left or not right or left["pixels"] < 2000 or right["pixels"] < 2000 or d["gap"] < 20:
    print("the boxes are not found apart in the view: %s" % d)
elif not warm(left):
    print("the untinted Cherry is not a warm brown: %s" % left["median"])
elif mode == "alike":
    a, b = left["luminance"], right["luminance"]
    if not warm(right) or abs(a - b) > 0.25 * max(a, b):
        print("the two Cherry boxes differ: %s and %s" % (left["median"], right["median"]))
    else:
        print("ok both Cherry: %s and %s" % (left["median"], right["median"]))
elif right["luminance"] > darker * left["luminance"]:
    print("the tinted box is not darker than the Cherry: %s against %s" % (right["median"], left["median"]))
elif not warm(right) or max(right["median"]) < 12:
    print("the tinted box is not a dark warm brown: %s" % right["median"])
else:
    print("ok tinted %s (luminance %s), Cherry %s (luminance %s)" % (
        right["median"], right["luminance"], left["median"], left["luminance"]))
' "$1" "$2" "${4:-0.6}")
  [ "${verdict#ok }" != "$verdict" ] || ui_fail "$3: $verdict"
  echo "ok   $3: ${verdict#ok }"
}

# expect_done description: the worker rendered all samples of the last
# view, and the view shows its last frame (no new frame for a second).
expect_done() {
  local view frames last
  for _ in $(seq 1 600); do
    view=$(grep -o "Render view [0-9]*: " "$UI_LOG" | tail -1 | tr -dc 0-9)
    [ -n "$view" ] && grep -qE "Render view $view: $MITCAD_RENDER_SAMPLES samples in" "$UI_LOG" && break
    ui_crashed && ui_fail "$1: the app crashed"
    sleep 0.2
  done
  grep -qE "Render view $view: $MITCAD_RENDER_SAMPLES samples in" "$UI_LOG" ||
    ui_fail "$1: view $view did not get its $MITCAD_RENDER_SAMPLES samples"
  last=-1
  for _ in $(seq 1 20); do
    frames=$(grep -cE "Render frame view $view " "$UI_LOG")
    [ "$frames" = "$last" ] && break
    last=$frames
    sleep 1
  done
  echo "ok   $1"
}

ui_start_display
ui_start_app --open "$FILE" --no-native-dialogs
ui_expect_log "Opened $FILE" "the boxes opened"
ui_expect_log "View textured body F1.b0: 1 textured looks" "the left box is drawn with Cherry's texture"
ui_expect_log "View textured body F2.b0: 1 textured looks" "the right box too"
ui_step "hide the layout grid" ui_command "Layout Grid"

echo "--- Both Cherry"
shot shaded-cherry
json=$(colors shaded-cherry shaded-cherry)
echo "     $json"
expect_colors "$json" alike "the shaded view shows both boxes in Cherry's colours"

echo "--- A copy of Wood - Cherry with a walnut tint"
ui_mark
ui_step "Edit Appearances (search)"     ui_command "Edit Appearances"
ui_expect_new "Appearances dialog opened" "the window opened"
ui_focus_dialog '^Appearances$'
ui_step "click the search field"        ui_click_logged "Appearances search"
ui_key ctrl+a
ui_step "type Wood - Cherry"            xdotool type --delay 40 -- "Wood - Cherry"
ui_expect_new "Appearances item wood_cherry at" "Wood - Cherry is in sight"
ui_step "select Wood - Cherry"          ui_click_logged "Appearances item wood_cherry"
ui_mark
ui_step "New"                           ui_click_logged "Appearances new"
ui_expect_new "Created appearance custom1 (Wood - Cherry Copy) from wood_cherry" "a copy of Cherry"
ui_expect_new "Appearances field tint at" "the copy has its texture, so the Tint field"
ui_focus_dialog '^Appearances$'
ui_mark
ui_step "click Tint"                    ui_click_logged "Appearances field tint"
ui_sync
ui_key ctrl+a
ui_step "type #5c3d26"                  xdotool type --delay 40 -- "#5c3d26"
ui_key Return
ui_expect_new "Appearance custom1 texture tint [[" "the texture's tint is set"
ui_expect_none -E "Appearance custom1 texture tint .* refused" "the tint is not refused"
shot tint-dialog
ui_step "Close"                         ui_click_logged "Appearances close"
ui_focus_main

echo "--- The copy on the right box"
ui_mark
ui_step "right-click Body2"             ui_click_logged "Browser Root/Bodies/Body2" 3
ui_step "Appearance > More..."          ui_menu_choose "Appearance" "More..."
ui_expect_new "Appearance tool for F2.b0" "the Appearance tool for the right box"
ui_step "the picker: the copy"          ui_picker_choose "Panel Appearance input value" "Appearance picker" "Wood - Cherry Copy"
ui_mark
ui_step "OK (Enter)"                    ui_key Return
ui_expect_new "Appearance custom1 for 1 body(ies)" "the copy is assigned"
ui_step "Escape (clear the selection)"  ui_key Escape
shot shaded-tinted
json=$(colors shaded-tinted shaded-tinted)
echo "     $json"
expect_colors "$json" tinted "the shaded view shows the tinted box darker than the Cherry"

echo "--- Rendered"
ui_mark
ui_step "View > Rendered" ui_command "Rendered"
ui_expect_new "Render worker ready: Cycles" "the worker runs Cycles" 30
ui_expect_new "Render body F1.b0: appearance wood_cherry" "the left box goes as Cherry"
ui_expect_new "Render body F2.b0: appearance custom1" "the right box goes as the tinted copy"
expect_done "the view rendered"
grep -q "texture image is not drawn" "$UI_LOG" && ui_fail "a texture image is not drawn"
echo "ok   every texture image is drawn"
shot rendered-tinted
json=$(colors shaded-tinted rendered-tinted)
echo "     $json"
expect_colors "$json" tinted "the rendered view shows the tinted box darker than the Cherry" 0.7
ui_step "leave the rendered view"       ui_command "Rendered"

echo "--- Saved"
ui_mark
ui_key ctrl+s
ui_expect_new "Saved $FILE" "saved"
python3 -c '
import json, sys
doc = json.load(open(sys.argv[1]))
copy = [a for a in doc["appearances"] if a["id"] == "custom1"]
assert copy, "no appearance custom1 in the file"
tint = copy[0].get("texture", {}).get("tint")
assert tint and all(abs(t - e) < 0.003 for t, e in zip(tint, (0.36, 0.24, 0.15))), "the tint is %s" % tint
bodies = {b["uid"]: b.get("appearance") for b in doc["bodies"]}
assert bodies == {"F1.b0": "wood_cherry", "F2.b0": "custom1"}, "the bodies have %s" % bodies
' "$FILE" || ui_fail "the saved design does not keep the tint"
echo "ok   the saved design keeps the copy's tint and the bodies' appearances"

ui_finish "texture tint (pictures in $PICTURES)"

#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/render
# check-all sources: app/framework/ViewHintPlace.hpp
# The rendered view's environment (mitcad#47, docs/rendering.md), through
# View > Render Environment on a white box and a clear glass sphere:
#   - The Dark Studio lights the box less than the Studio (its mean
#     brightness), over the same view background.
#   - A background colour shows around the bodies without a new render; the
#     environment as the background shows the dark studio there.
#   - An HDR image (.hdr, and .exr) made by the test lights the bodies and
#     is the background (orange, then green); one that cannot be read says
#     so over the view, and the studio lights the scene instead.
#   - Exposure brightens the image without a new render, and undo takes it
#     back; the settings are saved in the file.
#   - The message over the view (mitcad#3054) keeps in the view's free area:
#     16 px below the view's top in the Docked layout; in the Floating
#     layout below the rows floating over the view's top and between the
#     side insets ("View message at x,y WxH" against "Floating cards: ...
#     floating rows bottom N"), also after the window is resized.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-render-environment-test.sh [directory for screenshots]
# check-all sources: tools/cli tools/ui-render-lib.sh

UI_APP=${UI_APP:-$(cd "$(dirname "$0")/.." && pwd)/build/dev/app/mitcad}
BUILD_DIR=$(cd "$(dirname "$UI_APP")/.." 2> /dev/null && pwd)
# No pixel at an outline is read: the statistics begin 4 pixels inside it
# (mitcad#7669), so the 3D view needs no samples; the pictures for a person
# (a folder given) keep them.
[ $# -gt 0 ] || UI_VIEW_SAMPLES=${UI_VIEW_SAMPLES:-off}
source "$(dirname "$0")/ui-test-lib.sh"
source "$(dirname "$0")/ui-render-lib.sh"

SHOTS=${1:-}
CLI=${UI_CLI:-$BUILD_DIR/tools/cli/mitcad-cli}
TOOLS=$(cd "$(dirname "$0")" && pwd)
WORK=$(mktemp -d "${TMPDIR:-/tmp}/mitcad-ui-render-environment.XXXXXX")
trap 'ui_cleanup; rm -rf "$WORK"' EXIT
export MITCAD_RENDER_SAMPLES=16
# The view rendered at half its width and height (mitcad#7669): in the
# Floating layout it is as large as the window, about 2.5 times the Docked
# view's pixels, each of them rendered, denoised and converted on the
# processor. The test compares the colours of areas, not their sharpness;
# the pictures for a person are whole.
[ -n "$SHOTS" ] || export MITCAD_RENDER_SCALE=0.5

# A 40 mm white box (F1.b0) left of the origin and a clear glass sphere of
# 40 mm (F2.b0) right of it, both on the XY plane.
cat > "$WORK/model.json" << 'EOF'
[
  {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [-60, -20],
    "length": 40, "width": 40, "height": 40, "operation": "new_body"}},
  {"cmd": "add_feature", "def": {"type": "sphere", "plane": "xy", "center": [40, 0],
    "diameter": 40, "operation": "new_body"}},
  {"cmd": "set_body_appearance", "uid": "F1.b0", "appearance": "plastic_white"},
  {"cmd": "set_body_appearance", "uid": "F2.b0", "appearance": "glass_clear"}
]
EOF
"$CLI" run "$WORK/model.json" --save "$WORK/bodies.mitcad" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

# Environment images, made here: an equirectangular orange (.hdr) and green
# (.exr) all around.
convert -size 64x32 xc:'rgb(255,110,20)' "$WORK/orange.hdr" &&
  convert -size 64x32 xc:'rgb(40,220,60)' "$WORK/green.exr" ||
  ui_fail "ImageMagick did not write the environment images"

# view_region: the view below the orientation cube, in screen coordinates:
# of the room no card covers (ui_free_area, mitcad#5991), whose top corner
# the cube sits in.
view_region() {
  local free fx fy fw fh
  free=$(ui_free_area) || ui_fail "the app did not log its view area"
  read -r fx fy fw fh <<< "$free"
  echo $((X + fx + 10)) $((Y + fy + 200)) $((fw - 20)) $((fh - 220))
}

# cards_over_view: whether cards lie over a part of the view (the room they
# leave is smaller than the view).
cards_over_view() {
  [ "View area $(ui_free_area)" != "$(grep -o "View area [0-9]* [0-9]* [0-9]* [0-9]*" "$UI_LOG" | tail -1)" ]
}

shot() {
  ui_sync
  xwd -root -silent > "$WORK/$1.xwd" || ui_fail "no screenshot"
  if [ -n "$SHOTS" ]; then
    python3 "$TOOLS/xwd2png.py" "$WORK/$1.xwd" "$SHOTS/render-environment-$1.png"
  fi
}

# stats shaded shot: JSON with the mean luminance of the box's rendered
# pixels (where the shaded view shows the left body, inside its outline:
# left of the view's middle, where the camera looks, also when cards narrow
# the region), that of their darkest tenth ("low"), their median colour,
# and the median colour of the view's upper left corner (no body there).
stats() {
  local vx vw
  read -r _ _ vx _ vw _ <<< "$(grep -o "View area [0-9]* [0-9]* [0-9]* [0-9]*" "$UI_LOG" | tail -1)"
  python3 - "$TOOLS" "$WORK/$1.xwd" "$WORK/$2.xwd" $(view_region) $((X + vx + vw / 2)) << 'EOF'
import importlib.util, json, statistics, sys
spec = importlib.util.spec_from_file_location("stats", sys.argv[1] + "/ui-image-stats.py")
stats = importlib.util.module_from_spec(spec)
spec.loader.exec_module(stats)
region = [int(v) for v in sys.argv[4:8]]
shaded = stats.object_mask(stats.region_rows(sys.argv[2], *region))
rendered = stats.region_rows(sys.argv[3], *region)
inside = {(x, y) for x, y in shaded
          if all((x + dx, y + dy) in shaded for dx in (-4, 0, 4) for dy in (-4, 0, 4))}
middle = int(sys.argv[8]) - region[0]
box = [rendered[y][x] for x, y in inside if x < middle]
corner = [p for row in rendered[:40] for p in row[:60]]
luma = lambda c: 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
median = lambda pixels: [statistics.median(p[i] for p in pixels) for i in range(3)]
lumas = sorted(map(luma, box))
print(json.dumps({"pixels": len(box), "box": round(sum(lumas) / max(len(box), 1), 1),
                  "low": round(lumas[len(lumas) // 10], 1) if lumas else None,
                  "box_color": median(box) if box else None, "corner": median(corner)}))
EOF
}

# check description python-condition json: the condition on d (the JSON).
check() {
  python3 -c '
import json, sys
d = json.loads(sys.argv[2])
sys.exit(0 if eval(sys.argv[1]) else 1)' "$2" "$3" || ui_fail "$1: $3"
  echo "ok   $1"
}

# message_clear description: the view's message as RenderMode placed it last
# ("View message at x,y WxH", window coordinates; mitcad#3054) is whole in
# the view's free area: between the side insets ("View overlay insets l t r
# b", none in the Docked layout) and inside the view ("View area x y w h");
# in the Docked layout 16 px below the view's top, in the Floating layout
# below the rows floating over the view's top ("floating rows bottom N").
# The layout: the second argument, or with "default" the one the app
# started in (mitcad#5991: cards over the view or not).
message_clear() {
  local mx="" my="" mw="" mh="" vx="" vy="" vw="" vh="" il="" it="" ir="" rows=""
  read -r mx my mw mh < <(grep -o '^View message at [0-9]*,[0-9]* [0-9]*x[0-9]*' "$UI_LOG" | tail -1 |
    sed 's/^View message at \([0-9]*\),\([0-9]*\) \([0-9]*\)x\([0-9]*\)$/\1 \2 \3 \4/')
  [ -n "$mh" ] || ui_fail "$1: no place of the view's message logged"
  read -r _ _ vx vy vw vh < <(grep -o 'View area [0-9]* [0-9]* [0-9]* [0-9]*' "$UI_LOG" | tail -1)
  [ -n "$vh" ] || ui_fail "$1: the app did not log its view area"
  read -r _ _ _ il it ir _ < <(grep -o '^View overlay insets [0-9]* [0-9]* [0-9]* [0-9]*' "$UI_LOG" | tail -1)
  il=${il:-0} it=${it:-0} ir=${ir:-0}
  [ "$mw" -gt 0 ] && [ "$mh" -gt 0 ] || ui_fail "$1: the message has no size (${mw}x$mh)"
  [ "$mx" -ge $((vx + il)) ] && [ $((mx + mw)) -le $((vx + vw - ir)) ] ||
    ui_fail "$1: the message at x $mx, $mw wide, is not between the side insets ($il, $ir) of the view at x $vx, $vw wide"
  [ $((my + mh)) -le $((vy + vh)) ] || ui_fail "$1: the message (y $my, $mh high) goes below the view's bottom"
  if [ "$2" = floating ] || { [ "$2" = default ] && cards_over_view; }; then
    rows=$(grep '^Floating cards: ' "$UI_LOG" | tail -1 | sed -n 's/.*floating rows bottom \([0-9]*\);.*/\1/p')
    [ -n "$rows" ] || ui_fail "$1: no floating rows' bottom logged"
    [ "$my" -ge "$rows" ] && [ "$my" -ge $((vy + it)) ] ||
      ui_fail "$1: the message at y $my is under the floating rows (bottom $rows, view's free top $((vy + it)))"
    echo "ok   $1: the message whole below the rows over the view (y $my, rows end at $rows)"
  else
    [ "$my" -eq $((vy + 16)) ] || ui_fail "$1: the message at y $my, not 16 px below the view's top ($vy)"
    echo "ok   $1: the message 16 px below the view's top (y $my)"
  fi
}

# set_field field value: types a value into a field of Render Environment.
set_field() {
  ui_focus_dialog '^Render Environment$'
  ui_type_in "Render settings field $1" "$2"
  ui_key Return
}

ui_start_display
ui_start_app --open "$WORK/bodies.mitcad" --no-native-dialogs
ui_expect_log "Opened $WORK/bodies.mitcad" "the bodies opened"
ui_step "hide the layout grid" ui_command "Layout Grid"
shot shaded

echo "--- The studio (the default)"
ui_mark
ui_step "View > Rendered" ui_command "Rendered"
ui_expect_new "Render worker ready: Cycles" "the worker runs Cycles" 30
ui_expect_new "Render environment studio, background view, ground shadows" "the default environment went first"
render_done "the studio rendered"
shot studio
studio=$(stats shaded studio)
echo "     studio: $studio"
check "the box is found and lit" 'd["pixels"] > 500 and d["box"] > 120' "$studio"

echo "--- Render Environment: the dark studio"
ui_step "View > Render Environment..." ui_command "Render Environment"
ui_expect_log "Render environment dialog opened" "the dialog opened"
ui_focus_dialog '^Render Environment$'
ui_expect_log "Render settings field environment.preset at" "the dialog logs its fields"
ui_mark
ui_step "Light: Dark Studio" ui_choose "Render settings field environment.preset" 2
ui_expect_new "Render setting environment.preset = studio_dark" "the preset changed in the model"
ui_expect_new "Render environment studio_dark, background view" "the worker renders the dark studio"
render_done "the dark studio rendered"
shot dark
dark=$(stats shaded dark)
echo "     dark studio: $dark"
value() { echo "$1" | python3 -c "import json, sys; print(json.load(sys.stdin)$2)"; }
check "the dark studio lights the box less, over the same background" \
  "d['box'] < 0.85 * $(value "$studio" '["box"]') and \
   max(abs(a - b) for a, b in zip(d['corner'], $(value "$studio" '["corner"]'))) < 12" \
  "$dark"

echo "--- Background: a colour, then the environment"
ui_mark
ui_step "Background: Colour" ui_choose "Render settings field background.mode" 1
ui_expect_new "Render setting background.mode = color" "the background is a colour"
ui_step "colour #204080" set_field background.color "#204080"
ui_expect_new "Render setting background.color = #204080" "the colour changed"
shot color
color=$(stats shaded color)
echo "     colour: $color"
tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -q "Render environment " &&
  ui_fail "a background colour sent the worker a new environment"
check "the colour is behind the bodies (no new render)" \
  'abs(d["corner"][0] - 32) < 8 and abs(d["corner"][1] - 64) < 8 and abs(d["corner"][2] - 128) < 8' "$color"
ui_mark
ui_step "Background: Environment" ui_choose "Render settings field background.mode" 1
ui_expect_new "Render environment studio_dark, background environment" "the camera sees the environment"
render_done "the environment is the background"
shot dark-environment
seen=$(stats shaded dark-environment)
echo "     dark studio as background: $seen"
check "the dark studio's surroundings are behind the bodies" 'max(d["corner"]) < 60' "$seen"

echo "--- An HDR image (.hdr): orange all around"
ui_mark
ui_step "Light: HDR Image" ui_choose "Render settings field environment.preset" 2
ui_expect_new "Render environment image, background environment" "the image preset goes to the worker"
ui_expect_new "View message: Rendering: no environment image is chosen; the studio lights the scene instead." \
  "without an image the view says so"
ui_expect_new "View message at " "the message placed"
message_clear "no image" default
render_done "the studio rendered instead"
ui_mark
ui_step "image path orange.hdr" set_field environment.image "$WORK/orange.hdr"
ui_expect_new "Render setting environment.image = $WORK/orange.hdr" "the image is set"
ui_expect_new "Render environment image, background environment" "the worker renders the image"
render_done "the image rendered"
shot orange
orange=$(stats shaded orange)
echo "     orange: $orange"
check "the image is the background and lights the box orange" \
  'd["corner"][0] > d["corner"][1] + 40 and d["corner"][1] > d["corner"][2] and d["box_color"][0] > d["box_color"][2] + 30' \
  "$orange"

echo "--- Exposure: brighter without a new render, undone"
ui_mark
ui_step "exposure 1.5" set_field film.exposure 1.5
ui_expect_new "Render setting film.exposure = 1.5" "the exposure changed"
shot bright
bright=$(stats shaded bright)
echo "     exposure +1.5: $bright"
tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -q "Render environment " &&
  ui_fail "the exposure sent the worker a new environment"
orange_box=$(value "$orange" '["box"]')
check "the box is brighter" "d['box'] > $orange_box + 15" "$bright"
ui_step "Close" ui_click_logged "Render settings close"
ui_focus_main
ui_mark
ui_step "undo (ctrl+z)" ui_key ctrl+z
shot undone
undone=$(stats shaded undone)
echo "     undone: $undone"
check "undo takes the exposure back" "abs(d['box'] - $orange_box) < 6" "$undone"

echo "--- An .exr image, then one that cannot be read"
ui_step "View > Render Environment..." ui_command "Render Environment"
ui_mark
ui_step "image path green.exr" set_field environment.image "$WORK/green.exr"
ui_expect_new "Render environment image, background environment" "the worker renders the .exr"
render_done "the .exr rendered"
shot green
green=$(stats shaded green)
echo "     green: $green"
check "the .exr is the background" 'd["corner"][1] > d["corner"][0] + 40 and d["corner"][1] > d["corner"][2] + 40' "$green"
ui_mark
ui_step "image path missing.hdr" set_field environment.image "$WORK/missing.hdr"
ui_expect_new "View message: Rendering: cannot read the environment image $WORK/missing.hdr" \
  "a missing image is reported over the view"
ui_expect_new "View message at " "the message placed"
message_clear "an unreadable image" default
render_done "the studio rendered instead"

echo "--- Saved in the file"
ui_focus_main
ui_step "save (ctrl+s)" ui_key ctrl+s
ui_expect_log "Saved $WORK/bodies.mitcad" "the design is saved"
python3 -c '
import json, sys
render = json.load(open(sys.argv[1]))["render"]
assert render["environment"]["preset"] == "image", render
assert render["environment"]["image"].endswith("missing.hdr"), render
assert render["background"]["mode"] == "environment", render
assert [round(c * 255) for c in render["background"]["color"]] == [32, 64, 128], render
' "$WORK/bodies.mitcad" || ui_fail "the render settings are not in the saved file"
echo "ok   the render settings are in the file"

echo "--- Floating: the message below the cards over the view (mitcad#3054)"
ui_stop_app
ui_start_app --open "$WORK/bodies.mitcad" --no-native-dialogs --chrome=floating
ui_expect_log "Opened $WORK/bodies.mitcad" "the bodies opened in the Floating layout"
ui_expect_log "Floating cards: " "the floating cards laid out"
ui_mark
ui_step "View > Rendered" ui_command "Rendered"
ui_expect_new "Render worker ready: Cycles" "the worker runs Cycles" 30
ui_expect_new "View message: Rendering: cannot read the environment image $WORK/missing.hdr" \
  "Floating: the unreadable image saved in the file is reported over the view" 30
ui_expect_new "View message at " "the message placed"
message_clear "Floating, an unreadable image" floating
# A narrower window while the message shows: the rows over the view change,
# the message follows.
ui_mark
ui_step "a narrower window" xdotool windowsize "$UI_WINDOW" $((1100 * UI_SCALE)) $((760 * UI_SCALE))
ui_sync
ui_expect_new "View message at " "the message placed anew"
ui_sync
message_clear "Floating, after a resize" floating

ui_finish "the rendered view's environment"

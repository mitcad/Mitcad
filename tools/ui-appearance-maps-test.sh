#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/AppearanceDialog.cpp app/browser/AppearanceDialog.hpp app/framework/Appearances.cpp
# check-all sources: app/framework/Appearances.hpp app/render/RenderBatch.cpp app/render/RenderScene.cpp
# check-all sources: app/render/CyclesRenderer.cpp core/model-base/src/appearance.rs
# A texture's images one row each in Edit Appearances (mitcad#4093), on a
# private Xvfb display: a box in a copy of Wood - Walnut (no texture of its
# own), made by mitcad-cli, then in the Appearances window:
#   - Base color: an image typed into its row; Ambient occlusion: an image
#     typed into its row, the base color's kept; Displacement: a ridged
#     height image, and its amount typed as 0.8 mm.
#   - The occlusion's image replaced by another: the base color and the
#     displacement stay.
#   - The base color's Remove: the occlusion and the displacement stay, and
#     their rows keep their images; the texture says it has no base color
#     image.
#   - The saved design keeps the occlusion's new image, the displacement
#     with its amount, and no base color image.
#   - The rendered view sends the box in the appearance, reads every
#     image, and renders the box (not black).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-appearance-maps-test.sh
# check-all sources: tools/cli

set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
UI_APP=${UI_APP:-$(cd "$here/.." && pwd)/build/dev/app/mitcad}
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(dirname "$UI_APP")/../tools/cli/mitcad-cli}
ROOT=$(cd "$here/.." && pwd)
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-appearance-maps.XXXXXX")
FILE=$WORK/tray.mitcad
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_RENDER_SAMPLES=${UI_RENDER_SAMPLES:-16}

# The images: the worker's test images (ply.png an orange checker,
# ply_ao.png a light grey occlusion, ply_rough.png a mid grey), and a
# height image of ridges across it, 64 x 64 PNGs beside the design.
WORKER=$(dirname "$UI_APP")/mitcad-render
"$WORKER" --write-test-images "$WORK" > "$WORK/images.log" 2>&1 ||
  { cat "$WORK/images.log"; ui_fail "mitcad-render --write-test-images"; }
python3 -c '
import math, struct, sys, zlib
size = 64
rows = b"".join(b"\0" + bytes(int(127.5 + 127.5 * math.cos(2 * math.pi * 4 * (x + 0.5) / size))
                              for x in range(size)) for _ in range(size))
chunk = lambda kind, data: struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))
png = (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", size, size, 8, 0, 0, 0, 0))
       + chunk(b"IDAT", zlib.compress(rows)) + chunk(b"IEND", b""))
open(sys.argv[1], "wb").write(png)' "$WORK/height.png" || ui_fail "the height image is not written"

# A 200 x 120 x 20 mm tray-like box in a copy of Wood - Walnut.
cat > "$WORK/model.json" << 'EOF'
[
  {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [-100, -60],
    "length": 200, "width": 120, "height": 20, "operation": "new_body"}},
  {"cmd": "create_appearance", "id": "walnut_veneer", "name": "Walnut Veneer", "based_on": "wood_walnut"},
  {"cmd": "set_body_appearance", "uid": "F1.b0", "appearance": "walnut_veneer"}
]
EOF
"$CLI" run "$WORK/model.json" --save "$FILE" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

# type_row map path: the path typed into a row of the Texture section,
# then Enter.
type_row() {
  ui_focus_dialog '^Appearances$'
  ui_step "click the $1 row"            ui_click_logged "Appearances field texture_path_$1"
  ui_sync
  ui_key ctrl+a
  ui_step "type $2"                     xdotool type --delay 30 -- "$2"
  ui_key Return
}
# refused: fails when the model refused a change of the texture.
refused() {
  if tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -q "Appearance walnut_veneer texture .* refused"; then
    ui_fail "$1: refused: $(grep "Appearance walnut_veneer texture .* refused" "$UI_LOG" | tail -1)"
  fi
}

ui_start_display
ui_start_app --open "$FILE" --no-native-dialogs
ui_expect_log "Opened $FILE" "the tray opened"
ui_step "hide the layout grid" ui_command "Layout Grid"

echo "--- Edit Appearances: one row per image"
ui_mark
ui_step "Edit Appearances (search)"     ui_command "Edit Appearances"
ui_expect_new "Appearances dialog opened" "the window opened"
ui_focus_dialog '^Appearances$'
ui_step "click the search field"        ui_click_logged "Appearances search"
ui_key ctrl+a
ui_step "type Walnut Veneer"            xdotool type --delay 40 -- "Walnut Veneer"
ui_expect_new "Appearances item walnut_veneer at" "the copy is in sight"
ui_step "select Walnut Veneer"          ui_click_logged "Appearances item walnut_veneer"
ui_expect_new "Appearance selected: walnut_veneer" "the copy is selected"
for map in base_color normal roughness metalness occlusion displacement; do
  ui_expect_new "Appearances field texture_path_$map at" "the $map row is shown"
done

ui_mark
type_row base_color "$WORK/ply.png"
ui_expect_new "Appearance walnut_veneer texture base_color path ply.png" "the base color image is set"
refused "the base color image"

ui_mark
type_row occlusion "$WORK/ply_ao.png"
ui_expect_new "Appearance walnut_veneer texture occlusion path ply_ao.png" "the occlusion image is set"
ui_expect_new "Appearance walnut_veneer texture: file, maps occlusion, source none, projection box" \
  "the base color's image stays beside it"
refused "the occlusion image"

ui_mark
type_row displacement "$WORK/height.png"
ui_expect_new "Appearance walnut_veneer texture displacement path height.png" "the displacement image is set"
ui_expect_new "Appearance walnut_veneer texture: file, maps occlusion displacement, source none, projection box" \
  "the other images stay"
ui_expect_new "Appearances field texture_remove_displacement at" "the displacement row has its Remove"
refused "the displacement image"

ui_mark
ui_focus_dialog '^Appearances$'
ui_step "click Displacement amount"     ui_click_logged "Appearances field texture_displacement_amount"
ui_sync
ui_key ctrl+a
ui_step "type 0.8"                      xdotool type --delay 40 -- "0.8"
ui_key Return
ui_expect_new "Appearance walnut_veneer texture displacement amount 0.8" "the amount is set"
refused "the amount"

echo "--- Replaced and removed alone"
ui_mark
type_row occlusion "$WORK/ply_rough.png"
ui_expect_new "Appearance walnut_veneer texture occlusion path ply_rough.png" "the occlusion image is replaced"
refused "the occlusion image replaced"
# (The texture's line is logged only when it changes; the saved design
# below shows the displacement kept.)

ui_mark
ui_focus_dialog '^Appearances$'
ui_step "Remove (the base color image)" ui_click_logged "Appearances field texture_remove_base_color"
ui_expect_new "Appearance walnut_veneer texture base_color removed" "the base color image is removed"
ui_expect_new "Appearance walnut_veneer texture: file, maps occlusion displacement, source none, projection box, no base color image" \
  "the occlusion and the displacement stay"
refused "the base color image removed"
ui_step "Close"                         ui_click_logged "Appearances close"
ui_focus_main

echo "--- Saved"
ui_mark
ui_key ctrl+s
ui_expect_new "Saved $FILE" "saved"
python3 -c '
import json, sys
doc = json.load(open(sys.argv[1]))
walnut = [a for a in doc["appearances"] if a["id"] == "walnut_veneer"]
assert walnut, "no appearance walnut_veneer in the file"
texture = walnut[0].get("texture")
assert texture, "the appearance has no texture: %s" % walnut[0]
assert "path" not in texture, "the base color image is still there: %s" % texture
assert texture.get("occlusion", {}).get("path") == "ply_rough.png", "the occlusion is %s" % texture.get("occlusion")
displacement = texture.get("displacement", {})
assert displacement.get("path") == "height.png", "the displacement is %s" % displacement
assert abs(displacement.get("amount", 0) - 0.8) < 1e-9, "the amount is %s" % displacement.get("amount")
' "$FILE" || ui_fail "the saved design does not keep the images"
echo "ok   the saved design keeps the occlusion, the displacement and its amount, without a base color image"

echo "--- Rendered"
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
ui_mark
ui_step "View > Rendered"               ui_command "Rendered"
ui_expect_new "Render worker ready: Cycles" "the worker runs Cycles" 30
ui_expect_new "Render body F1.b0: appearance walnut_veneer" "the box goes in the appearance"
expect_done "the view rendered"
if tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -qE "cannot read the texture image|a texture image is not drawn|map is left out"; then
  ui_fail "an image of the set is said to be missing"
fi
echo "ok   every image of the set is read"
ui_step "leave the rendered view"       ui_command "Rendered"

ui_finish "a texture's images one row each"

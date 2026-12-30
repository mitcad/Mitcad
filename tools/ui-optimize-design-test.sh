#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/OptimizeDesignDialog.cpp app/browser/OptimizeDesignDialog.hpp
# check-all sources: core/model/src/document/unused_resources.rs core/model-api/src/unused_resources.rs
# check-all sources: tools/cli
# Optimize Design… (mitcad#5143) through the real UI, on a 40 x 30 x 20 mm
# box that mitcad-cli makes with a textured library look (Wood - Walnut,
# its fetched set embedded, small generated images) and an unused material
# (Spare oak) whose appearance is the same look:
#   - The Appearance tool sets the box back to Default: only the unused
#     material uses the set now, so the file still holds it (a set nothing
#     uses is left out by the save and not listed, mitcad#5142).
#   - Optimize Design (the command search) lists both, each under its kind
#     with its size, checked; the line beside the buttons says what they
#     free. Remove takes both out as one undo step (Optimize Design); the
#     saved design has neither.
#   - Undo brings both back: the window lists them again; Cancel changes
#     nothing.
#   - In the Docked layout the window opens the same on the saved design.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-optimize-design-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
WORK=$(mktemp -d "${TMPDIR:-$root/build}/ui-optimize-design.XXXXXX") || exit 2
FILE=$WORK/box.mitcad
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT

# expect_file expression expected description: a Python expression on the
# saved design file (doc).
expect_file() {
  local actual
  actual=$(python3 -I -c 'import json, sys; doc = json.load(open(sys.argv[1])); print(eval(sys.argv[2]))' \
    "$FILE" "$1") || ui_fail "$3: cannot read $FILE"
  [ "$actual" = "$2" ] || ui_fail "$3: $1 is '$actual', expected '$2'"
  echo "ok   $3"
}

# The box, the walnut set (three small PNG images) on it, and a material
# nothing uses that names the walnut look.
python3 -I - "$WORK/model.json" << 'EOF'
import base64, json, struct, sys, zlib

def png(rgb):
    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))
    rows = b"".join(b"\0" + bytes(rgb) * 16 for _ in range(16))
    data = (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", 16, 16, 8, 2, 0, 0, 0)) +
            chunk(b"IDAT", zlib.compress(rows)) + chunk(b"IEND", b""))
    return base64.b64encode(data).decode()

walnut = {
    "path": "walnut_veneer_diff_2k.jpg", "size": [1800, 1800], "projection": "grain",
    "data": png((90, 60, 40)),
    "normal": {"path": "walnut_veneer_nor_gl_2k.jpg", "data": png((128, 128, 255))},
    "roughness": {"path": "walnut_veneer_rough_2k.jpg", "data": png((160, 160, 160))},
    "source": {"id": "polyhaven", "asset": "walnut_veneer", "resolution": "2k",
               "license": "CC0-1.0", "url": "https://polyhaven.com/a/walnut_veneer"},
}
commands = [
    {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [-20, -15],
                                   "length": 40, "width": 30, "height": 20, "operation": "new_body"}},
    {"cmd": "set_body_appearance", "uid": "F1.b0", "appearance": "wood_walnut"},
    {"cmd": "embed_library_texture", "appearance": "wood_walnut", "texture": walnut},
    {"cmd": "create_material", "id": "spare_oak", "name": "Spare oak", "density": 0.7,
     "appearance": "wood_walnut"},
]
json.dump(commands, open(sys.argv[1], "w"))
EOF
"$CLI" run "$WORK/model.json" --save "$FILE" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }
expect_file '[t["appearance"] for t in doc["library_textures"]]' "['wood_walnut']" "the file keeps the walnut set"

ui_start_display
ui_start_app --open "$FILE" --no-native-dialogs
ui_expect_log "Opened $FILE" "the box opened"

echo "--- The box back to Default: only the unused material uses the set"
ui_mark
ui_step "right-click Body1"             ui_click_logged "Browser Root/Bodies/Body1" 3
ui_step "Appearance > More..."          ui_menu_choose "Appearance" "More..."
ui_expect_new "Appearance tool for F1.b0" "the Appearance tool for the box"
ui_step "the picker: Default"           ui_picker_choose "Panel Appearance input value" "Appearance picker" "Default"
ui_mark
ui_step "OK (Enter)"                    ui_key Return
ui_expect_new "for 1 body(ies)" "the box shows its material's look again"

echo "--- Optimize Design lists both with their sizes, checked"
ui_mark
ui_step "Optimize Design (search)"      ui_command "Optimize Design"
ui_expect_new "Optimize Design opened: 2 unused items in 2 kinds, " "the window opened with two items"
ui_expect_new "Optimize Design item Textures of library appearances/Wood - Walnut: " "the walnut set is listed"
ui_expect_new "Optimize Design item Materials/Spare oak: " "the unused material is listed"
# (The set's line ends with what frees it: the unused material alone uses it.)
sized=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" |
  grep -cE "^Optimize Design item [^:]*: [0-9.,]+ (bytes|kB|MB), checked(, freed by Spare oak)?$")
[ "$sized" = 2 ] || ui_fail "$sized of the 2 items shown with their size, checked"
echo "ok   each with its size, checked"
ui_expect_new "Optimize Design frees: Frees " "the line says what the checked items free"
ui_focus_dialog '^Optimize Design$'
ui_mark
ui_step "Remove"                        ui_click_logged "Optimize Design remove"
ui_expect_new "Optimize Design removed: 2 items, " "both removed"
ui_focus_main
ui_mark
ui_key ctrl+s
ui_expect_new "Saved $FILE" "saved"
expect_file '"library_textures" in doc' "False" "the saved design has no set"
expect_file '[m["id"] for m in doc.get("materials", [])]' "[]" "nor the unused material"

echo "--- Undo brings both back"
ui_mark
ui_step "undo"                          ui_key ctrl+z
ui_expect_new "Undo: Optimize Design" "one undo step"
ui_mark
ui_step "Optimize Design again"         ui_command "Optimize Design"
ui_expect_new "Optimize Design opened: 2 unused items in 2 kinds, " "both are listed again"
ui_focus_dialog '^Optimize Design$'
ui_mark
ui_step "Cancel"                        ui_click_logged "Optimize Design cancel"
ui_expect_new "Optimize Design canceled" "Cancel changes nothing"
ui_focus_main
ui_mark
ui_key ctrl+s
ui_expect_new "Saved $FILE" "saved"
expect_file '[m["id"] for m in doc["materials"]]' "['spare_oak']" "the material is back in the file"
ui_stop_app

echo "--- The Docked layout"
if ui_layout_part docked; then
  ui_start_app --chrome=docked --open "$FILE" --no-native-dialogs
  ui_expect_log "Opened $FILE" "the design opened in the Docked layout"
  ui_mark
  ui_step "Optimize Design (search)"      ui_command "Optimize Design"
  ui_expect_new "Optimize Design item Materials/Spare oak: " "the unused material is listed"
  ui_focus_dialog '^Optimize Design$'
  ui_mark
  ui_step "Cancel"                        ui_click_logged "Optimize Design cancel"
  ui_expect_new "Optimize Design canceled" "closed without a change"
fi

ui_finish "UI optimize design test"

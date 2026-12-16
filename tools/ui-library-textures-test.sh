#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/materials app/MainWindowLibraryTextures.cpp app/browser/AppearanceDialog.cpp core/model-base/src/appearance core/model/src/document/library_textures.rs
# The library looks' textures from the internet (mitcad#4092, GitHub
# mitcad/Mitcad#1197) through the real UI, on a 40 x 30 x 20 mm box,
# without the network: Poly Haven's answers are files of a folder
# (MITCAD_TEXTURE_FIXTURES) holding a hand-written list of files and
# generated images (nothing copied from the service).
#   - Wood - Walnut set on the box with the Appearance tool asks once
#     (MITCAD_TEST_LIBRARY_TEXTURES=1: a test run asks nothing otherwise);
#     Yes allows texture sources on the internet, the set's 2k maps are
#     fetched into the texture cache and embedded in the design, which
#     keeps them as library_textures.
#   - A second design on the same machine takes walnut from the cache: no
#     question, no request.
#   - With the fixtures and the cache moved away (another machine, no
#     network), the first design opens with its set and asks nothing.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-library-textures-test.sh
# check-all sources: tools/cli

source "$(dirname "$0")/ui-test-lib.sh"

CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
WORK=$(mktemp -d /tmp/mitcad-ui-library-textures.XXXXXX)
FILE=$WORK/box.mitcad
SECOND=$WORK/second.mitcad
trap 'ui_cleanup; rm -rf "$WORK"' EXIT

# expect_file file expression expected description: a Python expression
# on a saved design file (doc).
expect_file() {
  local actual
  actual=$(python3 -c 'import json, sys; doc = json.load(open(sys.argv[1])); print(eval(sys.argv[2]))' \
    "$1" "$2") || ui_fail "$4: cannot read $1"
  [ "$actual" = "$3" ] || ui_fail "$4: $2 is '$actual', expected '$3'"
  echo "ok   $4"
}

# The answers: walnut's list of files (2k: base colour, normal and
# roughness as PNG) and the images.
python3 - "$WORK/fixtures" << 'EOF'
import hashlib, json, os, struct, sys, zlib

def png(width, height, rgb):
    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))
    rows = b"".join(b"\0" + bytes(rgb) * width for _ in range(height))
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)) +
            chunk(b"IDAT", zlib.compress(rows)) + chunk(b"IEND", b""))

def write(path, data):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    open(path, "wb").write(data)

root = sys.argv[1]
api, dl = "api.polyhaven.com", "dl.polyhaven.org"
files = {}
for key, name, rgb in [("Diffuse", "diff", (107, 74, 48)), ("nor_gl", "nor_gl", (128, 128, 255)),
                       ("Rough", "rough", (150, 150, 150))]:
    data = png(32, 32, rgb)
    path = f"file/Textures/png/2k/walnut_veneer/walnut_veneer_{name}_2k.png"
    write(f"{root}/{dl}/{path}", data)
    files.setdefault(key, {})["2k"] = {"png": {"url": f"https://{dl}/{path}", "size": len(data),
                                              "md5": hashlib.md5(data).hexdigest()}}
write(f"{root}/{api}/files/walnut_veneer", json.dumps(files).encode())
EOF
export MITCAD_TEXTURE_FIXTURES=$WORK/fixtures
export MITCAD_TEXTURES_DIR=$WORK/cache
export MITCAD_TEST_LIBRARY_TEXTURES=1

cat > "$WORK/model.json" << 'EOF'
[
  {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [-20, -15],
    "length": 40, "width": 30, "height": 20, "operation": "new_body"}}
]
EOF
for target in "$FILE" "$SECOND"; do
  "$CLI" run "$WORK/model.json" --save "$target" > "$WORK/cli.log" 2>&1 ||
    { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }
done

# set_walnut: Wood - Walnut on Body1 with the Appearance tool.
set_walnut() {
  ui_step "right-click Body1"             ui_click_logged "Browser Root/Bodies/Body1" 3
  ui_step "Appearance > More..."          ui_menu_choose "Appearance" "More..."
  ui_expect_new "Appearance tool for F1.b0" "the Appearance tool for the box"
  ui_step "the picker: Wood - Walnut"     ui_picker_choose "Panel Appearance input value" "Appearance picker" "Wood - Walnut"
  ui_step "OK (Enter)"                    ui_key Return
  ui_expect_new "Appearance wood_walnut for 1 body(ies)" "Wood - Walnut on the box"
}

ui_start_display
ui_start_app --open "$FILE"
ui_expect_log "Opened $FILE" "the box opened"

echo "--- Walnut set: asked once, fetched, embedded"
ui_mark
set_walnut
ui_focus_dialog '^Texture from the Internet$'
ui_step "Yes"                           ui_key alt+y
ui_expect_new "Library texture: wood_walnut asked, yes" "asked once, Yes"
grep -q "^allowNetwork=true" "$UI_CONFIG/Mitcad/Mitcad.conf" || ui_fail "the settings do not allow the network"
grep -q "^libraryAsked=true" "$UI_CONFIG/Mitcad/Mitcad.conf" || ui_fail "the settings do not keep the question asked"
echo "ok   the settings keep the answer"
ui_expect_new "Texture request https://api.polyhaven.com/files/walnut_veneer" "walnut's files asked for"
ui_expect_new "Poly Haven: walnut_veneer 2k in the cache (3 maps)" "the 2k maps in the texture cache"
ui_expect_new "Library texture: wood_walnut embedded (polyhaven/walnut_veneer/2k, 3 maps)" "embedded in the design"
[ -f "$WORK/cache/polyhaven/walnut_veneer/2k/library-set.json" ] || ui_fail "no note of the set in the cache"
echo "ok   the cache keeps a note of the set"
ui_focus_main
ui_mark
ui_key ctrl+s
ui_expect_new "Saved $FILE" "saved"
expect_file "$FILE" 'doc["bodies"][0]["appearance"]' "wood_walnut" "the body's appearance is the library's walnut"
expect_file "$FILE" '[t["appearance"] for t in doc["library_textures"]]' "['wood_walnut']" \
  "the file keeps walnut's set"
expect_file "$FILE" 'doc["library_textures"][0]["texture"]["source"]["asset"]' "walnut_veneer" "from walnut_veneer"
expect_file "$FILE" 'doc["library_textures"][0]["texture"]["projection"]' "grain" "laid along the grain"
expect_file "$FILE" 'sorted(k for k in doc["library_textures"][0]["texture"] if k in ("normal", "roughness"))' \
  "['normal', 'roughness']" "with its normal and roughness maps"
expect_file "$FILE" 'len(doc["images"])' "3" "its three images embedded once each"
expect_file "$FILE" '"appearances" in doc' "False" "and no appearance of the design's own"

echo "--- A second design on the same machine: from the cache"
ui_stop_app
ui_start_app --open "$SECOND"
UI_MARK=0 # a new log
ui_expect_new "Opened $SECOND" "the second box opened"
ui_mark
set_walnut
ui_expect_new "Library texture: wood_walnut from the cache (polyhaven/walnut_veneer/2k)" "walnut from the cache"
ui_expect_new "Library texture: wood_walnut embedded (polyhaven/walnut_veneer/2k, 3 maps)" "embedded in it"
if tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -q "Texture request\|Library texture: wood_walnut asked"; then
  ui_fail "the second design asked or fetched again"
fi
echo "ok   no question, no request"
ui_focus_main
ui_mark
ui_key ctrl+s
ui_expect_new "Saved $SECOND" "saved"
expect_file "$SECOND" '[t["appearance"] for t in doc["library_textures"]]' "['wood_walnut']" \
  "the second file keeps walnut's set too"

echo "--- The first design on a machine without the cache or the network"
ui_stop_app
mv "$WORK/fixtures" "$WORK/fixtures-moved"
mv "$WORK/cache" "$WORK/cache-moved"
ui_start_app --open "$FILE"
UI_MARK=0
ui_expect_new "Opened $FILE" "the design opened again"
ui_sync
if grep -q "Texture request\|Library texture: wood_walnut asked\|Library texture: fetching" "$UI_LOG"; then
  ui_fail "the design asked for its texture again after reopening"
fi
echo "ok   opened with its set, nothing asked or fetched"

ui_finish "The library looks' textures from the internet"

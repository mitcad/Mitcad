#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# The library of tools/ui-library-card-test.sh and tools/ui-library-card-look.sh
# (mitcad#6923), made with mitcad-cli and fetched into MITCAD_LIBRARIES_DIR:
# a Spacer of two sizes (20 x 20 x 10 and x 30, the second with a supplier's
# article), a Block (10 x 10 x 10) without options and a Pin of the Spacer's
# sizes that has a name in ISO and one in JIS, none with a mount frame; and
# <work>/empty.mitcad, the empty design they go into.
# Usage: tools/ui-scripts/library-card-library.sh <mitcad-cli> <work folder>
set -euo pipefail
cli=$1
work=$2
lib=$work/test-card
g() { git -C "$lib" -c user.name=T -c user.email=t@example.invalid "$@" > /dev/null; }
run() { "$cli" "$@" > "$work/make.log" 2>&1 || { cat "$work/make.log" >&2; exit 1; }; }

mkdir -p "$lib/spacers" "$lib/blocks" "$lib/pins"
cat > "$work/spacer.json" << 'JSON'
[
  {"cmd": "add_parameter", "name": "H", "expression": "10 mm"},
  {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0], "length": 20, "width": 20,
    "height": "H", "operation": "new_body"}},
  {"cmd": "set_configurations", "configurations": {
    "selectors": ["Size"], "parameters": ["H"], "default": "Short",
    "rows": [{"name": "Short", "select": {"Size": "S"}, "values": {"H": "10 mm"}},
             {"name": "Long", "select": {"Size": "L"}, "values": {"H": "30 mm"}}]}}
]
JSON
cat > "$work/block.json" << 'JSON'
[
  {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0], "length": 10, "width": 10,
    "height": 10, "operation": "new_body"}}
]
JSON
echo '[]' > "$work/empty.json"
run run "$work/spacer.json" --save "$lib/spacers/spacer.mitcad"
run run "$work/block.json" --save "$lib/blocks/block.mitcad"
run run "$work/spacer.json" --save "$lib/pins/pin.mitcad"
run run "$work/empty.json" --save "$work/empty.mitcad"
cat > "$lib/mitcad-library.json" << 'JSON'
{"format": "mitcad-library", "version": 1, "id": "test-card", "name": "Test card", "license": "MIT",
 "suppliers": [{"id": "acme", "name": "Acme", "url": "https://acme.example.org"}],
 "categories": [{"id": "spacers", "name": "Spacers"}, {"id": "blocks", "name": "Blocks"},
                {"id": "pins", "name": "Pins"}],
 "components": [
   {"id": "spacer", "path": "spacers/spacer.mitcad", "name": "Spacer", "category": "spacers",
    "designation": "Spacer {Size}",
    "rows": {"Long": {"supplier_parts": [{"supplier": "acme", "part_number": "SP-30"}]}}},
   {"id": "block", "path": "blocks/block.mitcad", "name": "Block", "category": "blocks", "designation": "Block"},
   {"id": "pin", "path": "pins/pin.mitcad", "name": "Pin", "category": "pins", "standard": "ISO 2338",
    "designation": "{standard} {Size}",
    "rows": {"Short": {"standards": ["ISO 2338", "JIS B 1354"]}, "Long": {"standards": ["ISO 2338"]}}}]}
JSON
printf 'MIT\n' > "$lib/LICENSE"
run library check "$lib"
if [ ! -d "$lib/.git" ]; then
  g init -q
  g add -A
  g commit -q -m 'Test components'
  g tag v1.0.0
fi
run library fetch "$lib" --libraries "$MITCAD_LIBRARIES_DIR"

#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# The libraries of tools/ui-library-filters-test.sh (mitcad#7929), made with
# mitcad-cli and fetched into MITCAD_LIBRARIES_DIR. Test filters (MIT): a
# socket head cap screw in three sizes that the supplier Acme sells, an inch
# nut of North America, a washer to a standard of Europe (the Standards list
# has only the regions of its components) and two boards for different grid
# systems.
# Test open: one block, without a license. And <work>/empty.mitcad, the design
# they go into.
# Usage: tools/ui-scripts/library-filters-library.sh <mitcad-cli> <work folder>
set -euo pipefail
cli=$1
work=$2
run() { "$cli" "$@" > "$work/make.log" 2>&1 || { cat "$work/make.log" >&2; exit 1; }; }
# publish DIR: its index, commit and tag, fetched.
publish() {
  run library index "$1"
  if [ ! -d "$1/.git" ]; then
    for step in 'init -q' 'add -A' 'commit -q -m Components' 'tag v1.0.0'; do
      # shellcheck disable=SC2086
      git -C "$1" -c user.name=T -c user.email=t@example.invalid $step > /dev/null
    done
  fi
  run library fetch "$1" --libraries "$MITCAD_LIBRARIES_DIR"
}

parts=$work/test-filters
open=$work/test-open
mkdir -p "$parts/parts" "$open/parts"
cat > "$work/screw.json" << 'JSON'
[
  {"cmd": "add_parameter", "name": "D", "expression": "4 mm"},
  {"cmd": "add_parameter", "name": "L", "expression": "16 mm"},
  {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0], "length": "D", "width": "D",
    "height": "L", "operation": "new_body"}},
  {"cmd": "set_configurations", "configurations": {
    "selectors": ["Thread", "Length"], "parameters": ["D", "L"], "default": "M4x16",
    "rows": [{"name": "M4x16", "select": {"Thread": "M4", "Length": "16"}, "values": {"D": "4 mm", "L": "16 mm"}},
             {"name": "M5x20", "select": {"Thread": "M5", "Length": "20"}, "values": {"D": "5 mm", "L": "20 mm"}},
             {"name": "M6x20", "select": {"Thread": "M6", "Length": "20"}, "values": {"D": "6 mm", "L": "20 mm"}}]}}
]
JSON
cat > "$work/block.json" << 'JSON'
[
  {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0], "length": 10, "width": 10,
    "height": 10, "operation": "new_body"}}
]
JSON
echo '[]' > "$work/empty.json"
run run "$work/empty.json" --save "$work/empty.mitcad"
run run "$work/screw.json" --save "$parts/parts/screw.mitcad"
for id in nut washer board-a board-b; do run run "$work/block.json" --save "$parts/parts/$id.mitcad"; done
run run "$work/block.json" --save "$open/parts/block.mitcad"
cat > "$parts/mitcad-library.json" << 'JSON'
{"format": "mitcad-library", "version": 1, "id": "test-filters", "name": "Test filters", "license": "MIT",
 "suppliers": [{"id": "acme", "name": "Acme", "url": "https://acme.example.org"}],
 "categories": [{"id": "fasteners", "name": "Fasteners"}, {"id": "boards", "name": "Boards"}],
 "components": [
   {"id": "screw", "path": "parts/screw.mitcad", "name": "Socket head cap screw", "category": "fasteners",
    "standard": "ISO 4762", "designation": "{standard} - {Thread} x {Length}",
    "rows": {"M4x16": {"supplier_parts": [{"supplier": "acme", "part_number": "AC-416"}]},
             "M5x20": {"supplier_parts": [{"supplier": "acme", "part_number": "AC-520"}]},
             "M6x20": {"supplier_parts": [{"supplier": "acme", "part_number": "AC-620"}]}}},
   {"id": "nut", "path": "parts/nut.mitcad", "name": "Hex nut, inch", "category": "fasteners",
    "standard": "ASME B18.2.2", "unit_system": "inch"},
   {"id": "washer", "path": "parts/washer.mitcad", "name": "Plain washer", "category": "fasteners",
    "standard": "DIN 125", "unit_system": "metric"},
   {"id": "board-a", "path": "parts/board-a.mitcad", "name": "Pegboard", "category": "boards",
    "mounts": [{"name": "grid", "kind": "grid", "joint": "rigid", "pitch": [25, 25], "cells": [3, 2],
                "system": "Peg grid"}]},
   {"id": "board-b", "path": "parts/board-b.mitcad", "name": "Slot board", "category": "boards",
    "mounts": [{"name": "grid", "kind": "grid", "joint": "rigid", "pitch": [40, 40], "cells": [3, 2],
                "system": "Slot grid"}]}]}
JSON
printf 'MIT\n' > "$parts/LICENSE"
cat > "$open/mitcad-library.json" << 'JSON'
{"format": "mitcad-library", "version": 1, "id": "test-open", "name": "Test open",
 "categories": [{"id": "blocks", "name": "Blocks"}],
 "components": [{"id": "block", "path": "parts/block.mitcad", "name": "Block", "category": "blocks"}]}
JSON
publish "$parts"
publish "$open"

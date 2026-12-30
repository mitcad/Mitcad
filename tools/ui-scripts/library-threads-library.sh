#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# The libraries of tools/ui-library-threads-test.sh and
# tools/ui-library-threads-look.sh (mitcad#6716, mitcad#7715), made with
# mitcad-cli and fetched into MITCAD_LIBRARIES_DIR: the fastener generator's
# ISO 4762 screw and ISO 7089 washer of M5; and a Stud 20 mm long of two
# sizes, M8 (the default) and M10, whose thread stays M10x1.5 in both, so
# that it cannot be modeled in M8. And <work>/library-threads.mitcad, the
# empty design they go into.
# Usage: tools/ui-scripts/library-threads-library.sh <mitcad-cli> <work folder>
set -euo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
cli=$1
work=$2
lib=$work/test-studs
g() { git -C "$lib" -c user.name=T -c user.email=t@example.invalid "$@" > /dev/null; }
run() { "$cli" "$@" > "$work/make.log" 2>&1 || { cat "$work/make.log" >&2; exit 1; }; }

if [ ! -f "$work/fasteners/mitcad-library.json" ]; then
  python3 "$here/libraries/make-fastener-library.py" --cli "$cli" --out "$work/fasteners" --sizes M5 \
    --standards iso4762,iso7089 --version 1.0.0 --no-render --commit > "$work/generator.log" 2>&1 ||
    { cat "$work/generator.log" >&2; exit 1; }
fi
run library fetch "$work/fasteners" --libraries "$MITCAD_LIBRARIES_DIR"

mkdir -p "$lib/studs"
cat > "$work/stud.json" << 'JSON'
[
  {"cmd": "add_parameter", "name": "d", "expression": "8 mm"},
  {"cmd": "add_feature", "uid": "F1", "def": {"type": "cylinder", "plane": "xy", "center": [0, 0], "diameter": "d",
    "height": 20, "operation": "new_body"}},
  {"cmd": "add_feature", "uid": "F2", "name": "Thread", "def": {"type": "thread",
    "faces": [{"body": "F1.b0", "face": "F1:side0"}], "thread": {"designation": "M10x1.5"}, "modeled": false}},
  {"cmd": "set_configurations", "configurations": {
    "selectors": ["Size"], "parameters": ["d"], "default": "M8",
    "rows": [{"name": "M8", "select": {"Size": "M8"}, "values": {"d": "8 mm"}},
             {"name": "M10", "select": {"Size": "M10"}, "values": {"d": "10 mm"}}]}}
]
JSON
echo '[]' > "$work/empty.json"
run run "$work/stud.json" --save "$lib/studs/stud.mitcad"
run run "$work/empty.json" --save "$work/library-threads.mitcad"
cat > "$lib/mitcad-library.json" << 'JSON'
{"format": "mitcad-library", "version": 1, "id": "test-studs", "name": "Test studs", "license": "MIT",
 "categories": [{"id": "studs", "name": "Studs"}],
 "components": [
   {"id": "stud", "path": "studs/stud.mitcad", "name": "Stud", "category": "studs", "designation": "Stud {Size}"}]}
JSON
printf 'MIT\n' > "$lib/LICENSE"
run library check "$lib"
if [ ! -d "$lib/.git" ]; then
  g init -q
  g add -A
  g commit -q -m 'Test studs'
  g tag v1.0.0
fi
run library fetch "$lib" --libraries "$MITCAD_LIBRARIES_DIR"

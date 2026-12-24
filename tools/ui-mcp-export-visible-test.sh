#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowMcp.cpp core/mcp/src/export_plan.rs core/ffi/src/mcp.rs
# check-all sources: core/model/src/exchange.rs core/model-api/src/exchange.rs
# check-all sources: core/mcp/src/package_export.rs core/mcp/src/workspace.rs
# A live MCP agent's model_export without bodies writes the bodies the
# design shows (mitcad#5702, GitHub #1788), through the live bridge
# (mitcad-cli mcp --connect), on the reported design: two disjoint
# 10 x 10 x 5 boxes, F2.b0 at x 0 to 10 and F4.b0 at x 20 to 30.
#   1. F4.b0 hidden with set_body_visible (the bodies query says visible
#      false): a plain 3MF, a 3MF for Bambu Studio and an STL without
#      bodies answer bodies ["F2.b0"] and hold that box alone in the file;
#      "bodies": [] writes both; a hidden body listed is written. A URDF
#      package whose folder is a link out of the folder for designs is
#      refused with overwrite, the link's target as it was; one whose
#      folders are not there yet is written (mitcad#6158).
#      A Display State saved then and F4.b0 shown again (mitcad#6142,
#      GitHub #1871): an STL and a 3MF with "display_state" write F2.b0
#      alone, both boxes stay shown and no undo step is made.
#   2. Print Regions in paint mode on F2.b0 hides it: a 3MF for Bambu
#      Studio without bodies, with PLA chosen for the painted mesh, writes
#      the painted mesh alone, filaments [1, 2].
#   3. Nothing shown: an STL and a 3MF are refused, an existing file kept
#      as it was with overwrite and no new file made.
#   4. A URDF package named with "package" (mitcad#6147): written; its
#      folder there already, refused without overwrite with its files
#      kept, and replaced with it.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-mcp-export-visible-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

command -v jq > /dev/null || { echo "jq is required"; exit 2; }
command -v python3 > /dev/null || { echo "python3 is required"; exit 2; }
ROOT=$(cd "$(dirname "$0")/.." && pwd)
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-mcp-export-visible.XXXXXX")
BRIDGE=""
trap '[ -n "$BRIDGE" ] && kill "$BRIDGE" 2> /dev/null; ui_cleanup; rm -rf "$WORK"' EXIT
# The folder for designs.
DESIGNS=$WORK/designs
mkdir -p "$DESIGNS"
FILE=$DESIGNS/design.mitcad
# The listener's record in a private folder of the test's own.
export MITCAD_MCP_DISCOVERY_DIR=$WORK/discovery

# The reporter's boxes (GitHub #1788); the hiding is done live.
cat > "$WORK/model.json" << 'EOF'
[
  {"cmd": "sketch.create", "name": "A", "plane": "xy"},
  {"cmd": "sketch.rectangle", "sketch": "F1", "mode": "two_point", "a": [0, 0], "b": [10, 10]},
  {"cmd": "add_feature", "name": "AX", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}], "extent": {"type": "distance", "distance": 5}, "operation": "new_body"}},
  {"cmd": "sketch.create", "name": "B", "plane": "xy"},
  {"cmd": "sketch.rectangle", "sketch": "F3", "mode": "two_point", "a": [20, 0], "b": [30, 10]},
  {"cmd": "add_feature", "name": "BX", "def": {"type": "extrude", "profiles": [{"sketch": "F3", "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}], "extent": {"type": "distance", "distance": 5}, "operation": "new_body"}}
]
EOF
"$CLI" run "$WORK/model.json" --save "$FILE" > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

# What a written file holds: an STL's triangles and box, a 3MF's meshes.
cat > "$WORK/written.py" << 'EOF'
import json
import struct
import sys
import zipfile
from xml.etree import ElementTree

path = sys.argv[1]
if path.lower().endswith(".stl"):
    data = open(path, "rb").read()
    points = []
    count = struct.unpack_from("<I", data, 80)[0] if len(data) >= 84 else 0
    if len(data) >= 84 and 84 + 50 * count == len(data):
        for i in range(count):
            values = struct.unpack_from("<12f", data, 84 + 50 * i)
            points += [values[3:6], values[6:9], values[9:12]]
    else:
        points = [tuple(float(x) for x in line.split()[1:4])
                  for line in data.decode("ascii", "replace").splitlines()
                  if line.strip().startswith("vertex")]
    print(json.dumps({"triangles": len(points) // 3,
                      "min": [round(min(p[i] for p in points), 3) for i in range(3)],
                      "max": [round(max(p[i] for p in points), 3) for i in range(3)]}))
else:
    meshes = 0
    with zipfile.ZipFile(path) as package:
        for name in package.namelist():
            if name.lower().endswith(".model"):
                root = ElementTree.fromstring(package.read(name))
                meshes += sum(1 for e in root.iter() if e.tag.split("}")[-1] == "mesh")
    print(json.dumps({"meshes": meshes}))
EOF

# ---------------------------------------------------------------------------
# The bridge: JSON-RPC lines through two FIFOs (as ui-mcp-print-import-test.sh).

MCP_ID=0
BRIDGES=0
bridge_open() {
  BRIDGES=$((BRIDGES + 1))
  mkfifo "$WORK/to-bridge-$BRIDGES" "$WORK/from-bridge-$BRIDGES"
  "$CLI" mcp --connect < "$WORK/to-bridge-$BRIDGES" > "$WORK/from-bridge-$BRIDGES" 2> "$WORK/bridge.err" &
  BRIDGE=$!
  exec 7> "$WORK/to-bridge-$BRIDGES"
  exec 8< "$WORK/from-bridge-$BRIDGES"
}

bridge_close() {
  exec 7>&-
  wait "$BRIDGE" || ui_fail "the bridge ended with an error: $(cat "$WORK/bridge.err")"
  BRIDGE=""
  exec 8<&-
}

mcp_send() { printf '%s\n' "$1" >&7; }

mcp_request() {
  local line params=${2:-'{}'}
  MCP_ID=$((MCP_ID + 1))
  mcp_send "$(jq -cn --argjson id "$MCP_ID" --arg method "$1" --argjson params "$params" \
    '{jsonrpc: "2.0", id: $id, method: $method, params: $params}')"
  while :; do
    IFS= read -r -t 120 -u 8 line || ui_fail "no answer to $1 from the bridge: $(cat "$WORK/bridge.err")"
    [ -z "$line" ] && continue
    printf '%s\n' "$line" > "$WORK/answer.json"
    # A notification (a method, no id) is not the answer.
    jq -e 'has("id") or (has("method") | not)' "$WORK/answer.json" > /dev/null || continue
    jq -e --argjson id "$MCP_ID" '.id == $id' "$WORK/answer.json" > /dev/null ||
      ui_fail "the answer has another request's id: $(head -c 2000 "$WORK/answer.json")"
    return 0
  done
}

# mcp_call name arguments: the tool's structured result in result.json.
mcp_call() {
  mcp_request tools/call "$(jq -cn --arg name "$1" --argjson arguments "$2" '{name: $name, arguments: $arguments}')"
  jq -e 'has("error") | not' "$WORK/answer.json" > /dev/null ||
    ui_fail "$1: protocol error: $(head -c 2000 "$WORK/answer.json")"
  jq -c '.result.structuredContent' "$WORK/answer.json" > "$WORK/result.json"
}

# mcp_tool name arguments: a result that must not be an error.
mcp_tool() {
  mcp_call "$1" "$2"
  [ "$(jq -r '.result.isError // false' "$WORK/answer.json")" = false ] ||
    ui_fail "$1 $2: refused: $(head -c 2000 "$WORK/answer.json")"
}

# expect_result filter description: a jq filter on result.json that must
# be true.
expect_result() {
  jq -e "$1" "$WORK/result.json" > /dev/null || ui_fail "$2: $1 is not true in $(head -c 2000 "$WORK/result.json")"
  echo "ok   $2"
}

# model_cmd json: one model_command of the document.
model_cmd() {
  mcp_tool model_command "$(jq -cn --arg d "$DOC" --argjson c "$1" '{document: $d, command: $c}')"
}

# export_file name format [extra]: model_export into the folder for
# designs, with overwrite, the extra fields (a JSON object) added.
export_file() {
  local extra=${3:-}
  [ -n "$extra" ] || extra='{}'
  mcp_tool model_export "$(jq -cn --arg d "$DOC" --arg p "$1" --arg f "$2" --argjson x "$extra" \
    '{document: $d, path: $p, format: $f, overwrite: true} + $x')"
}

# written name filter description: a jq filter on what the file holds.
written() {
  python3 "$WORK/written.py" "$DESIGNS/$1" > "$WORK/written.json" || ui_fail "$1 cannot be read"
  jq -e "$2" "$WORK/written.json" > /dev/null || ui_fail "$3: $2 is not true of $1: $(cat "$WORK/written.json")"
  echo "ok   $3"
}

connect() {
  bridge_open
  mcp_request initialize '{"protocolVersion": "2025-11-25", "capabilities": {},
    "clientInfo": {"name": "mitcad-export-visible-test", "version": "1"}}'
  jq -e '.result.protocolVersion' "$WORK/answer.json" > /dev/null || ui_fail "initialize failed"
  mcp_send '{"jsonrpc": "2.0", "method": "notifications/initialized"}'
  mcp_tool document_list '{}'
  DOC=$(jq -r '.documents[0].document' "$WORK/result.json")
  [ -n "$DOC" ] && [ "$DOC" != null ] || ui_fail "no document from document_list: $(cat "$WORK/result.json")"
}

# ---------------------------------------------------------------------------

ui_start_display
ui_start_app --mcp-folder "$DESIGNS" --open "$FILE"
ui_expect_log "MCP live instance:" "the application's MCP listener is up"
connect

echo "--- 1. The second box hidden: the exports write the shown one"
model_cmd '{"cmd": "set_body_visible", "uid": "F4.b0", "visible": false}'
mcp_tool model_query "$(jq -cn --arg d "$DOC" '{document: $d, query: {query: "bodies"}}')"
# The bodies query lists "visible": false for a hidden body only.
expect_result '[.result[] | {(.uid): (.visible != false)}] | add == {"F2.b0": true, "F4.b0": false}' \
  "the bodies query: F4.b0 is hidden"
export_file hidden-plain.3mf 3mf
expect_result '.exported == true and .result.bodies == ["F2.b0"]' "a plain 3MF writes F2.b0 alone"
written hidden-plain.3mf '.meshes == 1' "hidden-plain.3mf holds one box"
export_file hidden-bambu.3mf 3mf '{"dialect": "bambu_studio"}'
expect_result '.result.bodies == ["F2.b0"]' "a 3MF for Bambu Studio writes F2.b0 alone"
written hidden-bambu.3mf '.meshes == 1' "hidden-bambu.3mf holds one box"
export_file hidden.stl stl
expect_result '.result.bodies == ["F2.b0"]' "an STL writes F2.b0 alone"
written hidden.stl '.min == [0, 0, 0] and .max == [10, 10, 5]' "hidden.stl is the box at x 0 to 10 alone"
export_file all.stl stl '{"bodies": []}'
expect_result '.result.bodies == ["F2.b0", "F4.b0"]' "bodies [] writes both, as before"
written all.stl '.min == [0, 0, 0] and .max == [30, 10, 5]' "all.stl holds both boxes"
export_file listed.stl stl '{"bodies": ["F4.b0"]}'
expect_result '.result.bodies == ["F4.b0"]' "a hidden body listed is written"
written listed.stl '.min == [20, 0, 0] and .max == [30, 10, 5]' "listed.stl is that box"
mkdir -p "$WORK/elsewhere"
printf 'kept as it was' > "$WORK/elsewhere/package.xml"
ln -s "$WORK/elsewhere" "$DESIGNS/linked"
mcp_call model_export "$(jq -cn --arg d "$DOC" \
  '{document: $d, path: "linked.urdf", format: "urdf", overwrite: true}')"
[ "$(jq -r '.result.isError // false' "$WORK/answer.json")" = true ] ||
  ui_fail "a linked package folder was not refused: $(head -c 2000 "$WORK/answer.json")"
expect_result '.error | tostring | contains("not in a folder for designs")' "a URDF package in a linked folder is refused"
[ "$(ls -A "$WORK/elsewhere")" = package.xml ] || ui_fail "the refused package wrote into the linked folder"
[ "$(cat "$WORK/elsewhere/package.xml")" = "kept as it was" ] || ui_fail "the refused package replaced package.xml"
echo "ok   the linked folder is as it was"
export_file fresh.urdf urdf
expect_result '.exported == true and .result.package == "fresh"' "a URDF package in new folders is written"
[ -f "$DESIGNS/fresh/urdf/fresh.urdf" ] || ui_fail "fresh/urdf/fresh.urdf was not written"

echo "--- 1b. A Display State's bodies, without applying it"
model_cmd '[{"cmd": "add_display_state", "name": "One"},
  {"cmd": "set_body_visible", "uid": "F4.b0", "visible": true}]'
mcp_tool model_query "$(jq -cn --arg d "$DOC" '{document: $d, query: {query: "document"}}')"
UNDO=$(jq -c '.result | [.undo_depth, .undo]' "$WORK/result.json")
for format in stl 3mf; do
  export_file "state.$format" "$format" '{"display_state": "One"}'
  expect_result '.exported == true and .result.bodies == ["F2.b0"]' "$format by the Display State writes F2.b0 alone"
done
written state.stl '.min == [0, 0, 0] and .max == [10, 10, 5]' "state.stl is the box at x 0 to 10 alone"
written state.3mf '.meshes == 1' "state.3mf holds one box"
mcp_tool model_query "$(jq -cn --arg d "$DOC" '{document: $d, query: {query: "document"}}')"
[ "$(jq -c '.result | [.undo_depth, .undo]' "$WORK/result.json")" = "$UNDO" ] ||
  ui_fail "the export changed the undo history from $UNDO: $(head -c 2000 "$WORK/result.json")"
echo "ok   no undo step was made"
mcp_tool model_query "$(jq -cn --arg d "$DOC" '{document: $d, query: {query: "bodies"}}')"
expect_result '[.result[] | {(.uid): (.visible != false)}] | add == {"F2.b0": true, "F4.b0": true}' \
  "both boxes are still shown"
model_cmd '{"cmd": "set_body_visible", "uid": "F4.b0", "visible": false}'

echo "--- 2. Print Regions hides its source: the painted mesh alone"
model_cmd '{"cmd": "add_feature", "def": {"type": "print_regions", "body": "F2.b0",
  "regions": [{"color": [0.86, 0.16, 0.16], "picks": [{"height": {"from": 1, "to": 3}}]}]}}'
mcp_tool model_query "$(jq -cn --arg d "$DOC" '{document: $d, query: {query: "bodies"}}')"
PAINTED=$(jq -c '[.result[] | select(.visible != false) | .uid]' "$WORK/result.json")
[ "$(jq 'length' <<< "$PAINTED")" = 1 ] || ui_fail "not one painted mesh shown: $(head -c 2000 "$WORK/result.json")"
echo "ok   the painted mesh $PAINTED is the one body shown"
# A material chosen makes a print project, whose colours print with
# filaments of their own (without one: geometry only, one filament).
model_cmd "$(jq -cn --argjson p "$PAINTED" '{cmd: "set_body_material", uid: $p[0], material: "pla"}')"
export_file painted.3mf 3mf '{"dialect": "bambu_studio"}'
jq -e --argjson painted "$PAINTED" '.result.bodies == $painted and .result.filaments == [1, 2]' \
  "$WORK/result.json" > /dev/null ||
  ui_fail "the slicer's 3MF is not the painted mesh alone with filaments [1, 2]: $(head -c 2000 "$WORK/result.json")"
echo "ok   the slicer's 3MF has the painted mesh alone, filaments [1, 2]"
written painted.3mf '.meshes == 1' "painted.3mf holds one mesh"

echo "--- 3. Nothing shown: refused, no file made or replaced"
model_cmd "$(jq -cn --argjson p "$PAINTED" '{cmd: "set_body_visible", uid: $p[0], visible: false}')"
printf 'kept as it was' > "$DESIGNS/kept.stl"
for name in kept.stl none.stl none.3mf; do
  format=${name##*.}
  mcp_call model_export "$(jq -cn --arg d "$DOC" --arg p "$name" --arg f "$format" \
    '{document: $d, path: $p, format: $f, overwrite: true}')"
  [ "$(jq -r '.result.isError // false' "$WORK/answer.json")" = true ] ||
    ui_fail "$name: nothing shown was not refused: $(head -c 2000 "$WORK/answer.json")"
  jq -e '.error | tostring | contains("no visible bodies")' "$WORK/result.json" > /dev/null ||
    ui_fail "$name: the refusal does not say why: $(head -c 2000 "$WORK/result.json")"
  echo "ok   $name: nothing shown is refused"
done
[ "$(cat "$DESIGNS/kept.stl")" = "kept as it was" ] || ui_fail "the refused export replaced kept.stl"
[ -e "$DESIGNS/none.stl" ] && ui_fail "a refused export made none.stl"
[ -e "$DESIGNS/none.3mf" ] && ui_fail "a refused export made none.3mf"
echo "ok   no file was made or replaced"

echo "--- 4. A URDF package's folder: replaced only with overwrite"
model_cmd '{"cmd": "set_body_visible", "uid": "F2.b0", "visible": true}'
# urdf_arguments overwrite: robot.urdf's export as the package arm.
urdf_arguments() {
  jq -cn --arg d "$DOC" --argjson o "$1" \
    '{document: $d, path: "robot.urdf", format: "urdf", package: "arm", effort: 50, velocity: 2, overwrite: $o}'
}
mcp_tool model_export "$(urdf_arguments false)"
expect_result '.exported == true and .result.package == "arm"' "the package arm is written"
[ -e "$DESIGNS/arm/urdf/robot.urdf" ] || ui_fail "arm/urdf/robot.urdf was not written"
printf 'kept as it was' > "$DESIGNS/arm/package.xml"
mcp_call model_export "$(urdf_arguments false)"
[ "$(jq -r '.result.isError // false' "$WORK/answer.json")" = true ] ||
  ui_fail "an existing package folder was not refused: $(head -c 2000 "$WORK/answer.json")"
expect_result '.error | tostring | contains("package folder arm exists")' "an existing package folder is refused"
[ "$(cat "$DESIGNS/arm/package.xml")" = "kept as it was" ] || ui_fail "the refused export replaced arm/package.xml"
mcp_tool model_export "$(urdf_arguments true)"
grep -q '<name>arm</name>' "$DESIGNS/arm/package.xml" || ui_fail "overwrite did not replace arm/package.xml"
echo "ok   with overwrite the package is replaced"
bridge_close
ui_stop_app
echo "PASS"

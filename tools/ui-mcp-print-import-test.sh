#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowMcp.cpp app/mcp core/ffi/src/mcp.rs core/ffi/src/mcp core/ffi/src/lib.rs
# check-all sources: core/mcp core/model-api/src/print_profiles.rs core/model/src/print_files core/model-leaves/src/print_files tools/cli
# A live MCP agent imports a slicer's print settings into the open design
# from the folders for designs (mitcad#4404, GitHub #1536), through the
# live bridge (mitcad-cli mcp --connect), on a design of a 30 x 20 x 10
# block in the test's folder for designs:
#   1. With --mcp-folder: a path outside the folder, a link out of it,
#      '..', an import_slicer_presets folder outside it, into user and into
#      project are each refused in words, and the design is as it was.
#      import_print_profile of a slicer 3MF project in the folder (a path
#      relative to it) brings in its printer, process and material, the
#      root chooses the printer and process, one undo step labelled
#      (agent); model_export with dialect bambu_studio writes them into the
#      3MF.
#   2. No folder for designs allowed (the app started again without one):
#      the import is refused, saying so, and the design is as it was.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-mcp-print-import-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

command -v jq > /dev/null || { echo "jq is required"; exit 2; }
command -v python3 > /dev/null || { echo "python3 is required"; exit 2; }
ROOT=$(cd "$(dirname "$0")/.." && pwd)
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-mcp-print-import.XXXXXX") || exit 2
BRIDGE=""
trap '[ -n "$BRIDGE" ] && kill "$BRIDGE" 2> /dev/null; ui_cleanup; rm -rf "$WORK"' EXIT
# The folder for designs, and a folder that is not one.
DESIGNS=$WORK/designs
OUTSIDE=$WORK/outside
mkdir -p "$DESIGNS/plates" "$OUTSIDE"
FILE=$DESIGNS/design.mitcad
R='r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}'
# The listener's record in a private folder of the test's own.
export MITCAD_MCP_DISCOVERY_DIR=$WORK/discovery
# My library in the test's own folder: the import must not write it.
export MITCAD_PRINT_LIBRARY_DIR=$WORK/print-library

cat > "$WORK/model.json" << EOF
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 30, "height": 20},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": "$R"}],
    "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}}
]
EOF
"$CLI" run "$WORK/model.json" --save "$FILE" > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; }

# A synthetic slicer 3MF project (no geometry): a printer, a process and a
# filament in the Bambu Studio family's project settings.
cat > "$WORK/project.py" << 'EOF'
import json
import sys
import zipfile

settings = {
    "printer_settings_id": "Fixture printer", "printer_model": "Fixture machine",
    "printable_area": ["0x0", "180x0", "180x180", "0x180"], "printable_height": "190",
    "nozzle_diameter": ["0.6"],
    "print_settings_id": "Fixture process", "layer_height": "0.28", "wall_loops": "4",
    "sparse_infill_density": "18%",
    "filament_settings_id": ["Fixture PLA"], "filament_type": ["PLA"],
    "filament_colour": ["#2080C0"], "nozzle_temperature": ["223"], "filament_density": ["1.24"]}
for path in sys.argv[1:]:
    with zipfile.ZipFile(path, "w", compression=zipfile.ZIP_DEFLATED) as package:
        package.writestr("[Content_Types].xml", '<?xml version="1.0"?>'
                         '<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">'
                         '<Default Extension="model" ContentType="application/vnd.ms-package.3dmanufacturing-3dmodel+xml"/>'
                         '</Types>')
        package.writestr("3D/3dmodel.model", '<?xml version="1.0"?>'
                         '<model unit="millimeter" xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02">'
                         '<metadata name="Application">BambuStudio-01.10.00.00</metadata>'
                         '<resources/><build/></model>')
        package.writestr("Metadata/project_settings.config", json.dumps(settings))
EOF
python3 "$WORK/project.py" "$DESIGNS/plates/source.3mf" "$OUTSIDE/outside.3mf" ||
  ui_fail "the slicer project fixture"
# A link in the folder to the project outside it, and slicer presets
# outside it.
ln -s "$OUTSIDE/outside.3mf" "$DESIGNS/linked.3mf"
mkdir -p "$OUTSIDE/presets/user/default/machine"
printf '{"type": "machine", "name": "Outside printer", "from": "User", "nozzle_diameter": ["0.4"]}\n' \
  > "$OUTSIDE/presets/user/default/machine/Outside.json"

# ---------------------------------------------------------------------------
# The bridge: JSON-RPC lines through two FIFOs (as ui-mcp-print-libraries-test.sh).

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

# The design's print items and undo depth, to compare around a refusal.
design_state() {
  local name
  : > "$WORK/state.json"
  for name in print_profiles materials document; do
    mcp_tool model_query "$(jq -cn --arg d "$DOC" --arg q "$name" '{document: $d, query: {query: $q}}')"
    jq -c --arg q "$name" 'if $q == "document" then {undo_depth: .result.undo_depth, undo: .result.undo}
      else .result end' "$WORK/result.json" >> "$WORK/state.json"
  done
  cat "$WORK/state.json"
}

# import_refused command text description: a model_command of one import
# refused, the error containing the text, and the design as it was.
import_refused() {
  local before after
  before=$(design_state)
  mcp_call model_command "$(jq -cn --arg d "$DOC" --argjson c "$1" '{document: $d, command: $c}')"
  [ "$(jq -r '.result.isError // false' "$WORK/answer.json")" = true ] ||
    ui_fail "$3: not refused: $(head -c 2000 "$WORK/answer.json")"
  jq -e --arg text "$2" '.error | tostring | contains($text)' "$WORK/result.json" > /dev/null ||
    ui_fail "$3: the refusal does not say '$2': $(head -c 2000 "$WORK/result.json")"
  after=$(design_state)
  [ "$before" = "$after" ] || ui_fail "$3: the design changed: $before -> $after"
  echo "ok   $3"
}

connect() {
  bridge_open
  mcp_request initialize '{"protocolVersion": "2025-11-25", "capabilities": {},
    "clientInfo": {"name": "mitcad-print-import-test", "version": "1"}}'
  jq -e '.result.protocolVersion' "$WORK/answer.json" > /dev/null || ui_fail "initialize failed"
  mcp_send '{"jsonrpc": "2.0", "method": "notifications/initialized"}'
  mcp_tool document_list '{}'
  DOC=$(jq -r '.documents[0].document' "$WORK/result.json")
  [ -n "$DOC" ] && [ "$DOC" != null ] || ui_fail "no document from document_list: $(cat "$WORK/result.json")"
}

# ---------------------------------------------------------------------------

echo "--- 1. A folder for designs: refusals, then the import and the export"
ui_start_display
ui_start_app --mcp-folder "$DESIGNS" --open "$FILE"
ui_expect_log "MCP live instance:" "the application's MCP listener is up"
connect

import_refused "$(jq -cn --arg p "$OUTSIDE/outside.3mf" '{cmd: "import_print_profile", path: $p}')" \
  "is not in a folder for designs" "a path outside the folders is refused"
import_refused '{"cmd": "import_print_profile", "path": "linked.3mf"}' \
  "is not in a folder for designs" "a link out of the folders is refused"
import_refused '{"cmd": "import_print_profile", "path": "plates/../plates/source.3mf"}' \
  "cannot contain '..'" "'..' is refused"
import_refused "$(jq -cn --arg f "$OUTSIDE/presets" --arg p "$OUTSIDE/presets/user/default/machine/Outside.json" \
  '{cmd: "import_slicer_presets", dialect: "bambu_studio", folder: $f, presets: [{path: $p}]}')" \
  "is not in a folder for designs" "an import_slicer_presets folder outside the folders is refused"
import_refused '{"cmd": "import_print_profile", "path": "plates/source.3mf", "into": "user"}' \
  "design only" "an import into My library is refused"
import_refused '{"cmd": "import_print_profile", "path": "plates/source.3mf", "into": "project"}' \
  "design only" "an import into the project's library is refused"
[ -z "$(ls -A "$MITCAD_PRINT_LIBRARY_DIR" 2> /dev/null)" ] ||
  ui_fail "My library was written: $(ls -R "$MITCAD_PRINT_LIBRARY_DIR")"
echo "ok   nothing was written to My library"

mcp_tool model_query "$(jq -cn --arg d "$DOC" '{document: $d, query: {query: "document"}}')"
UNDO_DEPTH=$(jq '.result.undo_depth' "$WORK/result.json")
mcp_tool model_command "$(jq -cn --arg d "$DOC" '{document: $d, command: {cmd: "import_print_profile",
  path: "plates/source.3mf"}}')"
expect_result '.applied == true' "import_print_profile of the slicer project in the folder for designs"
expect_result '[.result.printers[].name] == ["Fixture printer"]' "its printer is in the design"
expect_result '[.result.processes[].name] == ["Fixture process"]' "its process is in the design"
expect_result '[.result.materials[].name] == ["Fixture PLA"]' "its material is in the design"
expect_result '.result.chosen == true' "the root chose the printer and process read"
MATERIAL=$(jq -r '.result.materials[0].id' "$WORK/result.json")
mcp_tool model_query "$(jq -cn --arg d "$DOC" '{document: $d, query: {query: "document"}}')"
expect_result '.result.undo | endswith("(agent)")' "its undo step is labelled (agent)"
expect_result ".result.undo_depth == $UNDO_DEPTH + 1" "the import is one undo step"

mcp_tool model_query "$(jq -cn --arg d "$DOC" '{document: $d, query: {query: "bodies"}}')"
BODY=$(jq -r '.result[0].uid // empty' "$WORK/result.json")
[ -n "$BODY" ] || ui_fail "no body: $(head -c 2000 "$WORK/result.json")"
mcp_tool model_command "$(jq -cn --arg d "$DOC" --arg b "$BODY" --arg m "$MATERIAL" '{document: $d, command: [
  {cmd: "set_body_material", uid: $b, material: $m},
  {cmd: "add_print_plate", name: "Fixture plate"},
  {cmd: "place_on_plate", plate: "Fixture plate", items: [{body: $b}]}]}')"
echo "ok   the block on a plate in the imported material"
mcp_tool model_export "$(jq -cn --arg d "$DOC" '{document: $d, path: "export.3mf", format: "3mf",
  plates: "one_file", dialect: "bambu_studio"}')"
[ -f "$DESIGNS/export.3mf" ] || ui_fail "model_export wrote no 3MF: $(head -c 2000 "$WORK/result.json")"
cat > "$WORK/written.py" << 'EOF'
import json
import sys
import zipfile

with zipfile.ZipFile(sys.argv[1]) as package:
    print(json.dumps(json.loads(package.read("Metadata/project_settings.config"))))
EOF
python3 "$WORK/written.py" "$DESIGNS/export.3mf" > "$WORK/written.json" ||
  ui_fail "the exported 3MF has no project settings"
jq -e '.printer_settings_id == "Fixture printer" and .print_settings_id == "Fixture process"
  and (.filament_settings_id | tostring | contains("Fixture PLA"))
  and ((.nozzle_diameter[0] | tonumber) == 0.6) and ((.layer_height | tonumber) == 0.28)' \
  "$WORK/written.json" > /dev/null ||
  ui_fail "the exported 3MF does not carry the imported settings: $(head -c 2000 "$WORK/written.json")"
echo "ok   model_export with dialect bambu_studio wrote the imported printer, process and material"
bridge_close
ui_stop_app

echo "--- 2. No folder for designs allowed: the import is refused"
# ui_start_app writes a fresh log: the line is looked for in the whole of it.
ui_start_app --open "$FILE"
ui_expect_log "MCP live instance:" "the application's MCP listener is up again"
connect
import_refused '{"cmd": "import_print_profile", "path": "plates/source.3mf"}' \
  "No folder for designs is allowed" "the import is refused when no folder is allowed"
bridge_close
ui_stop_app
echo "PASS"

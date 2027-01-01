#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/MainWindowEditInPlace.cpp app/files/MainWindowProjectBom.cpp app/files/MainWindowSaveComponent.cpp
# check-all sources: app/cloud/CloudController.cpp app/cloud/CloudController.hpp app/cloud/MainWindowCloud.cpp
# check-all sources: core/cloud/src/api.rs core/cloud/src/workcopy.rs core/cloud/src/fake core/ffi/src/cloud.rs
# check-all sources: tools/cli tools/ui-scripts/cloud-edit-in-place-lock.mitcad-ui
# check-all sources: tools/ui-scripts/cloud-edit-in-place-lock-housing.json tools/ui-scripts/bom-edit-bracket.json
# The MitCad Cloud edit lock of a linked design that has no tab
# (mitcad#6900). Against the stand-in that mitcad-cli serves (cloud
# test-server), whose project Gearbox gets an assembly, housing.mitcad, and
# the two designs it links, of which Ada, who signs in, can only read
# motor-mount.mitcad; the steps are
# tools/ui-scripts/cloud-edit-in-place-lock.mitcad-ui:
#   1. The shaft edited in place: Ada holds its edit lock at the service;
#      Ben asks for it and the band says so; after Finish it is free.
#   2. Ben holds it: Edit in Place does not start and says who edits the
#      shaft, nor on the design Ada can only read; the Bill of Materials of
#      the project lists both read-only.
#   3. The service out of reach: the mode starts; back again, its save is
#      uploaded and the lock is held until Finish.
#   4. A new component in its own file, edited in place while its file is
#      uploaded: the lock of that upload is held until Finish.
# The test's files are in the library's data folder, which ui_cleanup
# removes.
# Usage: tools/ui-cloud-edit-in-place-lock-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
command -v curl > /dev/null || { echo "curl is required (apt-get install curl)" >&2; exit 2; }
WORK=$UI_DATA/cloud-edit-in-place-lock
SERVER=""
stop_server() {
  [ -n "$SERVER" ] && kill "$SERVER" 2> /dev/null
  [ -n "$SERVER" ] && wait "$SERVER" 2> /dev/null
  SERVER=""
}
trap 'stop_server; ui_cleanup' EXIT

mkdir -p "$WORK/designs"
for name in shaft motor-mount; do
  "$CLI" run "$here/ui-scripts/bom-edit-bracket.json" --save "$WORK/designs/$name.mitcad" ||
    ui_fail "$name.mitcad was not made"
done
# The assembly made in the designs' folder: the links are their file names.
(cd "$WORK/designs" && "$CLI" run "$here/ui-scripts/cloud-edit-in-place-lock-housing.json" \
  --save "$WORK/designs/housing.mitcad") || ui_fail "the assembly was not made"
"$CLI" cloud test-server --address-file "$WORK/address" > "$WORK/server.log" 2>&1 &
SERVER=$!
for _ in $(seq 1 100); do
  [ -s "$WORK/address" ] && break
  sleep 0.1
done
[ -s "$WORK/address" ] || { cat "$WORK/server.log"; ui_fail "the stand-in service did not start"; }
SERVICE=$(cat "$WORK/address")

# control what json: a control of the stand-in (/fake/<what>).
control() {
  curl -s -f -X POST -H 'Content-Type: application/json' --data-binary "$2" "$SERVICE/fake/$1" > /dev/null ||
    ui_fail "the stand-in did not take $1"
}
# As Ben's newer versions of the seeded, empty designs.
for name in shaft motor-mount housing; do
  python3 -I -c 'import json,sys; print(json.dumps({"as": "ben@example.invalid", "path": sys.argv[1], "content": open(sys.argv[2], encoding="utf-8").read()}))' \
    "$name.mitcad" "$WORK/designs/$name.mitcad" > "$WORK/$name.json" || ui_fail "$name.mitcad was not read"
  control save "@$WORK/$name.json"
done
control grant '{"as": "ada@example.invalid", "path": "motor-mount.mitcad", "role": "reader"}'
echo "ok   the stand-in service at $SERVICE has the assembly and the designs it links"

# design_is name holder versions: who holds the edit lock of name.mitcad at
# the service ("" nobody) and how many versions it has.
design_is() {
  curl -s -f -X POST "$SERVICE/fake/state" > "$WORK/state.json" || ui_fail "the stand-in does not answer"
  python3 -I - "$WORK/state.json" "$1.mitcad" "$2" "$3" << 'PY' || ui_fail "$1.mitcad at the service is not as expected"
import json
import sys

state, name, holder, versions = sys.argv[1:5]
with open(state, encoding="utf-8") as text:
    design = next(f for f in json.load(text)["files"] if f["name"] == name)
print(f"{name}:", design["versions"], "versions, lock", design["lock"])
if (design["lock"] or "") != holder:
    sys.exit(f"expected its edit lock with {holder or 'nobody'}")
if design["versions"] != int(versions):
    sys.exit(f"expected {versions} versions")
PY
}
shaft_is() { design_is shaft "$1" "$2"; }

# reached file what: the steps came to the screenshot `file`.
reached() {
  local _
  for _ in $(seq 1 900); do
    [ -s "$WORK/$1" ] && return 0
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  ui_fail "$2"
}

export MITCAD_CLOUD_SERVICE=$SERVICE
export MITCAD_TEST_CLOUD_ENABLED=1
export MITCAD_TEST_KEYCHAIN=off
export MITCAD_TEST_CLOUD_BROWSER="curl -s -L -o /dev/null"
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$here/ui-scripts/cloud-edit-in-place-lock.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --no-native-dialogs

echo "--- 1. The shaft edited in place"
reached held.png "Edit in Place did not take the edit lock"
shaft_is "Ada Example" 2
echo "ok   the linked design's edit lock is held during Edit in Place"
control lock-request '{"as": "ben@example.invalid", "path": "shaft.mitcad"}'
reached finished.png "Edit in Place did not finish"
shaft_is "" 2
echo "ok   the edit lock is free after Finish"

echo "--- 2. Ben edits the shaft"
control lock '{"as": "ben@example.invalid", "path": "shaft.mitcad"}'
echo ready > "$WORK/ben-edits"
reached listed.png "Edit in Place or the Bill of Materials did not refuse the shaft"
shaft_is "Ben Example" 2
echo "ok   the mode did not start and said who edits the design"

echo "--- 3. The service out of reach"
control unlock '{"path": "shaft.mitcad"}'
control offline '{"offline": true}'
echo ready > "$WORK/out-of-reach"
reached started.png "Edit in Place did not start with the service out of reach"
control offline '{"offline": false}'
echo ready > "$WORK/in-reach"
reached saved.png "the save made out of reach was not uploaded, or its lock not released at Finish"
shaft_is "" 3
echo "ok   the save made out of reach is uploaded and the lock released at Finish"

echo "--- 4. A new component edited in place while its file is uploaded"
control hold-uploads '{"hold": true}'
echo ready > "$WORK/upload-held"
reached new-edited.png "Edit in Place did not start on the new component"
control hold-uploads '{"hold": false}'
reached new-held.png "the lock of the new file's upload is not held for Edit in Place"
design_is Z "Ada Example" 1
echo ready > "$WORK/new-looked-at"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail 'the steps timed out'
wait "$UI_RUNNER" || { tail -40 "$UI_LOG" >&2; ui_fail 'the steps failed'; }
UI_RUNNER=""
ui_expect_log 'TestDriver: quit' "the new component's file is uploaded and its lock released at Finish"
design_is Z "" 1
ui_finish "UI MitCad Cloud: the edit lock of a linked design edited in place"

#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cloud/CloudController.cpp app/cloud/CloudController.hpp app/cloud/MainWindowCloud.cpp
# check-all sources: app/files/MainWindowEditInPlace.cpp app/files/MainWindowLinks.cpp app/files/MainWindowLocks.cpp app/files/MainWindowSaveComponent.cpp app/MainWindowMovement.cpp app/WindowManager.cpp
# check-all sources: core/cloud/src/api.rs core/cloud/src/workcopy.rs core/cloud/src/fake core/ffi/src/cloud.rs
# check-all sources: tools/cli tools/ui-scripts/cloud-open-linked-design.mitcad-ui tools/ui-scripts/edit-in-place-part.json
# The tab of a linked design in a MitCad Cloud project (mitcad#8060, GitHub
# mitcad/Mitcad#2122), against the stand-in that mitcad-cli serves (cloud
# test-server); the steps are
# tools/ui-scripts/cloud-open-linked-design.mitcad-ui:
#   1. A component made in its own file while the shaft is edited in place,
#      not edited in place itself: Open Linked Design gives a tab that can be
#      edited. The service has its file, and the one that Save Component as
#      Design writes, before a design that links them is saved.
#   2. The storage is full and a save waits. The tab of the motor mount,
#      which Ada can only read, says both: why its tools are off, and that
#      the save could not be uploaded. Dismiss leaves the first.
# The test's files are in the library's data folder, which ui_cleanup
# removes.
# Usage: tools/ui-cloud-open-linked-design-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
command -v curl > /dev/null || { echo "curl is required (apt-get install curl)" >&2; exit 2; }
WORK=$UI_DATA/cloud-open-linked-design
SERVER=""
stop_server() {
  [ -n "$SERVER" ] && kill "$SERVER" 2> /dev/null
  [ -n "$SERVER" ] && wait "$SERVER" 2> /dev/null
  SERVER=""
}
trap 'stop_server; ui_cleanup' EXIT

mkdir -p "$WORK/designs"
"$CLI" run "$here/ui-scripts/edit-in-place-part.json" --save "$WORK/designs/motor-mount.mitcad" ||
  ui_fail "motor-mount.mitcad was not made"
# The shaft's cube is in a component of its own: New Component asks nothing
# about bodies in the root. The root is active when it is saved, so in Edit in
# Place too: Z is made beside Rod, not in it, where the folded row hides it.
cat > "$WORK/shaft.json" << 'JSON'
[{"cmd": "activate_component", "component": "C0"},
 {"cmd": "create_component", "name": "Rod"},
 {"cmd": "add_feature", "def": {"type": "box", "plane": {"type": "origin", "plane": "xy"}, "corner": [0, 0],
   "length": 10, "width": 10, "height": 10, "operation": "new_body"}},
 {"cmd": "activate_component", "component": "C0"}]
JSON
"$CLI" run "$WORK/shaft.json" --save "$WORK/designs/shaft.mitcad" || ui_fail "shaft.mitcad was not made"
cat > "$WORK/housing.json" << 'JSON'
[{"cmd": "activate_component", "component": "C0"},
 {"cmd": "create_component", "name": "Plate"},
 {"cmd": "add_feature", "def": {"type": "box", "plane": {"type": "origin", "plane": "xy"}, "corner": [0, 0],
   "length": 40, "width": 40, "height": 5, "operation": "new_body"}},
 {"cmd": "activate_component", "component": "C0"},
 {"cmd": "insert_component", "path": "shaft.mitcad", "transform": [[1, 0, 0, 0], [0, 1, 0, 0], [0, 0, 1, 5]]},
 {"cmd": "insert_component", "path": "motor-mount.mitcad", "transform": [[1, 0, 0, 20], [0, 1, 0, 0], [0, 0, 1, 5]]}]
JSON
# In the designs' folder: the links are their file names.
(cd "$WORK/designs" && "$CLI" run "$WORK/housing.json" --save "$WORK/designs/housing.mitcad") ||
  ui_fail "housing.mitcad was not made"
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

export MITCAD_CLOUD_SERVICE=$SERVICE
export MITCAD_TEST_CLOUD_ENABLED=1
export MITCAD_TEST_KEYCHAIN=off
export MITCAD_TEST_CLOUD_BROWSER="curl -s -L -o /dev/null"
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$here/ui-scripts/cloud-open-linked-design.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --no-recovery --no-native-dialogs
# The component's tab opened, all was uploaded that is to be: no more room.
for _ in $(seq 1 1200); do
  [ -s "$WORK/opened.png" ] && break
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
[ -s "$WORK/opened.png" ] || { grep -a 'TestDriver: FAIL' "$UI_LOG" >&2; ui_fail "the component's tab did not open for editing"; }
STATE=$(find "$UI_DATA" -path '*/.mitcad/local/cloud.json' -print -quit)
[ -n "$STATE" ] || ui_fail "there is no working copy"
COPY=$(cd "$(dirname "$STATE")/../.." && pwd)
curl -s -f -X POST "$SERVICE/fake/state" > "$WORK/state.json" || ui_fail "the stand-in does not answer"
python3 -I - "$WORK/state.json" "$COPY" << 'PY' || ui_fail "the service has not the components' files"
import hashlib
import json
import os
import sys

state, copy = sys.argv[1:3]
with open(state, encoding="utf-8") as text:
    files = {f["name"]: f for f in json.load(text)["files"] if "/Gearbox/" in f["path"]}
for name in ("Z.mitcad", "Rod.mitcad"):
    with open(os.path.join(copy, name), "rb") as data:
        sha = hashlib.sha256(data.read()).hexdigest()
    if name not in files:
        sys.exit(f"{name} was not uploaded")
    if files[name]["versions"] != 1 or files[name]["sha256"] != sha:
        sys.exit(f"{name} at the service is not the file here: {files[name]}")
PY
echo "ok   the files of a new component and of a component saved as a design are uploaded"
control quota '{"limit_bytes": 10}'
echo ready > "$WORK/storage-full"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail 'the steps timed out'
wait "$UI_RUNNER" || { tail -40 "$UI_LOG" >&2; ui_fail 'the steps failed'; }
UI_RUNNER=""
ui_expect_log 'TestDriver: quit' "a linked design's tab can be edited, or its band says why not"
ui_finish "UI MitCad Cloud: the tab of a linked design"

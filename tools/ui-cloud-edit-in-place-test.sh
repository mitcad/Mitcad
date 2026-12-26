#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/MainWindowEditInPlace.cpp app/files/MainWindowProjectBom.cpp
# check-all sources: app/cloud/CloudController.cpp app/cloud/CloudController.hpp app/cloud/MainWindowCloud.cpp
# check-all sources: core/cloud/src/api.rs core/cloud/src/workcopy.rs core/cloud/src/fake core/ffi/src/cloud.rs
# check-all sources: tools/cli tools/ui-scripts/cloud-edit-in-place.mitcad-ui
# check-all sources: tools/ui-scripts/cloud-edit-in-place-housing.json tools/ui-scripts/bom-edit-bracket.json
# A linked design of a MitCad Cloud project saved with Edit in Place, or
# from the Bill of Materials, is uploaded as a save in its own tab is
# (mitcad#6898). Against the stand-in that mitcad-cli serves (cloud
# test-server), whose project Gearbox gets an assembly, housing.mitcad, and
# the shaft.mitcad it links; the steps are
# tools/ui-scripts/cloud-edit-in-place.mitcad-ui:
#   1. The shaft edited in place, Finish with Save Source: the service has
#      a new version of it, the working copy's file, and nobody holds its
#      edit lock; the assembly has none.
#   2. A cell of the shaft set in the Bill of Materials of the project: one
#      more version.
#   3. The working copy's state cannot be written: the save in place is in
#      the file, no version goes, and the status bar says so after Finish.
# The test's files are in the library's data folder, which ui_cleanup
# removes.
# Usage: tools/ui-cloud-edit-in-place-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
command -v curl > /dev/null || { echo "curl is required (apt-get install curl)" >&2; exit 2; }
WORK=$UI_DATA/cloud-edit-in-place
SERVER=""
LOCAL=""
stop_server() {
  [ -n "$SERVER" ] && kill "$SERVER" 2> /dev/null
  [ -n "$SERVER" ] && wait "$SERVER" 2> /dev/null
  SERVER=""
}
writable_again() {
  [ -n "$LOCAL" ] && chmod u+w "$LOCAL"
}
trap 'writable_again; stop_server; ui_cleanup' EXIT

mkdir -p "$WORK/designs"
"$CLI" run "$here/ui-scripts/bom-edit-bracket.json" --save "$WORK/designs/shaft.mitcad" ||
  ui_fail "the shaft was not made"
# The assembly made in the shaft's folder: the link is shaft.mitcad.
(cd "$WORK/designs" && "$CLI" run "$here/ui-scripts/cloud-edit-in-place-housing.json" \
  --save "$WORK/designs/housing.mitcad") || ui_fail "the assembly was not made"
"$CLI" cloud test-server --address-file "$WORK/address" > "$WORK/server.log" 2>&1 &
SERVER=$!
for _ in $(seq 1 100); do
  [ -s "$WORK/address" ] && break
  sleep 0.1
done
[ -s "$WORK/address" ] || { cat "$WORK/server.log"; ui_fail "the stand-in service did not start"; }
SERVICE=$(cat "$WORK/address")
# Both as Ben's newer versions of the seeded, empty designs.
for name in shaft housing; do
  python3 -I -c 'import json,sys; print(json.dumps({"as": "ben@example.invalid", "path": sys.argv[1], "content": open(sys.argv[2], encoding="utf-8").read()}))' \
    "$name.mitcad" "$WORK/designs/$name.mitcad" > "$WORK/$name.json" || ui_fail "$name.mitcad was not read"
  curl -s -f -X POST -H 'Content-Type: application/json' --data-binary "@$WORK/$name.json" "$SERVICE/fake/save" \
    > /dev/null || ui_fail "the stand-in did not take $name.mitcad"
done
echo "ok   the stand-in service at $SERVICE has the assembly and its shaft"

# service_has versions same|other: how many versions the shaft has there,
# whether its newest is the working copy's file, its edit lock free and the
# assembly as Ben saved it.
service_has() {
  curl -s -f -X POST "$SERVICE/fake/state" > "$WORK/state.json" || ui_fail "the stand-in does not answer"
  python3 -I - "$WORK/state.json" "$COPY/shaft.mitcad" "$1" "$2" << 'EOF' || ui_fail "the service has not what was saved"
import hashlib
import json
import sys

state, file, versions, content = sys.argv[1:5]
with open(state, encoding="utf-8") as text:
    files = {f["name"]: f for f in json.load(text)["files"] if "/Gearbox/" in f["path"]}
with open(file, "rb") as data:
    sha = hashlib.sha256(data.read()).hexdigest()
shaft = files["shaft.mitcad"]
print("shaft.mitcad:", shaft["versions"], "versions, lock", shaft["lock"])
if shaft["versions"] != int(versions):
    sys.exit(f"expected {versions} versions of the shaft")
if (shaft["sha256"] == sha) != (content == "same"):
    sys.exit(f"the shaft's newest version and its file here: expected {content}")
if shaft["lock"] is not None:
    sys.exit("the shaft's edit lock is still held")
if files["housing.mitcad"]["versions"] != 2:
    sys.exit("the assembly got a version of its own")
EOF
}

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
export MITCAD_TEST_INPUT=$here/ui-scripts/cloud-edit-in-place.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp

echo "--- 1. The shaft edited in place, saved at Finish"
reached uploaded.png "the save in place was not uploaded"
STATE=$(find "$UI_DATA" -path '*/.mitcad/local/cloud.json' -print -quit)
[ -n "$STATE" ] || ui_fail "there is no working copy"
COPY=$(cd "$(dirname "$STATE")/../.." && pwd)
service_has 3 same
echo "ok   the linked design's file is uploaded as a new version"
: > "$WORK/checked"

echo "--- 2. A cell of the shaft in the Bill of Materials"
reached listed.png "the change from the Bill of Materials was not uploaded"
service_has 4 same
echo "ok   the change from the Bill of Materials is uploaded as a new version"

echo "--- 3. The save cannot be queued"
LOCAL=$COPY/.mitcad/local
chmod a-w "$LOCAL" || ui_fail "the working copy's state stays writable"
: > "$WORK/queue-refused"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail 'the steps timed out'
wait "$UI_RUNNER" || { tail -40 "$UI_LOG" >&2; ui_fail 'the steps failed'; }
UI_RUNNER=""
ui_expect_log 'TestDriver: quit' 'the user is told that the save is not queued'
service_has 4 other
echo "ok   the save is in the file on this computer, and no version went"
ui_finish "UI MitCad Cloud: linked designs saved in place"

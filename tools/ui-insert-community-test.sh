#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/LibraryDialogs.cpp app/files/MainWindowLibraries.cpp
# check-all sources: app/cloud core/cloud core/ffi/src/cloud.rs tools/cli
# Insert from Community (mitcad#2360) on Xvfb against the stand-in for the
# service that mitcad-cli serves (cloud test-server --scenario community),
# with fresh preferences (MitCad Cloud off), the keychain off and curl as
# the browser of the sign-in: the shared steps
# tools/ui-scripts/insert-community.mitcad-ui (also run on Windows and
# macOS): no MitCad Cloud tab in Browse Components while off and nothing
# asked; Turn on MitCad Cloud; Insert from Community on the MitCad Cloud
# tab with the published projects only, Show drafts with the draft marked;
# the search; Insert forks the part, fetches it into the cache of Community
# parts and inserts it linked with its license and attribution in its
# component's properties, as one undo step; inserted again from the cache;
# Sign Out takes the tab away. Then the cache holds the part with its record
# and attribution, and the stand-in one fork of Ada's.
# Usage: tools/ui-insert-community-test.sh

source "$(dirname "$0")/ui-test-lib.sh"
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
command -v curl > /dev/null || { echo "curl is required (apt-get install curl)" >&2; exit 2; }
mkdir -p "$root/build"
WORK=$(mktemp -d "$root/build/ui-insert-community.XXXXXX")
SERVER=""
stop_server() {
  [ -n "$SERVER" ] && kill "$SERVER" 2> /dev/null
  [ -n "$SERVER" ] && wait "$SERVER" 2> /dev/null
  SERVER=""
}
trap 'stop_server; ui_cleanup; rm -rf -- "${WORK:?}"' EXIT

"$CLI" cloud test-server --address-file "$WORK/address" --scenario community > "$WORK/server.log" 2>&1 &
SERVER=$!
for _ in $(seq 1 100); do
  [ -s "$WORK/address" ] && break
  sleep 0.1
done
[ -s "$WORK/address" ] || { cat "$WORK/server.log"; ui_fail "the stand-in service did not start"; }
SERVICE=$(cat "$WORK/address")
echo "ok   the stand-in service at $SERVICE"

export MITCAD_CLOUD_SERVICE=$SERVICE MITCAD_TEST_KEYCHAIN=off
export MITCAD_TEST_CLOUD_BROWSER="curl -s -L -o /dev/null"
export MITCAD_THUMBNAIL_DIR=$WORK/thumbnails
export MITCAD_COMMUNITY_PARTS_DIR=$WORK/parts
# The preference decides (off with fresh preferences), not the test hook.
unset MITCAD_TEST_CLOUD_ENABLED MITCAD_START_PAGE
export MITCAD_CLOUD_AVAILABLE=1 # MitCad Cloud available for the run whatever this computer's preference says (mitcad#2988)

ui_start_display
MITCAD_TEST_INPUT=$here/ui-scripts/insert-community.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_start_app --ui=qt --no-mcp
for _ in $(seq 1 1000); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "the steps of insert-community.mitcad-ui timed out"
wait "$UI_RUNNER" || { tail -40 "$UI_LOG" >&2; ui_fail "the steps of insert-community.mitcad-ui failed"; }
UI_RUNNER=""

ui_expect_log 'Library browser views: Installed | Community | Favorites | MitCad Cloud' 'the MitCad Cloud tab once MitCad Cloud is on'
ui_expect_log 'Insert from Community cards: 5 of 5 ' 'the five published projects as cards'
ui_expect_log 'Desk organizer (draft)' 'Show drafts lists the draft, marked'
ui_expect_log 'Insert from Community details: p4 Hex key holder; license MIT; insert' 'the details with Insert'
ui_expect_log 'Inserted component hex-key-holder (linked) from the Community p4, license MIT' 'the part inserted linked'
ui_expect_log 'Insert from Community properties of hex-key-holder: Title, Author, License, Attribution,' 'its license and attribution kept'
ui_expect_log 'Undo: Insert Hex key holder from the Community' 'one undo step'
ui_expect_log 'Cloud community: part p4 from the cache' 'inserted again from the cache'
ui_expect_log 'TestDriver: done' 'the shared steps'
if grep -qE 'refresh_token|access_token|Bearer ' "$UI_LOG"; then
  ui_fail 'a token is in the log'
fi
echo "ok   no token in the log"

# The part in the cache with its record and attribution, by the core's
# layout (<cache>/<service key>/<publication id>/).
record=$(find "$WORK/parts" -name community-part.json -print -quit)
[ -n "$record" ] || ui_fail "no part kept in $WORK/parts"
part=$(dirname "$record")
[ -f "$part/hex-key-holder.mitcad" ] || ui_fail "the part's design is not in $part"
grep -q 'Hex key holder by Cleo Example' "$part/ATTRIBUTION.txt" || ui_fail "the part's attribution in $part"
python3 -I -c 'import json,sys; r=json.load(open(sys.argv[1])); p=r["publication"]; sys.exit(0 if r["format"] == "mitcad-community-part" and p["short_id"] == "p4" and p["licence"] == "MIT" and p["author"] == "Cleo Example" else 1)' \
  "$record" || { cat "$record"; echo; ui_fail "the part's record"; }
echo "ok   the part kept in the cache with its record and attribution"

curl -s -X POST -H 'Content-Type: application/json' -d '{}' "$SERVICE/fake/community" > "$WORK/fake.json" ||
  ui_fail "the stand-in's control community"
python3 -I -c 'import json,sys; s=json.load(open(sys.argv[1])); f=s["forks"]; sys.exit(0 if len(f) == 1 and f[0]["publication"] == "p4" and f[0]["account"] == "Ada Example" else 1)' \
  "$WORK/fake.json" || { cat "$WORK/fake.json"; echo; ui_fail "one fork of Ada's"; }
echo "ok   one fork of Ada's, inserted twice"
ui_finish 'UI Insert from Community: the MitCad Cloud tab of Browse Components, drafts, Insert with its license and attribution, the cache'

#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cloud/LibraryPreviews.cpp app/files/LibraryDialogs.cpp app/library/PartPicker.cpp
# check-all sources: core/cloud/src/fake tools/ui-scripts/community-library-pictures.mitcad-ui
# check-all sources: tools/ui-scripts/community-library-pictures-update.mitcad-ui
# A Community component's picture changed by MitCad Cloud after it was kept
# (mitcad#4684), against the stand-in for the service that mitcad-cli
# serves (cloud test-server, its libraries scenario), on Xvfb, in two runs:
# the first (tools/ui-scripts/community-library-pictures.mitcad-ui) fetches
# the Hex bolt's picture in Insert from Library and keeps it with its ETag;
# then the stand-in renders the picture again without a new version
# (/fake/library-previews); the second
# (tools/ui-scripts/community-library-pictures-update.mitcad-ui) shows the
# kept picture without asking, Update fetches the changed one and the tile
# shows it, a second Update gets a 304 and downloads nothing.
# The second run goes on with a library on this computer, many-pins 1.0.0,
# whose newer versions the stand-in then offers (/fake/library-newer,
# mitcad#6793): while the pictures are refused as too many requests (429,
# mitcad#7304) the tiles keep theirs and none is told as failed; once they
# are answered, the window opened again shows 1.1.0's in the tiles and
# the details as the wait ends, with only pictures and catalogue answers
# downloaded (/fake/state's blob_reads) and every picture asked for with the
# account's sign-in (its preview_reads). Then Update (mitcad#6917) in the open window
# downloads 1.2.0 and no library that is not on this computer; a second one
# downloads nothing, and a third stops at the used-up daily download limit
# (/fake/library-downloads).
#
# UI_PICTURES=<folder> keeps the pictures of Update's report
# (tools/ui-library-download-look.sh).
#
# git's configuration, HOME and the caches are the test's own.
# Usage: tools/ui-community-library-pictures-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
command -v curl > /dev/null || { echo "curl is required (apt-get install curl)" >&2; exit 2; }
work=$(mktemp -d "${TMPDIR:-/tmp}/mitcad-ui-community-library-pictures.XXXXXX")
SERVER=""
stop_server() {
  [ -n "$SERVER" ] && kill "$SERVER" 2> /dev/null
  [ -n "$SERVER" ] && wait "$SERVER" 2> /dev/null
  SERVER=""
}
trap 'stop_server; ui_cleanup; rm -rf -- "${work:?}"' EXIT
export HOME=$work/home
export XDG_CACHE_HOME=$work/cache-home
mkdir -p "$HOME" "$XDG_CACHE_HOME"
export GIT_CONFIG_GLOBAL=$work/gitconfig
export GIT_CONFIG_NOSYSTEM=1
unset EMAIL GIT_AUTHOR_NAME GIT_AUTHOR_EMAIL GIT_COMMITTER_NAME GIT_COMMITTER_EMAIL GIT_DIR GIT_WORK_TREE MITCAD_GIT
printf '[user]\n\tname = Ada Tester\n\temail = ada@example.invalid\n[init]\n\tdefaultBranch = main\n' \
  > "$GIT_CONFIG_GLOBAL"
export MITCAD_LIBRARIES_DIR=$work/libraries
export MITCAD_COMMUNITY_LIBRARIES_DIR=$work/community-libraries

echo "--- The stand-in service"
rm -f "$work/address"
"$CLI" cloud test-server --address-file "$work/address" --scenario libraries > "$work/server.log" 2>&1 &
SERVER=$!
for _ in $(seq 1 100); do
  [ -s "$work/address" ] && break
  sleep 0.1
done
[ -s "$work/address" ] || { cat "$work/server.log"; ui_fail "the stand-in service did not start"; }
SERVICE=$(cat "$work/address")
echo "ok   the stand-in service at $SERVICE"

export MITCAD_CLOUD_SERVICE=$SERVICE
export MITCAD_TEST_CLOUD_ENABLED=1
export MITCAD_TEST_KEYCHAIN=off
export MITCAD_TEST_CLOUD_BROWSER="curl -s -L -o /dev/null"
export MITCAD_TEST_WORK=$work

# control what body: the stand-in's control /fake/<what>, its answer.
control() {
  curl -sf -X POST -H 'Content-Type: application/json' -d "$2" "$SERVICE/fake/$1" ||
    ui_fail "the stand-in's control $1 failed"
}
# How many files of libraries and projects the stand-in has sent.
blob_reads() {
  control state '{}' | python3 -I -c 'import json, sys; print(json.load(sys.stdin)["blob_reads"])'
}

# How many pictures the stand-in was asked for with an account's sign-in
# (signed_in) or without one (without).
preview_reads() {
  control state '{}' | python3 -I -c 'import json, sys; print(json.load(sys.stdin)["preview_reads"][sys.argv[1]])' "$1"
}

# answer_step: what the running script asked for with its picture
# step-<name>.png (its steps 5 to 10), once each, answered with did-<name>.
answer_step() {
  local name
  for name in got refused answered newer again limit; do
    [ -e "$work/step-$name.png" ] && [ ! -e "$work/did-$name" ] || continue
    case "$name" in
      got)
        python3 -I -c '
import json
pins = [f"pin-{n:02}" for n in range(1, 41)]
print(json.dumps({
    "design": {"format": "mitcad", "version": 2, "parameters": [], "features": []},
    "manifest": {
        "format": "mitcad-library", "version": 1, "id": "many-pins", "name": "Many pins",
        "license": "MIT", "library_version": "1.0.0",
        "categories": [{"id": "pins", "name": "Fasteners/Pins"}],
        "components": [{"id": pin, "path": f"pins/{pin}.mitcad", "name": pin.replace("-", " ").capitalize(),
                        "category": "pins", "preview": f"previews/{pin}.png"} for pin in pins]}}))' \
          > "$work/many-pins.json"
        control library-add "@$work/many-pins.json" > "$work/control.log"
        "$CLI" cloud command "{\"cmd\": \"community_library_fetch\", \"service\": \"$SERVICE\",
          \"library\": \"many-pins\", \"version\": \"1.0.0\", \"cache\": \"$MITCAD_LIBRARIES_DIR\"}" \
          > "$work/make.log" 2>&1 || { cat "$work/make.log" >&2; ui_fail "many-pins 1.0.0 was not got"; }
        blob_reads > "$work/reads-before"
        preview_reads signed_in > "$work/previews-signed-before"
        preview_reads without > "$work/previews-without-before"
        ;;
      refused)
        control library-previews '{"too_many": 2}' > "$work/control.log"
        control library-newer '{"library": "many-pins", "version": "1.1.0", "width": 200}' >> "$work/control.log"
        ;;
      answered) control library-previews '{"too_many": 0}' > "$work/control.log" ;;
      newer)
        # Before Update: only pictures and catalogue answers were sent.
        blob_reads > "$work/reads-pictures"
        preview_reads signed_in > "$work/previews-signed-after"
        preview_reads without > "$work/previews-without-after"
        control library-newer '{"library": "many-pins", "version": "1.2.0", "width": 240}' > "$work/control.log"
        ;;
      again) blob_reads > "$work/reads-updated" ;;
      limit)
        blob_reads > "$work/reads-again"
        control library-newer '{"library": "many-pins", "version": "1.3.0", "width": 260}' > "$work/control.log"
        control library-downloads '{"used_up": true}' >> "$work/control.log"
        ;;
    esac
    : > "$work/did-$name"
  done
}

# run_steps script what: one run of the app with the steps of `script`.
run_steps() {
  MITCAD_TEST_INPUT=$here/ui-scripts/$1 ui_start_app --ui=qt --no-mcp --demo
  for _ in $(seq 1 600); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    answer_step
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "$2: the driver timed out"
  wait "$UI_RUNNER" || { tail -n 60 "$UI_LOG" >&2; ui_fail "$2: the driver failed"; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$2"
}

ui_start_display

echo "--- 1. The picture fetched and kept"
run_steps community-library-pictures.mitcad-ui 'the first run'
ui_expect_log 'Library preview fetched: example-bolts/hex-bolt' "the Hex bolt's picture fetched"
ui_expect_log 'Part picker picture of example-bolts/hex-bolt: 128x96 from the kept file' 'the tile shows it'
validators=$(find "$XDG_CACHE_HOME" -path '*/library-previews/*.json' | head -n 1)
[ -n "$validators" ] || ui_fail "no validators kept beside the picture"
grep -q '"etag":"\\"' "$validators" || { cat "$validators"; ui_fail "the picture's ETag is not kept"; }
first_etag=$(cat "$validators")
echo "ok   the picture's ETag kept beside it"

echo "--- 2. The service renders the picture again"
rendered=$(curl -s -X POST -H 'Content-Type: application/json' -d '{"library": "example-bolts"}' \
  "$SERVICE/fake/library-previews")
case "$rendered" in
  *'"previews":1'*) echo "ok   the stand-in rendered the picture again" ;;
  *) ui_fail "the stand-in did not render the picture again: $rendered" ;;
esac

echo "--- 3. Update fetches the changed picture, then a 304"
run_steps community-library-pictures-update.mitcad-ui 'the second run'
ui_expect_log 'Library preview fetched: example-bolts/hex-bolt' 'Update fetched the changed picture'
ui_expect_log 'Part picker picture of example-bolts/hex-bolt: 160x120 from the kept file' 'the tile shows the new picture'
ui_expect_log 'Library preview unchanged: example-bolts/hex-bolt' 'the second Update got a 304'
[ "$(cat "$validators")" != "$first_etag" ] || ui_fail "the new picture's ETag is not kept"
echo "ok   the new picture's ETag kept"

echo "--- 4. The newer version's pictures, and nothing else of it"
ui_expect_log 'Library previews refused as too many requests: none asked for in the next 2 s' 'the refused pictures'
ui_expect_log 'Part picker picture of many-pins/pin-01: 200x150 from the kept file' "the tile shows 1.1.0's picture"
ui_expect_log 'Library browser details picture of many-pins/pin-01: version 1.1.0, 200x150' "the details show 1.1.0's"
same_reads() { # before after what
  [ -s "$work/$1" ] && [ "$(cat "$work/$1")" = "$(cat "$work/$2")" ] ||
    ui_fail "$3: $(cat "$work/$1") reads before, $(cat "$work/$2") after"
  echo "ok   $3: none"
}
same_reads reads-before reads-pictures "a library's files downloaded before Update"
same_reads previews-without-before previews-without-after "pictures asked for without the account's sign-in"
[ "$(cat "$work/previews-signed-after")" -ge "$(($(cat "$work/previews-signed-before") + 40))" ] ||
  ui_fail "the pictures were not asked for with the account's sign-in"
echo "ok   the pictures asked for with the account's sign-in"

echo "--- 5. Update downloads the newer version, once"
[ "$(cat "$work/reads-updated")" -gt "$(cat "$work/reads-pictures")" ] || ui_fail "Update downloaded no file"
same_reads reads-updated reads-again "a library's files downloaded by the second Update"
"$CLI" library list --libraries "$MITCAD_LIBRARIES_DIR" --json > "$work/list.log" 2>&1 ||
  { cat "$work/list.log" >&2; ui_fail "the library cache was not listed"; }
for version in 1.0.0 1.2.0; do
  grep -qF "v$version" "$work/list.log" ||
    { cat "$work/list.log" >&2; ui_fail "many-pins $version is not in the cache"; }
done
grep -qE 'v1\.[13]\.0' "$work/list.log" && { cat "$work/list.log" >&2; ui_fail "another version was downloaded"; }
grep -q 'example-bolts' "$work/list.log" &&
  { cat "$work/list.log" >&2; ui_fail "a library that was not on this computer was downloaded"; }
echo "ok   the library cache has many-pins 1.0.0 and 1.2.0 only"
if [ -n "${UI_PICTURES:-}" ]; then
  mkdir -p "$UI_PICTURES"
  cp "$work/look-report.png" "$UI_PICTURES/update-report.png"
  cp "$work/look-limit.png" "$UI_PICTURES/update-report-limit.png"
fi
grep -qE 'refresh_token|access_token|Bearer ' "$UI_LOG" && ui_fail 'a token is in the log'

ui_finish "UI Community Library pictures fetched again on Update"

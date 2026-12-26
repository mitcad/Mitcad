#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/LibraryDialogs.cpp app/files/Libraries.cpp app/files/MainWindowLibraries.cpp
# check-all sources: app/cloud/CloudLibraryData.cpp app/cloud/CloudCommunity.cpp app/cloud/CommunityCatalogue.cpp
# check-all sources: app/library/PartGridLook.cpp app/library/PartPicker.cpp
# check-all sources: core/cloud core/vcs core/ffi/src/cloud.rs tools/cli tools/ui-scripts/subscriber-library.mitcad-ui
# check-all sources: tools/ui-scripts/subscriber-library-update.mitcad-ui
# A library for Pro subscribers that is on this computer, without a
# subscription (mitcad#6093), on Xvfb against the stand-in for the service
# that mitcad-cli serves (cloud test-server, its subscriber-libraries
# scenario), by the steps tools/ui-scripts/subscriber-library.mitcad-ui: the
# version on this computer is chosen and inserted, signed out; the newer one
# says that it needs a subscription in the Version row, and Download on it and
# Components in This Design say the same, getting nothing; with a
# subscription the tile shows the newer version's picture (mitcad#6793).
# Before that the check box Show Pro and Enterprise libraries and the badges on the tiles;
# last MitCad Cloud's switch turned off while the application runs, which
# takes the check box, the badges and the words away and leaves the version
# on this computer; and a catalog of more than one page (mitcad#6700): its
# groups in the tree at once with the check box, whichever group is shown,
# and their components when they are opened.
# A second run, started signed out (subscriber-library-update.mitcad-ui,
# mitcad#6917), with a library for everybody beside it on this computer, both
# with a newer version: Update asks to sign in once for both, then downloads
# the open one and names the other with the subscription it needs.
#
# UI_PICTURES=<folder> keeps the picture of that report
# (tools/ui-library-download-look.sh).
#
# git's configuration, HOME and the caches are the test's own.
# Usage: tools/ui-subscriber-library-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
command -v curl > /dev/null || { echo "curl is required (apt-get install curl)" >&2; exit 2; }
work=$(mktemp -d "${TMPDIR:-/tmp}/mitcad-ui-subscriber-library.XXXXXX")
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
"$CLI" cloud test-server --address-file "$work/address" --scenario subscriber-libraries > "$work/server.log" 2>&1 &
SERVER=$!
for _ in $(seq 1 100); do
  [ -s "$work/address" ] && break
  sleep 0.1
done
[ -s "$work/address" ] || { cat "$work/server.log"; ui_fail "the stand-in service did not start"; }
SERVICE=$(cat "$work/address")
echo "ok   the stand-in service at $SERVICE"

echo "--- precision-pins 1.0.0 in the library cache, as got during a subscription"
control() {
  curl -sf -o /dev/null -H 'Content-Type: application/json' -d "$2" "$SERVICE/fake/$1" ||
    ui_fail "the stand-in's control $1 failed"
}
# The command line has no sign-in: the version is open while it is got.
control library-access '{"library": "precision-pins", "version": "1.0.0", "access": "everyone"}'
"$CLI" cloud command "{\"cmd\": \"community_library_fetch\", \"service\": \"$SERVICE\",
  \"library\": \"precision-pins\", \"version\": \"1.0.0\", \"cache\": \"$MITCAD_LIBRARIES_DIR\"}" \
  > "$work/make.log" 2>&1 || { cat "$work/make.log" >&2; ui_fail "precision-pins 1.0.0 was not got"; }
control library-access '{"library": "precision-pins", "version": "1.0.0", "access": "pro"}'
# The level it would have been got with, kept beside the clone.
clone=$(find "$MITCAD_LIBRARIES_DIR" -maxdepth 3 -name HEAD | head -n 1)
[ -n "$clone" ] || ui_fail "no clone of precision-pins in the library cache"
printf '{"1.0.0":"pro"}' > "$(dirname "$clone")/mitcad-access.json"
control precision-pins '{"version": "1.1.0", "access": "pro"}'
echo "ok   precision-pins 1.0.0 on this computer, 1.1.0 for Pro subscribers in the service"

# add_library ID GROUP COUNT ACCESS: a library of COUNT components in GROUP.
add_library() {
  local components="" n
  for n in $(seq -w 1 "$3"); do
    components+="${components:+,}{\"id\": \"$1-$n\", \"path\": \"parts/$1-$n.mitcad\", \"name\": \"$2 $n\", \"category\": \"all\"}"
  done
  control library-add "{\"manifest\": {\"format\": \"mitcad-library\", \"version\": 1, \"id\": \"$1\",
    \"name\": \"$2\", \"license\": \"MIT\", \"library_version\": \"1.0.0\",
    \"categories\": [{\"id\": \"all\", \"name\": \"$2\"}], \"components\": [$components]}, \"design\": {}}"
  control library-access "{\"library\": \"$1\", \"version\": \"1.0.0\", \"access\": \"$4\"}"
}

export MITCAD_CLOUD_SERVICE=$SERVICE
export MITCAD_TEST_CLOUD_ENABLED=1
export MITCAD_TEST_KEYCHAIN=off
export MITCAD_TEST_CLOUD_BROWSER="curl -s -L -o /dev/null"
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/subscriber-library.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  # Step 4: a Pro subscription while the script looks at the tile.
  if [ -e "$work/subscribe.png" ] && [ ! -e "$work/subscribed" ]; then
    control library-subscription '{"level": "pro"}'
    : > "$work/subscribed"
  fi
  # Step 5: the script's picture asks for MitCad Cloud's switch off.
  if [ -e "$work/switch-off.png" ] && [ ! -e "$work/switched-off" ]; then
    control library-subscription '{}'
    control library-shown '{"shown": false}'
    : > "$work/switched-off"
  fi
  # Step 6: three libraries more, the switch on again.
  if [ -e "$work/catalog-grows.png" ] && [ ! -e "$work/catalog-grown" ]; then
    add_library workshop-grid Workshop 50 everyone
    add_library drive-motors Motors 50 pro
    add_library lifting-gear Lifting 6 enterprise
    control library-shown '{"shown": true}'
    : > "$work/catalog-grown"
  fi
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "the driver timed out"
wait "$UI_RUNNER" || { tail -n 60 "$UI_LOG" >&2; ui_fail "the driver failed"; }
UI_RUNNER=""
ui_expect_log 'TestDriver: done' "the steps"
# Step 6: the tree's first groups after the check box, before any page.
at_once=$(sed 's/\r$//' "$UI_LOG" | awk '/Library browser: Pro and Enterprise libraries listed$/ { found = ""; on = 1; next }
  /Library browser: [0-9]+ Community components$/ { on = 0 }
  on && found == "" && /Part picker groups: / { found = $0 }
  END { print found }')
case "$at_once" in
  *"Lifting (6), Motors (50), Workshop (50)"*) echo "ok   the check box brings the closed groups at once" ;;
  *) ui_fail "the check box did not bring the closed groups before the catalog's answer: $at_once" ;;
esac
grep -qE 'refresh_token|access_token|Bearer ' "$UI_LOG" && ui_fail 'a token is in the log'

echo "--- Update, signed out: example-bolts 1.0.0 on this computer too, 1.1.0 in the service"
"$CLI" cloud command "{\"cmd\": \"community_library_fetch\", \"service\": \"$SERVICE\",
  \"library\": \"example-bolts\", \"version\": \"1.0.0\", \"cache\": \"$MITCAD_LIBRARIES_DIR\"}" \
  > "$work/make.log" 2>&1 || { cat "$work/make.log" >&2; ui_fail "example-bolts 1.0.0 was not got"; }
control library-newer '{"library": "example-bolts", "version": "1.1.0", "width": 200}'
MITCAD_TEST_INPUT=$here/ui-scripts/subscriber-library-update.mitcad-ui ui_start_app --ui=qt --no-mcp
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "Update: the driver timed out"
wait "$UI_RUNNER" || { tail -n 60 "$UI_LOG" >&2; ui_fail "Update: the driver failed"; }
UI_RUNNER=""
ui_expect_log 'TestDriver: done' "Update's steps"
# Two presses of Update, each with two libraries: two questions.
asked=$(grep -c '^Library browser update: a newer version needs a sign-in$' "$UI_LOG")
[ "$asked" = 2 ] || ui_fail "the sign-in was asked for $asked times in two updates of two libraries"
echo "ok   the sign-in asked for once in each update"
"$CLI" library list --libraries "$MITCAD_LIBRARIES_DIR" --json > "$work/list.json" 2> "$work/list.log" ||
  { cat "$work/list.log" >&2; ui_fail "the library cache was not listed"; }
python3 -I -c '
import json, sys
found = {}
def walk(node):
    if isinstance(node, dict):
        if "versions" in node and "url" in node:
            found[node["url"].rsplit("/", 1)[-1]] = sorted(v.get("label", "") for v in node["versions"])
        for value in node.values():
            walk(value)
    elif isinstance(node, list):
        for value in node:
            walk(value)
walk(json.load(open(sys.argv[1], encoding="utf-8")))
wanted = {"example-bolts": ["v1.0.0", "v1.1.0"], "precision-pins": ["v1.0.0"]}
sys.exit(0 if found == wanted else f"the library cache holds {found}")' "$work/list.json" ||
  ui_fail "Update did not download example-bolts 1.1.0 alone"
echo "ok   example-bolts 1.1.0 downloaded, precision-pins 1.1.0 not"
grep -qE 'refresh_token|access_token|Bearer ' "$UI_LOG" && ui_fail 'a token is in the log'
if [ -n "${UI_PICTURES:-}" ]; then
  mkdir -p "$UI_PICTURES"
  cp "$work/look-needs.png" "$UI_PICTURES/update-report-needs.png"
fi

ui_finish "UI subscriber library test"

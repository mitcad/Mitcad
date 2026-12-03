#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cloud app/files/FileOpenFilter.cpp app/main.cpp core/cloud core/ffi/src/cloud.rs tools/cli
# MitCad links (mitcad#2403) against the stand-in for the service that
# mitcad-cli serves (cloud test-server --scenario links), on Xvfb:
#   1. A fresh MitCad started with a link to someone else's public design:
#      signed in first, the link's panel lists the publication's designs
#      (mitcad#2459), Cancel; the stand-in sent no file and forked nothing
#      (tools/ui-scripts/cloud-links-cancel.mitcad-ui).
#   2. The shared steps tools/ui-scripts/cloud-links.mitcad-ui (also run on
#      Windows and macOS): a link to a project Ada edits opened without a
#      question (the working copy with the design, selected in the Projects
#      panel, version 1 beside it); a later start with someone else's
#      public design hands its link to the running MitCad through the local
#      socket and ends, its panel lists the designs, and the other design
#      chosen opens as a copy in a new tab; a hostile link is refused;
#      Preferences › Links off and MitCad Cloud off say which setting turns
#      them on.
#   Each start's link carries a hand-over id the wrapper got from the
#   stand-in, as the "Opening ... in MitCad" page gets one (mitcad#2460): the
#   stand-in then holds received, cancelled (1) and received, opened (2).
# Usage: tools/ui-cloud-links-test.sh
source "$(dirname "$0")/ui-test-lib.sh"
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
command -v curl > /dev/null || { echo "curl is required (apt-get install curl)" >&2; exit 2; }
mkdir -p "$root/build"
WORK=$(mktemp -d "$root/build/ui-cloud-links.XXXXXX")
mkdir -p "$WORK/shots"
SERVER=""
stop_server() {
  [ -n "$SERVER" ] && kill "$SERVER" 2> /dev/null
  [ -n "$SERVER" ] && wait "$SERVER" 2> /dev/null
  SERVER=""
}
trap 'stop_server; ui_cleanup; rm -rf -- "${WORK:?}"' EXIT

# A fresh stand-in, its address in SERVICE and the links in MITCAD_LINK_*.
start_server() {
  stop_server
  rm -f "$WORK/address"
  "$CLI" cloud test-server --address-file "$WORK/address" --scenario links > "$WORK/server.log" 2>&1 &
  SERVER=$!
  for _ in $(seq 1 100); do
    [ -s "$WORK/address" ] && break
    sleep 0.1
  done
  [ -s "$WORK/address" ] || { cat "$WORK/server.log"; ui_fail "the stand-in service did not start"; }
  SERVICE=$(cat "$WORK/address")
  export MITCAD_CLOUD_SERVICE=$SERVICE
  eval "$(curl -s -X POST "$SERVICE/fake/state" | python3 -I -c '
import json, sys
s = json.load(sys.stdin)
project = lambda name: next(i for p, i in s["project_ids"].items() if p.endswith("/" + name))
file = lambda name: next(f["id"] for f in s["files"] if f["name"] == name)
own = "mitcad://cloud/open?project=%s&file=%s&version=1" % (project("Gearbox"), file("housing.mitcad"))
other = "mitcad://cloud/open?project=%s&file=%s" % (project("Hex key holder"), file("hex-key-holder.mitcad"))
hostile = "mitcad://cloud/open?project=%s&host=127.0.0.1" % project("Gearbox")
print("export MITCAD_LINK_OWN=\x27%s\x27 MITCAD_LINK_OTHER=\x27%s\x27 MITCAD_LINK_HOSTILE=\x27%s\x27" % (own, other, hostile))
')"
  [ -n "${MITCAD_LINK_OWN:-}" ] || ui_fail "no ids from the stand-in"
  # A hand-over id, as the web page asks for one (mitcad#2460).
  HANDOFF=$(curl -s -X POST "$SERVICE/api/v1/link-handoffs" | python3 -I -c 'import json, sys; print(json.load(sys.stdin)["id"])')
  [ -n "$HANDOFF" ] || ui_fail "no hand-over id from the stand-in"
  echo "ok   the stand-in service at $SERVICE"
}

# fetched <field>: the stand-in's count of blobs read or forks made.
fetched() {
  curl -s -X POST "$SERVICE/fake/state" | python3 -I -c 'import json,sys; print(json.load(sys.stdin)[sys.argv[1]])' "$1"
}

# handoff_states: what MitCad reported to the start's hand-over id, in
# order ("received,opened").
handoff_states() {
  curl -s -X POST "$SERVICE/fake/state" |
    python3 -I -c 'import json,sys; print(",".join(json.load(sys.stdin)["handoffs"].get(sys.argv[1], [])))' "$HANDOFF"
}

wait_runner() {
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "$1 timed out"
  wait "$UI_RUNNER" || { tail -40 "$UI_LOG" >&2; ui_fail "$1 failed"; }
  UI_RUNNER=""
}

export MITCAD_TEST_CLOUD_ENABLED=1
export MITCAD_TEST_KEYCHAIN=off
export MITCAD_TEST_CLOUD_BROWSER="curl -s -L -o /dev/null"
export MITCAD_CLOUD_SHOTS=$WORK/shots
export MITCAD_COMMUNITY_PARTS_DIR=$WORK/community-parts

echo "--- 1. A fresh MitCad's link to someone else's design, Cancel in its panel"
start_server
ui_start_display
MITCAD_TEST_INPUT=$here/ui-scripts/cloud-links-cancel.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_start_app --ui=qt --no-mcp -- "$MITCAD_LINK_OTHER&handoff=$HANDOFF"
wait_runner 'the cancelled link'
ui_expect_log 'Cloud link panel: shown, 2 designs' "the panel listed the publication's designs"
ui_expect_log 'Cloud link: answer: cancel' 'Cancel answered'
[ "$(handoff_states)" = received,cancelled ] || ui_fail "the page heard $(handoff_states), not received,cancelled"
echo "ok   the page heard received, cancelled"
[ "$(fetched blob_reads)" = 0 ] || ui_fail "the cancelled link fetched files"
[ "$(fetched forks)" = 0 ] || ui_fail "the cancelled link forked a project"
echo "ok   Cancel fetched nothing"
grep -q 'Links: listening for the links of later starts' "$UI_LOG" || ui_fail 'MitCad did not listen for links'

echo "--- 2. The shared steps"
start_server
MITCAD_TEST_INPUT=$here/ui-scripts/cloud-links.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_start_app --ui=qt --no-mcp -- "$MITCAD_LINK_OWN&handoff=$HANDOFF"
# Once version 1 is open, MitCad is started again with the other link: it
# hands the link to the running MitCad and ends.
for _ in $(seq 1 600); do
  grep -q 'Cloud link: opened version 1 of ' "$UI_LOG" && break
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
grep -q 'Cloud link: opened version 1 of ' "$UI_LOG" || { tail -40 "$UI_LOG" >&2; ui_fail 'the link did not open'; }
timeout 60 env -u MITCAD_TEST_INPUT -u MITCAD_TEST_STEP_MS "$UI_APP" -- "$MITCAD_LINK_OTHER" > "$WORK/second.log" 2>&1 ||
  { cat "$WORK/second.log"; ui_fail 'the later start did not end with 0'; }
grep -q 'Links: forwarded to the running MitCad' "$WORK/second.log" ||
  { cat "$WORK/second.log"; ui_fail 'the later start did not hand its link over'; }
echo "ok   a later start handed its link to the running MitCad and ended"
wait_runner 'the shared MitCad links steps'
ui_expect_log 'Cloud link: answer: open (own project)' "a project of one's own opened without a question"
ui_expect_log 'Cloud link: opened the working copy ' 'the working copy with the design'
ui_expect_log 'Cloud link: the Projects panel shows housing.mitcad' 'the design selected in the Projects panel'
ui_expect_log 'Cloud link: opened version 1 of ' 'version 1 beside it'
ui_expect_log 'Cloud link: answer: open, design hex-key-tray.mitcad' 'the design chosen in the panel'
ui_expect_log 'Cloud link: opened a copy of ' "someone else's design as a copy"
ui_expect_log 'parser: refused (unknown)' 'a hostile link refused'
ui_expect_log 'policy: refused (links are off)' 'links off'
ui_expect_log 'policy: refused (MitCad Cloud is off)' 'MitCad Cloud off'
ui_expect_log 'TestDriver: done' 'the shared MitCad links steps'
[ "$(fetched forks)" -ge 1 ] || ui_fail "the copy was not a fork"
[ "$(handoff_states)" = received,opened ] || ui_fail "the page heard $(handoff_states), not received,opened"
echo "ok   the page heard received, opened"
grep -qE 'refresh_token|access_token|Bearer ' "$UI_LOG" && ui_fail 'a token is in the log'
echo "ok   no token in the log"
ui_finish "UI MitCad links"

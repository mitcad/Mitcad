#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cloud app/files/FileOpenFilter.cpp app/main.cpp core/cloud core/ffi/src/cloud.rs tools/cli
# MitCad links (mitcad#2403) on macOS, as tools/ui-cloud-links-test.sh on
# Linux, against the stand-in for the service that mitcad-cli serves (cloud
# test-server --scenario links): a fresh MitCad started with a link to
# someone else's public design, Cancel in the link's panel (mitcad#2459;
# the stand-in sent no file and forked nothing); then the shared steps
# tools/ui-scripts/cloud-links.mitcad-ui: a link to a project Ada edits
# opened without a question, a later start handing someone else's design's
# link to the running MitCad through the local socket and the other design
# chosen in the panel opened as a copy, a hostile link refused, links off
# and MitCad Cloud off said in words. A link the system hands over (the
# Finder, a browser) comes as an
# open request instead; the TestDriver's open-link takes that way. Each
# start's link carries a hand-over id the wrapper got from the stand-in
# (mitcad#2460): the stand-in then holds received, cancelled and received,
# opened.
#
# Usage: tools/ui-macos-cloud-links-test.sh <app> <cli> <output>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-cloud-links-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=300
work=$UI_OUT/files
rm -rf "$work"
mkdir -p "$work/shots"
server=""
second=""
trap '[ -n "$server" ] && kill "$server" 2> /dev/null; [ -n "$second" ] && kill "$second" 2> /dev/null' EXIT

# A fresh stand-in; its address and the links in the environment.
start_server() {
  [ -n "$server" ] && kill "$server" 2> /dev/null
  rm -f "$work/address"
  "$cli" cloud test-server --address-file "$work/address" --scenario links > "$work/server.log" 2>&1 &
  server=$!
  for _ in $(seq 1 100); do
    [ -s "$work/address" ] && break
    sleep 0.1
  done
  [ -s "$work/address" ] || { cat "$work/server.log"; echo 'FAIL: the stand-in service did not start' >&2; exit 1; }
  export MITCAD_CLOUD_SERVICE
  MITCAD_CLOUD_SERVICE=$(cat "$work/address")
  eval "$(curl -s -X POST "$MITCAD_CLOUD_SERVICE/fake/state" | python3 -I -c '
import json, sys
s = json.load(sys.stdin)
project = lambda name: next(i for p, i in s["project_ids"].items() if p.endswith("/" + name))
file = lambda name: next(f["id"] for f in s["files"] if f["name"] == name)
own = "mitcad://cloud/open?project=%s&file=%s&version=1" % (project("Gearbox"), file("housing.mitcad"))
other = "mitcad://cloud/open?project=%s&file=%s" % (project("Hex key holder"), file("hex-key-holder.mitcad"))
hostile = "mitcad://cloud/open?project=%s&host=127.0.0.1" % project("Gearbox")
print("export MITCAD_LINK_OWN=\x27%s\x27 MITCAD_LINK_OTHER=\x27%s\x27 MITCAD_LINK_HOSTILE=\x27%s\x27" % (own, other, hostile))
')"
  [ -n "${MITCAD_LINK_OWN:-}" ] || { echo 'FAIL: no ids from the stand-in' >&2; exit 1; }
  # A hand-over id, as the web page asks for one (mitcad#2460).
  handoff=$(curl -s -X POST "$MITCAD_CLOUD_SERVICE/api/v1/link-handoffs" | python3 -I -c 'import json, sys; print(json.load(sys.stdin)["id"])')
  [ -n "$handoff" ] || { echo 'FAIL: no hand-over id from the stand-in' >&2; exit 1; }
}

fetched() {
  curl -s -X POST "$MITCAD_CLOUD_SERVICE/fake/state" | python3 -I -c 'import json,sys; print(json.load(sys.stdin)[sys.argv[1]])' "$1"
}

# What MitCad reported to the start's hand-over id, in order ("received,opened").
handoff_states() {
  curl -s -X POST "$MITCAD_CLOUD_SERVICE/fake/state" |
    python3 -I -c 'import json,sys; print(",".join(json.load(sys.stdin)["handoffs"].get(sys.argv[1], [])))' "$handoff"
}

export MITCAD_TEST_KEYCHAIN=off MITCAD_TEST_CLOUD_ENABLED=1 MITCAD_TEST_CLOUD_BROWSER="curl -s -L -o /dev/null"
export MITCAD_CLOUD_SHOTS=$work/shots MITCAD_COMMUNITY_PARTS_DIR=$work/community-parts MITCAD_TEST_STEP_MS=100

# 1. A fresh MitCad's link to someone else's design, Cancel in its panel:
# nothing fetched.
start_server
MITCAD_TEST_INPUT=$here/ui-scripts/cloud-links-cancel.mitcad-ui \
  ui_run_app cloud-links-cancel --ui=qt --no-recovery --no-mcp --no-native-dialogs -- "$MITCAD_LINK_OTHER&handoff=$handoff"
ui_expect_log '^Cloud link panel: shown, 2 designs ' "the panel listed the publication's designs"
ui_expect_log '^Cloud link: answer: cancel$' 'Cancel answered'
ui_expect_no_log 'TestDriver: FAIL' 'no failed step of the cancelled link'
if [ "$(fetched blob_reads)" = 0 ] && [ "$(fetched forks)" = 0 ]; then
  ui_pass 'Cancel fetched nothing'
else
  ui_fail 'the cancelled link fetched or forked'
fi
if [ "$(handoff_states)" = received,cancelled ]; then
  ui_pass 'the page heard received, cancelled'
else
  ui_fail "the page heard $(handoff_states), not received,cancelled"
fi

# 2. The shared steps; once version 1 is open a later start hands the other
# link to the running MitCad through the socket and ends.
start_server
(
  log=$UI_OUT/cloud-links.log
  for _ in $(seq 1 1200); do
    grep -q 'Cloud link: opened version 1 of ' "$log" 2> /dev/null && break
    sleep 0.2
  done
  env -u MITCAD_TEST_INPUT -u MITCAD_TEST_STEP_MS "$UI_APP" -ApplePersistenceIgnoreState YES -- "$MITCAD_LINK_OTHER" \
    > "$UI_OUT/cloud-links-second.log" 2>&1
  echo "exit $?" >> "$UI_OUT/cloud-links-second.log"
) &
second=$!
MITCAD_TEST_INPUT=$here/ui-scripts/cloud-links.mitcad-ui \
  ui_run_app cloud-links --ui=qt --no-recovery --no-mcp --no-native-dialogs -- "$MITCAD_LINK_OWN&handoff=$handoff"
wait "$second" 2> /dev/null
second=""
if grep -q 'Links: forwarded to the running MitCad' "$UI_OUT/cloud-links-second.log" &&
  grep -qx 'exit 0' "$UI_OUT/cloud-links-second.log"; then
  ui_pass 'a later start handed its link to the running MitCad and ended'
else
  cat "$UI_OUT/cloud-links-second.log"
  ui_fail 'the later start did not hand its link over'
fi
ui_expect_log '^Cloud link: answer: open [(]own project[)]$' "a project of one's own opened without a question"
ui_expect_log '^Cloud link: opened the working copy ' 'the working copy with the design'
ui_expect_log '^Cloud link: the Projects panel shows housing[.]mitcad$' 'the design selected in the Projects panel'
ui_expect_log '^Cloud link: opened version 1 of ' 'version 1 beside it'
ui_expect_log '^Cloud link: answer: open, design hex-key-tray[.]mitcad$' 'the design chosen in the panel'
ui_expect_log '^Cloud link: opened a copy of ' "someone else's design as a copy"
ui_expect_log 'parser: refused [(]unknown[)]' 'a hostile link refused'
ui_expect_log 'policy: refused [(]links are off[)]' 'links off'
ui_expect_log 'policy: refused [(]MitCad Cloud is off[)]' 'MitCad Cloud off'
ui_expect_log '^TestDriver: done' 'the shared MitCad links steps'
ui_expect_no_log 'TestDriver: FAIL' 'no failed MitCad links step'
if [ "$(handoff_states)" = received,opened ]; then
  ui_pass 'the page heard received, opened'
else
  ui_fail "the page heard $(handoff_states), not received,opened"
fi
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt MitCad links'

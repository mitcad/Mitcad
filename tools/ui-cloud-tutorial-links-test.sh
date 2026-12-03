#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cloud app/tutorials app/webbrowser core/cloud core/zip core/ffi/src/cloud.rs tools/cli
# MitCad Cloud tutorial links (mitcad#2401) against the stand-in for the
# service that mitcad-cli serves (cloud test-server --scenario links: the
# course "Sketch basics"), on Xvfb, with the web browser component the build
# made (UI_WEB_BROWSER, else <build>/browser-component; without one the test
# is skipped):
#   1. A fresh MitCad started with a lesson's link: the question, Cancel; the
#      stand-in sent no package and nothing was installed
#      (tools/ui-scripts/cloud-tutorial-links-cancel.mitcad-ui).
#   2. The shared steps tools/ui-scripts/cloud-tutorial-links.mitcad-ui (also
#      run on Windows and macOS): the course's link opened (signed in for the
#      download, the course installed, its first lesson started under the
#      strict policy), a later start's lesson link handed to the running
#      MitCad, Help › Tutorials listing the course, links off and MitCad
#      Cloud off said in words.
#   The start's link of 1 and 2 carries a hand-over id the wrapper got from
#   the stand-in, as the "Opening ... in MitCad" page gets one (mitcad#2460):
#   the stand-in then holds received, cancelled (1) and received, opened (2).
#   3. The course hidden on the same stand-in: its link refused, and
#      Help › Tutorials › Update removes the installed copy
#      (tools/ui-scripts/cloud-tutorial-links-hidden.mitcad-ui).
# Usage: tools/ui-cloud-tutorial-links-test.sh
source "$(dirname "$0")/ui-test-lib.sh"
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
build=$(cd "$(dirname "$UI_APP")/.." && pwd)
CLI=${UI_CLI:-$build/tools/cli/mitcad-cli}
web_browser=${UI_WEB_BROWSER:-$build/browser-component}
if ! [ -f "$web_browser/component.json" ] || ! compgen -G "$web_browser/mitcad-webbrowser.*" > /dev/null; then
  echo "SKIP: UI MitCad Cloud tutorial links: no web browser component in $web_browser"
  exit 0
fi
command -v curl > /dev/null || { echo "curl is required (apt-get install curl)" >&2; exit 2; }
mkdir -p "$root/build"
WORK=$(mktemp -d "$root/build/ui-cloud-tutorial-links.XXXXXX")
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
  COURSE=$(curl -s -X POST "$SERVICE/fake/state" | python3 -I -c 'import json, sys; print(json.load(sys.stdin)["tutorials"]["Sketch basics"])')
  [ -n "$COURSE" ] || ui_fail "no course from the stand-in"
  export MITCAD_LINK_COURSE="mitcad://cloud/tutorial?publication=$COURSE"
  export MITCAD_LINK_LESSON="mitcad://cloud/tutorial?publication=$COURSE&lesson=extrude-block"
  # A hand-over id, as the web page asks for one (mitcad#2460).
  HANDOFF=$(curl -s -X POST "$SERVICE/api/v1/link-handoffs" | python3 -I -c 'import json, sys; print(json.load(sys.stdin)["id"])')
  [ -n "$HANDOFF" ] || ui_fail "no hand-over id from the stand-in"
  echo "ok   the stand-in service at $SERVICE"
}

# handoff_states: what MitCad reported to the start's hand-over id, in
# order ("received,opened").
handoff_states() {
  curl -s -X POST "$SERVICE/fake/state" |
    python3 -I -c 'import json,sys; print(",".join(json.load(sys.stdin)["handoffs"].get(sys.argv[1], [])))' "$HANDOFF"
}

# fetched <field>: the stand-in's count of packages read.
fetched() {
  curl -s -X POST "$SERVICE/fake/state" | python3 -I -c 'import json,sys; print(json.load(sys.stdin)[sys.argv[1]])' "$1"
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
export MITCAD_TUTORIALS_DIR=$WORK/tutorials
export MITCAD_TUTORIALS_WORK_DIR=$WORK/tutorial-designs
export MITCAD_LIBRARIES_DIR=$WORK/libraries
# The component the build made, never the user's; no download.
export MITCAD_BROWSER_COMPONENT_DIR=$web_browser
export MITCAD_BROWSER_COMPONENTS_DIR=$WORK/components
export MITCAD_WEB_PROFILE_DIR=$WORK/profile
# A course from MitCad Cloud is not MitCad's public repository: its lessons
# open without the browser's sandbox in this test run (mitcad#2679).
export MITCAD_TEST_UNSANDBOXED_TUTORIALS=1
export LIBGL_ALWAYS_SOFTWARE=1

echo "--- 1. A fresh MitCad's lesson link, Cancel"
start_server
ui_start_display
MITCAD_TEST_INPUT=$here/ui-scripts/cloud-tutorial-links-cancel.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_start_app --ui=qt --no-mcp -- "$MITCAD_LINK_LESSON&handoff=$HANDOFF"
wait_runner 'the cancelled lesson link'
ui_expect_log 'Cloud link: answer: cancel' 'Cancel answered'
[ "$(handoff_states)" = received,cancelled ] || ui_fail "the page heard $(handoff_states), not received,cancelled"
echo "ok   the page heard received, cancelled"
[ "$(fetched package_reads)" = 0 ] || ui_fail "the cancelled link downloaded the course"
[ -e "$MITCAD_TUTORIALS_DIR/_cloud" ] && ui_fail "the cancelled link installed something"
echo "ok   Cancel fetched nothing"

echo "--- 2. The shared steps"
start_server
MITCAD_TEST_INPUT=$here/ui-scripts/cloud-tutorial-links.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_start_app --ui=qt --no-mcp -- "$MITCAD_LINK_COURSE&handoff=$HANDOFF"
# Once the first lesson's step started, MitCad is started again with the
# lesson's link: it hands the link to the running MitCad and ends.
for _ in $(seq 1 900); do
  grep -q 'Tutorial page says: started sketch' "$UI_LOG" && break
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
grep -q 'Tutorial page says: started sketch' "$UI_LOG" || { tail -40 "$UI_LOG" >&2; ui_fail 'the first lesson did not start'; }
timeout 60 env -u MITCAD_TEST_INPUT -u MITCAD_TEST_STEP_MS "$UI_APP" -- "$MITCAD_LINK_LESSON" > "$WORK/second.log" 2>&1 ||
  { cat "$WORK/second.log"; ui_fail 'the later start did not end with 0'; }
grep -q 'Links: forwarded to the running MitCad' "$WORK/second.log" ||
  { cat "$WORK/second.log"; ui_fail 'the later start did not hand its link over'; }
echo "ok   a later start handed its link to the running MitCad and ended"
wait_runner 'the shared tutorial links steps'
ui_expect_log "Cloud link: course $COURSE version 1 installed" 'the course installed'
ui_expect_log 'Tutorial page says: policy blocked script-src-elem' 'the remote script refused'
ui_expect_log 'Tutorial page says: eval refused' 'eval refused'
ui_expect_log 'Tutorial: opened Extrude a block' 'the second lesson opened'
ui_expect_log 'policy: refused (links are off)' 'links off'
ui_expect_log 'policy: refused (MitCad Cloud is off)' 'MitCad Cloud off'
ui_expect_log 'TestDriver: done' 'the shared tutorial links steps'
[ "$(fetched package_reads)" = 1 ] || ui_fail "the course was not downloaded exactly once"
[ "$(handoff_states)" = received,opened ] || ui_fail "the page heard $(handoff_states), not received,opened"
echo "ok   the page heard received, opened"
[ -f "$MITCAD_TUTORIALS_DIR/_cloud/$COURSE/tutorials/first-sketch/index.html" ] || ui_fail "the course is not in its folder"
grep -qE 'refresh_token|access_token|Bearer ' "$UI_LOG" && ui_fail 'a token is in the log'
echo "ok   no token in the log"

echo "--- 3. The course hidden: its link refused, Update removes it"
curl -s -X POST -H 'Content-Type: application/json' -d '{"title": "Sketch basics"}' "$SERVICE/fake/tutorials-hide" > /dev/null
MITCAD_TEST_INPUT=$here/ui-scripts/cloud-tutorial-links-hidden.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_start_app --ui=qt --no-mcp
wait_runner 'the hidden course'
ui_expect_log 'Cloud link: not opened: not_found' 'the hidden course refused'
ui_expect_log 'TestDriver: done' 'the hidden course steps'
[ -e "$MITCAD_TUTORIALS_DIR/_cloud/$COURSE" ] && ui_fail "Update did not remove the hidden course"
echo "ok   the hidden course's copy removed"
ui_finish "UI MitCad Cloud tutorial links"

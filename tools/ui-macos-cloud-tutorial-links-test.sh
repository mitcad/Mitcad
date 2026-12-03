#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cloud app/tutorials app/webbrowser core/cloud core/zip core/ffi/src/cloud.rs tools/cli
# MitCad Cloud tutorial links (mitcad#2401) on macOS, as
# tools/ui-cloud-tutorial-links-test.sh on Linux, against the stand-in for
# the service that mitcad-cli serves (cloud test-server --scenario links: the
# course "Sketch basics"), with the web browser component the build made: a
# fresh MitCad started with a lesson's link, Cancel (the stand-in sent no
# package, nothing installed); then the shared steps
# tools/ui-scripts/cloud-tutorial-links.mitcad-ui: the course's link opened
# (signed in for the download, the course installed, its first lesson
# started under the strict policy), a later start handing a lesson's link to
# the running MitCad through the local socket, Help › Tutorials listing the
# course, links off and MitCad Cloud off said in words; then the course
# hidden: its link refused and Update removing the installed copy
# (tools/ui-scripts/cloud-tutorial-links-hidden.mitcad-ui). A link the system
# hands over (a browser) comes as an open request instead; the TestDriver's
# open-link takes that way. The start's link of the first two carries a
# hand-over id the wrapper got from the stand-in (mitcad#2460): the stand-in
# then holds received, cancelled and received, opened.
#
# Usage: tools/ui-macos-cloud-tutorial-links-test.sh <app> <cli> <output> <the built web browser component>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 4 ]; then
  echo 'usage: ui-macos-cloud-tutorial-links-test.sh <app> <cli> <output> <the built web browser component>' >&2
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

# A fresh stand-in; its address, the course and its links in the
# environment.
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
  course=$(curl -s -X POST "$MITCAD_CLOUD_SERVICE/fake/state" | python3 -I -c 'import json, sys; print(json.load(sys.stdin)["tutorials"]["Sketch basics"])')
  [ -n "$course" ] || { echo 'FAIL: no course from the stand-in' >&2; exit 1; }
  export MITCAD_LINK_COURSE="mitcad://cloud/tutorial?publication=$course"
  export MITCAD_LINK_LESSON="mitcad://cloud/tutorial?publication=$course&lesson=extrude-block"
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
export MITCAD_CLOUD_SHOTS=$work/shots MITCAD_TEST_STEP_MS=100
export MITCAD_TUTORIALS_DIR=$work/tutorials MITCAD_TUTORIALS_WORK_DIR=$work/tutorial-designs
export MITCAD_LIBRARIES_DIR=$work/libraries
# The component the build made, never the user's; no download.
export MITCAD_BROWSER_COMPONENT_DIR=$4
export MITCAD_BROWSER_COMPONENTS_DIR=$work/components MITCAD_WEB_PROFILE_DIR=$work/profile
# A course from MitCad Cloud is not MitCad's public repository, and the
# macOS helpers have no sandbox yet (mitcad#2679): its lessons open in this
# test run all the same.
export MITCAD_TEST_UNSANDBOXED_TUTORIALS=1

# 1. A fresh MitCad's lesson link, Cancel: nothing fetched.
start_server
MITCAD_TEST_INPUT=$here/ui-scripts/cloud-tutorial-links-cancel.mitcad-ui \
  ui_run_app cloud-tutorial-links-cancel --ui=qt --no-recovery --no-mcp --no-native-dialogs -- "$MITCAD_LINK_LESSON&handoff=$handoff"
ui_expect_log '^Cloud link: answer: cancel$' 'Cancel answered'
ui_expect_no_log 'TestDriver: FAIL' 'no failed step of the cancelled link'
if [ "$(fetched package_reads)" = 0 ] && ! [ -e "$MITCAD_TUTORIALS_DIR/_cloud" ]; then
  ui_pass 'Cancel fetched nothing'
else
  ui_fail 'the cancelled link downloaded or installed the course'
fi
if [ "$(handoff_states)" = received,cancelled ]; then
  ui_pass 'the page heard received, cancelled'
else
  ui_fail "the page heard $(handoff_states), not received,cancelled"
fi

# 2. The shared steps; once the first lesson's step started, a later start
# hands a lesson's link to the running MitCad through the socket and ends.
start_server
(
  log=$UI_OUT/cloud-tutorial-links.log
  for _ in $(seq 1 1200); do
    grep -q 'Tutorial page says: started sketch' "$log" 2> /dev/null && break
    sleep 0.2
  done
  env -u MITCAD_TEST_INPUT -u MITCAD_TEST_STEP_MS "$UI_APP" -ApplePersistenceIgnoreState YES -- "$MITCAD_LINK_LESSON" \
    > "$UI_OUT/cloud-tutorial-links-second.log" 2>&1
  echo "exit $?" >> "$UI_OUT/cloud-tutorial-links-second.log"
) &
second=$!
MITCAD_TEST_INPUT=$here/ui-scripts/cloud-tutorial-links.mitcad-ui \
  ui_run_app cloud-tutorial-links --ui=qt --no-recovery --no-mcp --no-native-dialogs -- "$MITCAD_LINK_COURSE&handoff=$handoff"
wait "$second" 2> /dev/null
second=""
if grep -q 'Links: forwarded to the running MitCad' "$UI_OUT/cloud-tutorial-links-second.log" &&
  grep -qx 'exit 0' "$UI_OUT/cloud-tutorial-links-second.log"; then
  ui_pass 'a later start handed its link to the running MitCad and ended'
else
  cat "$UI_OUT/cloud-tutorial-links-second.log"
  ui_fail 'the later start did not hand its link over'
fi
ui_expect_log "^Cloud link: course $course version 1 installed\$" 'the course installed'
ui_expect_log '^Tutorial page says: policy blocked script-src-elem ' 'the remote script refused'
ui_expect_log '^Tutorial page says: eval refused$' 'eval refused'
ui_expect_log '^Tutorial: opened Extrude a block ' 'the second lesson opened'
ui_expect_log 'policy: refused [(]links are off[)]' 'links off'
ui_expect_log 'policy: refused [(]MitCad Cloud is off[)]' 'MitCad Cloud off'
ui_expect_log '^TestDriver: done' 'the shared tutorial links steps'
ui_expect_no_log 'TestDriver: FAIL' 'no failed tutorial links step'
if [ "$(fetched package_reads)" = 1 ] && [ -f "$MITCAD_TUTORIALS_DIR/_cloud/$course/tutorials/first-sketch/index.html" ]; then
  ui_pass 'the course downloaded once, into its own folder'
else
  ui_fail 'the course was not downloaded once into its folder'
fi
if [ "$(handoff_states)" = received,opened ]; then
  ui_pass 'the page heard received, opened'
else
  ui_fail "the page heard $(handoff_states), not received,opened"
fi

# 3. The course hidden on the same stand-in: its link refused, Update
# removes the installed copy.
curl -s -X POST -H 'Content-Type: application/json' -d '{"title": "Sketch basics"}' \
  "$MITCAD_CLOUD_SERVICE/fake/tutorials-hide" > /dev/null
MITCAD_TEST_INPUT=$here/ui-scripts/cloud-tutorial-links-hidden.mitcad-ui \
  ui_run_app cloud-tutorial-links-hidden --ui=qt --no-recovery --no-mcp --no-native-dialogs
ui_expect_log '^Cloud link: not opened: not_found$' 'the hidden course refused'
ui_expect_log '^TestDriver: done' 'the hidden course steps'
ui_expect_no_log 'TestDriver: FAIL' 'no failed step of the hidden course'
if [ -e "$MITCAD_TUTORIALS_DIR/_cloud/$course" ]; then
  ui_fail 'Update did not remove the hidden course'
else
  ui_pass "the hidden course's copy removed"
fi
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt MitCad Cloud tutorial links'

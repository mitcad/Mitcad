#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/report app/cloud core/cloud core/ffi/src/cloud.rs tools/cli
# check-all sources: tools/cli/tests/v1_boss.mitcad
# check-all sources: tools/ui-scripts/feedback-cloud.mitcad-ui tools/ui-scripts/feedback-cloud-policy.mitcad-ui
# Feedback and bug reports through MitCad Cloud (mitcad#1961) against the
# stand-in for the service that mitcad-cli serves (cloud test-server), on
# Xvfb:
#   1. The shared steps tools/ui-scripts/feedback-cloud.mitcad-ui (also run
#      on Windows and macOS): signed in, Send Feedback goes to MitCad Cloud;
#      a similar report with Me Too; the preview masked as ever with Who
#      Sees It preselected; Send uploads the screenshot and the design's zip
#      privately; Report Sent; My Reports with the team's reply, answered
#      from there, and a file added to the sent report with Add Files…
#      (mitcad#7096). The
#      stand-in then holds the files whole and private, and a visitor sees
#      the report's text and no line of the zip.
#   2. An internal error (a kernel crash, MITCAD_TEST_OCCT_CRASH=fillet)
#      offered and sent through MitCad Cloud with its duplicate key, twice
#      in two runs: the second offer says the error is known, with Look at
#      Report, and the report joins the first's issue as an occurrence.
#   3. tools/ui-scripts/feedback-cloud-policy.mitcad-ui: not signed in, the
#      tracker's path as before with Sign In… beside it; signed in as a
#      member of an organisation whose policy keeps reports private, every
#      part is private (Who Sees It shows Private only); nothing of it shows
#      to a visitor; My Reports says "Private to Example Machines". The
#      policy lacks `issue_files`: no Add Files….
#   4. With real input (xdotool): offline, the report waits; My Reports'
#      Send Now sends it once MitCad Cloud is reachable; the report, which
#      nobody has replied to, has Add Files….
#   5. --cloud-service (mitcad-cloud#36): the option over
#      MITCAD_CLOUD_SERVICE; About and the sign-in show the address in use,
#      which is not the default, and the sign-in goes there.
# The shared steps begin without an account (mitcad-cloud#36): Send Without
# an Account registers this computer's key behind the stand-in's bot check,
# the report is filed, My Reports shows the team's reply and its notices,
# and Open in MitCad Cloud opens the one-time link with the test's browser.
#
# UI_FEEDBACK_SHOTS=<folder> keeps every step's screenshot there (the
# journey reviewer's pictures; tools/ui-feedback-cloud-look.sh takes them in
# light and dark).
# Usage: tools/ui-feedback-cloud-test.sh

source "$(dirname "$0")/ui-test-lib.sh"
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
command -v curl > /dev/null || { echo "curl is required (apt-get install curl)" >&2; exit 2; }
mkdir -p "$root/build"
WORK=$(mktemp -d "${TMPDIR:-$root/build}/ui-feedback-cloud.XXXXXX") || exit 2
SHOTS=${UI_FEEDBACK_SHOTS:-$WORK/shots}
mkdir -p "$SHOTS"
DESIGN=$root/tools/cli/tests/v1_boss.mitcad
SERVER=""
stop_server() {
  [ -n "$SERVER" ] && kill "$SERVER" 2> /dev/null
  [ -n "$SERVER" ] && wait "$SERVER" 2> /dev/null
  SERVER=""
}
trap 'stop_server; ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
# The tracker of the path without an account.
mkdir -p "$XDG_CONFIG_HOME/Mitcad"
printf '[reports]\nissueUrl=https://tracker.test/mitcad/issues\n' > "$XDG_CONFIG_HOME/Mitcad/Mitcad.conf"

# start_server [scenario]: a fresh stand-in, its address in SERVICE.
start_server() {
  stop_server
  rm -f "$WORK/address"
  "$CLI" cloud test-server --address-file "$WORK/address" ${1:+--scenario "$1"} > "$WORK/server.log" 2>&1 &
  SERVER=$!
  for _ in $(seq 1 100); do
    [ -s "$WORK/address" ] && break
    sleep 0.1
  done
  [ -s "$WORK/address" ] || { cat "$WORK/server.log"; ui_fail "the stand-in service did not start"; }
  SERVICE=$(cat "$WORK/address")
  export MITCAD_CLOUD_SERVICE=$SERVICE
  echo "ok   the stand-in service at $SERVICE"
}

# fake control [json]: one of the stand-in's /fake/ controls; its answer
# in $WORK/fake.json.
fake() {
  curl -s -X POST -H 'Content-Type: application/json' -d "${2:-{\}}" "$SERVICE/fake/$1" > "$WORK/fake.json" ||
    ui_fail "the stand-in's control $1"
}

# check python-expression description: the expression over the control's
# answer (`s`) is true.
check() {
  python3 -I -c 'import json,sys; s=json.load(open(sys.argv[1])); sys.exit(0 if eval(sys.argv[2]) else 1)' \
    "$WORK/fake.json" "$1" || { cat "$WORK/fake.json"; echo; ui_fail "$2"; }
  echo "ok   $2"
}

# MitCad Cloud on for the run (off by default, mitcad#2322).
export MITCAD_TEST_CLOUD_ENABLED=1
export MITCAD_TEST_KEYCHAIN=off
export MITCAD_TEST_CLOUD_BROWSER="curl -s -L -o /dev/null"

# start_scripted script [VAR=value...] [-- app-argument...]: ui_start_app
# with the script (the environment of this shell plus the given variables,
# the application's extra arguments after --), waited for to its end.
start_scripted() {
  local script=$1 name pairs=() extra=()
  shift
  while [ "$#" -gt 0 ]; do
    if [ "$1" = "--" ]; then
      shift
      extra=("$@")
      break
    fi
    pairs+=("$1")
    shift
  done
  set -- "${pairs[@]}"
  for pair in "$@"; do
    name=${pair%%=*}
    export "$name=${pair#*=}"
  done
  MITCAD_TEST_INPUT=$here/ui-scripts/$script \
    MITCAD_FEEDBACK_DESIGN=$DESIGN MITCAD_FEEDBACK_SHOTS=$SHOTS \
    ui_start_app --ui=qt --no-mcp --no-native-dialogs "${extra[@]}"
  for _ in $(seq 1 1500); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "the steps of $script timed out"
  wait "$UI_RUNNER" || { tail -40 "$UI_LOG" >&2; ui_fail "the steps of $script failed"; }
  UI_RUNNER=""
  for pair in "$@"; do
    unset "${pair%%=*}"
  done
}

no_tokens() {
  # Nor the app's key, nor the one-time web link's code (mitcad-cloud#36).
  grep -qE 'refresh_token|access_token|Bearer |installation_key|#code=|mcw_' "$UI_LOG" &&
    ui_fail 'a token, the key or the link is in the log'
  echo "ok   no token, key or link in the log"
}

echo "--- 1. The shared steps"
start_server feedback
ui_start_display
start_scripted feedback-cloud.mitcad-ui
ui_expect_log 'Feedback: to MitCad Cloud without an account' 'Send Without an Account chosen'
ui_expect_log 'Cloud identity: asked' "the first send's sentence"
ui_expect_log 'Cloud identity: registered, installation' "this computer's key registered"
ui_expect_log 'Cloud report sent: issue 2, public, ' 'sent without an account as a new issue'
ui_expect_log 'My reports row: Bug: Sketch snaps to the wrong point; Needs info; Public; 1 replies' \
  "My Reports shows the team's reply without an account"
ui_expect_log 'My reports notices: 2 new: ' 'the notices of the reply and the status'
ui_expect_log 'My reports notices: read, 0 unread' 'the notices read'
ui_expect_log 'Cloud web link: opened' 'Open in MitCad Cloud opened the one-time link'
ui_expect_log 'Cloud: signed in as Ada Example' 'signed in'
ui_expect_log 'Feedback similar: 1: Fillet fails on a shelled body' 'the similar public report found'
ui_expect_log 'Feedback Me Too taken: Fillet fails on a shelled body' 'Me Too taken'
ui_expect_log 'Report to MitCad Cloud as Ada Example: text public, diagnostics public, screenshot private, logs private, design private, files private' \
  'Who Sees It preselected'
ui_expect_log 'Cloud report sent: issue 3, public, 2 attachments, new issue; 1 occurrences' 'sent as a new issue'
ui_expect_log 'My reports: opened in MitCad Cloud' 'signed in, Help › My Reports opens the web'
ui_expect_log "My reports detail: Bug: Fillet preview flickers; Needs info; Public; replies: Mia Example, MitCad's team: " \
  'My Reports shows the status and the reply'
ui_expect_log 'My reports answer sent: Bug: Fillet preview flickers' 'the answer to the team sent'
ui_expect_log 'My reports row: Bug: Fillet preview flickers; New; Public; 2 replies' 'answered: New again, both replies'
ui_expect_log 'My reports files sent' 'a file added to the sent report'
ui_expect_log 'TestDriver: done' 'the shared steps'
no_tokens
fake identity
check 'len(s["installations"]) == 1 and s["installations"][0]["kind"] == "installation" and s["installations"][0]["public_key_bytes"] == 32 and s["installations"][0]["reports"] == 1' \
  "one account of this computer's key, with its report"
check '"/feedback/2" in s["web_links_next"]' 'the one-time link asked for the report'
# The test's browser runs on its own: its request may come a moment later.
for _ in $(seq 1 25); do
  python3 -I -c 'import json,sys; sys.exit(0 if json.load(open(sys.argv[1]))["app_link_visits"] else 1)' \
    "$WORK/fake.json" && break
  sleep 0.2
  fake identity
done
check 's["app_link_visits"] >= 1' "the test's browser opened the link's page"
fake feedback
check 'len(s["reports"]) == 3 and s["reports"][1]["submitted"] and s["reports"][2]["submitted"]' 'both reports submitted'
check 's["reports"][1]["title"] == "Bug: Sketch snaps to the wrong point" and s["reports"][1]["visibility"] == "public"' \
  'the report without an account public by the preselection'
check 'sorted((a["section"], a["visibility"], a["stored"]) for a in s["reports"][2]["attachments"]) == [("design", "private", True), ("file", "private", True), ("screenshot", "private", True)]' \
  'the design zip, the screenshot and the file added later stored whole, private'
check '[a["sha256"] for a in s["reports"][2]["attachments"] if a["section"] == "file" and a["name"] == "v1_boss.mitcad"] == ["'"$(sha256sum "$DESIGN" | cut -d ' ' -f 1)"'"]' \
  'the added file byte for byte'
check 's["reports"][2]["diagnostics_visibility"] == "public" and "MitCad" in s["reports"][2]["diagnostics"]' \
  'the masked diagnostics public'
fake feedback-public
check 'any(i["title"] == "Bug: Fillet preview flickers" and i["text"] and i["attachments"] == [] for i in s["issues"])' \
  'a visitor sees the text and no attachment'
check '".zip" not in json.dumps(s)' 'the zip never shows publicly'
ZIPS=$(find "$UI_DATA" -name 'Bug-Fillet-preview-flickers-*.zip' 2> /dev/null)
[ -z "$ZIPS" ] || ui_fail "the zip is left on this computer: $ZIPS"
echo "ok   nothing left in the reports' folder"
ui_stop_app

echo "--- 2. An internal error through MitCad Cloud, twice"
start_server
for run in 1 2; do
  UI_GDB=0 start_scripted feedback-cloud-error.mitcad-ui MITCAD_TEST_OCCT_CRASH=fillet
  ui_expect_log 'Error report offered (error): An internal error occurred:' "the internal error offered (run $run)"
  # The application's own line, from its start: the test driver's echo of
  # the script's wait-log step names it too, after it.
  KEY=$(grep -oE '^Report key: mitcad-[0-9a-f]{12}$' "$UI_LOG" | tail -1 | sed 's/Report key: mitcad-//')
  [ ${#KEY} = 12 ] || ui_fail "no duplicate key: '$KEY'"
  ui_expect_log "key mitcad-$KEY; attachments: none" "sent with its duplicate key (run $run)"
  if [ "$run" = 1 ]; then
    ui_expect_log "Cloud known issue: none for mitcad-$KEY" 'the first time, no known issue'
    ui_expect_log 'Cloud report sent: issue 1, public, 0 attachments, new issue; 1 occurrences' 'a new issue'
    FIRST=$KEY
  else
    [ "$KEY" = "$FIRST" ] || ui_fail "the key changed between the runs: $FIRST, $KEY"
    ui_expect_log 'Cloud known issue: issue 1, new, 1 reports' 'the offer finds the known issue by its key'
    ui_expect_log 'Error report Look at Report at ' 'the offer has Look at Report'
    ui_expect_log 'Cloud report sent: issue 1, public, 0 attachments, known issue; 2 occurrences' \
      'the same error joins the issue as an occurrence'
  fi
  no_tokens
  ui_stop_app
done
fake feedback
check 'len(s["issues"]) == 1 and s["issues"][0]["occurrences"] == 2' 'one issue, two occurrences'
check 'all(r["key"] == "mitcad-'"$FIRST"'" for r in s["reports"])' 'grouped by the duplicate key'

echo "--- 3. Without an account; an organisation's private policy"
start_server
fake feedback-policy '{"organisation": "Example Machines", "forced": true, "issue_files": false}'
start_scripted feedback-cloud-policy.mitcad-ui
ui_expect_log "Report sent: 'Bug: Tracker path'" 'not signed in: the tracker as before'
ui_expect_log 'Open URL (test, not opened): https://tracker.test/mitcad/issues/new?title=Bug%3A%20Tracker%20path' \
  "the tracker's form"
ui_expect_log 'Report to MitCad Cloud as Ada Example, private by policy: text private, diagnostics private, screenshot private, logs private, design private, files private' \
  'every part private by the policy'
ui_expect_log 'Cloud report sent: issue 1, private, 1 attachments, new issue; 1 occurrences' 'sent privately'
ui_expect_log 'My reports row: Bug: Gearbox report for the organization; New; Private to Example Machines; 0 replies' \
  'My Reports: private to the organisation'
ui_expect_log 'My reports: the service takes no files' 'the policy lacks issue_files: My Reports without Add Files…'
ui_expect_log 'TestDriver: done' 'the policy steps'
no_tokens
ui_stop_app
fake feedback
check 's["reports"][0]["visibility"] == "private" and s["reports"][0]["organisation"] == "Example Machines"' \
  "the organisation's report private"
check 's["reports"][0]["attachments"][0]["visibility"] == "private" and s["reports"][0]["attachments"][0]["stored"]' \
  'its design zip private'
fake feedback-public
check 's["issues"] == []' 'a visitor sees nothing of it'

echo "--- 4. Offline: the report waits; Send Now (real input)"
start_server
ui_start_app --ui=qt --no-mcp --open "$DESIGN"
ui_wait_idle
ui_mark
ui_step "sign in (search)"              ui_command "Sign In to MitCad Cloud"
ui_focus_dialog '^Sign In to MitCad Cloud$'
ui_step "open the browser (Return)"     ui_key Return
ui_expect_new "Cloud: signed in as Ada Example" "signed in" 30
ui_focus_main
fake offline '{"offline": true}'
ui_mark
ui_step "Send Feedback (search)"        ui_command "Send Feedback"
ui_focus_dialog '^Send Feedback to MitCad Cloud$'
ui_step "summary"                       xdotool type --delay 20 "Waits offline"
ui_step "Preview (Alt+P)"               ui_key alt+p
ui_focus_dialog '^Review Report$'
ui_expect_new "Report to MitCad Cloud as Ada Example: text public" "the preview, Community's preselection" 30
ui_capture "$SHOTS/a15-offline-preview.png"
ui_step "Send (Alt+S)"                  ui_key alt+s
ui_expect_new "Cloud report not sent: network; 1 waiting" "the report waits" 60
ui_expect_new "Cloud report note: Your report waits and is sent when MitCad Cloud is reachable." "said in words"
ui_focus_dialog '^Send Feedback$'
ui_capture "$SHOTS/a15-offline-waits.png"
ui_step "close the note (Return)"       ui_key Return
ui_focus_main
OUTBOX=$UI_DATA/Mitcad/Mitcad/reports/outbox
[ -n "$(ls -A "$OUTBOX" 2> /dev/null)" ] || ui_fail "nothing waits in $OUTBOX"
echo "ok   the report waits in the outbox"
fake offline '{"offline": false}'
ui_mark
# Signed in, Help › My Reports is the account's page on the web
# (mitcad#2344); the list with Send Now is behind Send Feedback's My Reports.
ui_step "My Reports (search)"           ui_command "My Reports"
ui_expect_new "My reports: opened in MitCad Cloud" "Help › My Reports opens the web" 20
ui_mark
ui_step "Send Feedback (search)"        ui_command "Send Feedback"
ui_focus_dialog '^Send Feedback to MitCad Cloud$'
ui_step "the form's My Reports (Alt+R)" ui_key alt+r
ui_expect_new "Feedback: My Reports" "the form's My Reports"
ui_focus_dialog '^My Reports$'
ui_expect_new "My reports: 1 waiting" "My Reports counts the waiting report" 20
ui_capture "$SHOTS/w37-waiting.png"
ui_step "Send Now (Alt+N)"              ui_key alt+n
ui_expect_new "Cloud reports that waited: 1 sent, 0 refused, 0 waiting" "sent once reachable" 60
ui_expect_new "My reports row: Bug: Waits offline; New; Public; 0 replies" "listed in My Reports" 30
ui_expect_new "My reports row Bug: Waits offline at " "its row" 20
ui_step "the report's row"              ui_click_logged "My reports row Bug: Waits offline"
ui_expect_new "My reports Add Files at " "Add Files… before the team has replied" 30
ui_step "close (Escape)"                ui_key Escape
ui_focus_dialog '^Send Feedback to MitCad Cloud$'
ui_step "close the form (Escape)"       ui_key Escape
ui_expect_new "Send Feedback cancelled" "the form closed"
ui_focus_main
[ -z "$(ls -A "$OUTBOX" 2> /dev/null)" ] || ui_fail "the outbox is not empty: $(ls -A "$OUTBOX")"
echo "ok   the outbox is empty"
no_tokens
ui_stop_app

echo "--- 5. --cloud-service: over MITCAD_CLOUD_SERVICE, shown in About and the sign-in"
start_server
# The environment names an address nobody serves: the option wins.
start_scripted feedback-cloud-about.mitcad-ui MITCAD_CLOUD_SERVICE=http://127.0.0.1:9 -- --cloud-service "$SERVICE/"
ui_expect_log "Cloud: $SERVICE (not the default)" 'the address of --cloud-service in use'
ui_expect_log "About: MitCad Cloud: $SERVICE" 'About shows the address, not the default'
ui_expect_log "Cloud sign-in: MitCad Cloud: $SERVICE" 'the sign-in shows it'
ui_expect_log 'Cloud sign-in: signed in as Ada Example' 'signed in at the address of --cloud-service'
ui_expect_log 'TestDriver: done' 'the steps of --cloud-service'
no_tokens
ui_finish "UI feedback through MitCad Cloud"

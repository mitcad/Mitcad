#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files app/projects
# check-all sources: app/browser/DesignPropertiesDialog.cpp app/browser/BrowserController.cpp
# check-all sources: core/vcs core/ffi/src/vcs.rs core/ffi/src/remote.rs core/ffi/src/diff.rs core/ffi/src/live.rs tools/cli
# A Cloud project's edit locks (mitcad#89) taken over from another window of
# the same person, their details, and with live updates,
# with two instances of Mitcad on clones of one bare repository in a folder
# (no network), checked with the system's git. The lock clock runs faster
# (MITCAD_LOCK_TIME_SCALE), so nothing waits for fixed times. A part of
# tools/ui-locks-test.sh until mitcad#6064:
#   1. Ada in another window takes the lock over: the first window turns
#      read-only with its unsaved changes, Save as New Version records them
#      (not sent: Send each version at once is off there), Sync asks
#      before sending a file someone else holds (Cancel, then Send
#      Anyway); Save As makes a copy (named in the project picker) that
#      opens with a lock of its own; Open Read-Only opens a design without
#      a lock, where Design Properties opens read-only and its Statistics
#      tab reads (mitcad#1149).
#   2. The lock's details from the indicator's menu; Project Settings: the
#      remote accepts lock refs; edit locks turned off release the
#      session's lock.
#   3. With live updates (a mosquitto the test starts; skipped without
#      one): who has the design open, in the banner; a request's receipt at
#      once (the remote is read every 2 minutes of the lock clock while
#      live); the holder's Mitcad killed, its connection's will offers the
#      lock, which is taken.
#
# git's configuration and HOME are the test's own. Runs headless on Xvfb
# (see ui-test-lib.sh, ui-locks-lib.sh); Qt's own file dialogs
# (--no-native-dialogs).
# Usage: tools/ui-locks-take-over-test.sh

source "$(dirname "$0")/ui-locks-lib.sh"

ui_start_display

# The third instance (ada2) is Ada's other window.
TEAM=$WORK/team.git
make_project "$TEAM" 10 10
A=$WORK/ada/team
clone "$TEAM" "$A" "Ada Tester" ada@example.invalid

echo "--- 1. Take Over from another window; the unsaved changes; Sync asks"
# Versions are not sent at once in Ada's clone: Sync sends them.
mkdir -p "$A/.mitcad/local"
printf '{"send_at_once": false}\n' > "$A/.mitcad/local/sync.json"
start ada $SCALE "$A/part.mitcad" --set d3=33
ui_expect_new "Edit lock taken: part.mitcad" "Ada takes the lock" 20
start ada2 $SCALE "$A/part.mitcad"
ui_expect_new "Edit lock held: part.mitcad by Ada Tester, another session" "held by Ada's other window" 20
ui_expect_new "Edit lock dialog: You have this design open elsewhere (since " "the question"
ui_expect_new "[Take Over, Open Read-Only]" "Take Over or Open Read-Only"
ui_focus_dialog '^Edit Lock$'
ui_step "take over (Alt+T)"             ui_key alt+t
ui_focus_main
ui_expect_new "Edit lock taken: part.mitcad from Ada Tester (take_over)" "taken over" 20
ui_expect_new "Read-only: off" "this window edits"
ui_instance ada
ui_expect_new "Edit lock lost: part.mitcad to Ada Tester (take_over)" "the first window lost it" 30
ui_expect_new "Edit lock lost: the unsaved changes of part.mitcad stay" "its changes stay"
ui_expect_new "Read-only: on" "read-only"
ui_expect_new "You took over the edit lock of part.mitcad in another window at " "the banner says why"
ui_expect_new "[Save as Copy..., Save as New Version, Request Edit Access...]" "with Save as Copy and Save as New Version"
ui_mark
banner_click "Save as New Version" "save as new version (banner)"
ui_expect_new "Save as New Version: $A/part.mitcad (read-only)" "Save as New Version"
ui_expect_new "Version recorded: part.mitcad " "recorded" 20
expect_d3 "$A/part.mitcad" 33.0 "the changes are in the file"
ui_key_ready
ui_mark
ui_step "sync (Ctrl+Alt+Y)"             ui_key ctrl+alt+y
ui_expect_new "Sync: files someone else holds the edit lock of: part.mitcad (you, in another window): asked" \
  "Sync asks first" 20
ui_focus_dialog '^Sync$'
ui_step "cancel (Esc)"                  ui_key Escape
ui_focus_main
ui_expect_new "Sync: not sent (locked files)" "nothing sent"
[ "$(in_git "$A" rev-parse HEAD)" != "$(git --git-dir="$TEAM" rev-parse main)" ] || ui_fail "the version was sent"
ui_key_ready
ui_mark
ui_step "sync (Ctrl+Alt+Y)"             ui_key ctrl+alt+y
ui_focus_dialog '^Sync$'
ui_step "send anyway (Alt+A)"           ui_key alt+a
ui_focus_main
ui_expect_new "Sync: Send Anyway" "Send Anyway"
ui_expect_new "Sync: push, 0 replayed, sent" "sent" 30
[ "$(in_git "$A" rev-parse HEAD)" = "$(git --git-dir="$TEAM" rev-parse main)" ] || ui_fail "the version was not sent"
echo "ok   the version is on the remote"
ui_mark
ui_step "save as (Ctrl+Shift+S)"        ui_key ctrl+shift+s
# Save As's places (mitcad#2628): a design of a project starts at A
# project; Continue (Enter) shows the project picker.
ui_expect_new "Save As dialog place: projects" "Save As starts at A project" 20
ui_focus_dialog '^Save As$'
ui_step "a project (Enter)"             ui_key Return
# The project picker (mitcad#176): in a read-only window the design's own
# name is taken (a copy is saved).
ui_expect_new "/part.mitcad: exists" "the project picker, the own name taken" 20
ui_focus_dialog '^Save in a Project$'
ui_step "a copy"                        ui_type_text "copy"
ui_expect_new "/copy.mitcad: free" "the copy's name free"
ui_step "save (Enter)"                  ui_key Return
ui_focus_main
ui_expect_new "Saved $A/copy.mitcad" "saved as a copy" 20
ui_expect_new "Edit lock taken: copy.mitcad" "the copy has a lock of its own" 20
ui_expect_new "Read-only: off" "and is editable"
ui_mark
ui_step "open read-only (search)"       ui_command "Open Read-Only"
ui_step "the design"                    ui_type_path "Open Read-Only" "$A/part.mitcad"
ui_focus_main
ui_expect_new "Edit lock released: copy.mitcad" "the copy's lock released" 20
ui_expect_new "Edit lock: part.mitcad opened read-only, without an edit lock" "opened without a lock" 20
ui_expect_new "Lock banner: Read-only: part.mitcad was opened without an edit lock. [Edit]" "the banner"
# Design Properties in the read-only window (mitcad#1149): the summary
# without editing, the Statistics tab read.
ui_mark
ui_step "design properties (search)"    ui_command "Design Properties"
ui_expect_new "Design Properties opened read-only: Created " "opened read-only, with its statistics"
ui_focus_dialog '^Design Properties$'
ui_step "the Statistics tab (Ctrl+Tab)" ui_key ctrl+Tab
ui_expect_new "Design Properties tab: Statistics (Created " "the Statistics tab reads"
ui_step "close (Esc)"                   ui_key Escape
ui_expect_new "Design Properties closed" "closed, nothing to apply"
ui_focus_main
expect_holder "$TEAM" ada@example.invalid "the other window's lock stays"
quit ada

echo "--- 2. The lock's details; Project Settings: the remote takes lock refs; edit locks off"
ui_instance ada2
indicator_choose "Edit Lock Details..."
ui_expect_new "Edit lock details: Design: part.mitcad | Edit lock: yours (this window), since " "the lock's details"
ui_expect_new "Live updates: not connected; the remote is read every 10 s" "how often the remote is read"
ui_focus_dialog '^Edit Lock Details$'
ui_step "close (Esc)"                   ui_key Escape
ui_focus_main
ui_mark
ui_step "project settings (search)"     ui_command "Project Settings"
ui_expect_new "Project Settings: edit locks accepted by the remote" "the remote accepts lock refs" 20
ui_focus_dialog '^Project Settings - team$'
ui_step "edit locks off (Alt+E)"        ui_key alt+e
ui_expect_new "Project Settings: shared settings recorded: " "a version for everyone"
ui_expect_new "Edit locks off: part.mitcad" "locking off"
ui_expect_new "Edit locks off: released part.mitcad" "the lock released" 20
ui_step "close (Esc)"                   ui_key Escape
ui_focus_main
ui_expect_new "Edit lock state: none, part.mitcad" "no lock"
[ "$(lock_refs "$TEAM")" = 0 ] || ui_fail "a lock ref is left: $(lock_refs "$TEAM")"
echo "ok   no lock refs left"
quit ada2

echo "--- 3. Live updates: who has the design open, the receipt at once, the last will"
MOSQUITTO=${MITCAD_MOSQUITTO:-$(command -v mosquitto || ls /usr/sbin/mosquitto /usr/local/sbin/mosquitto 2> /dev/null | head -1)}
# start_live_broker: the test's mosquitto on PORT (its pid in BROKER); 1
# when it cannot open its configuration file, a mosquitto confined to files
# of its own such as the snap package, whose /tmp is not this one: no
# mosquitto the step can use, as on a machine without one (mitcad#2683).
start_live_broker() {
  PORT=$(python3 -c 'import socket; s = socket.socket(); s.bind(("127.0.0.1", 0)); print(s.getsockname()[1])')
  printf 'allow_anonymous true\npersistence false\nlistener %s 127.0.0.1\n' "$PORT" > "$WORK/broker.conf"
  "$MOSQUITTO" -c "$WORK/broker.conf" > "$WORK/broker.out" 2>&1 &
  BROKER=$!
  trap 'ui_cleanup; kill "$BROKER" 2> /dev/null; rm -rf "$WORK"' EXIT
  for _ in $(seq 1 100); do
    (exec 3<> "/dev/tcp/127.0.0.1/$PORT") 2> /dev/null && return 0
    sleep 0.05
  done
  ! grep -q "Unable to open config file" "$WORK/broker.out" 2> /dev/null
}
if [ -z "$MOSQUITTO" ] || [ ! -x "$MOSQUITTO" ]; then
  echo "note: mosquitto is not installed: no live updates here (tools/dev-env/install-packages.sh)"
elif ! start_live_broker; then
  cat "$WORK/broker.out"
  echo "note: $MOSQUITTO cannot open its configuration file in $WORK (a confined mosquitto such as the snap" \
    "package: install the system's package, tools/dev-env/install-packages.sh, or set MITCAD_MOSQUITTO):" \
    "no live updates here"
else
  LIVE=$WORK/live.git
  make_project "$LIVE" 10 10 "mqtt://127.0.0.1:$PORT"
  LA=$WORK/ada/live
  LB=$WORK/sam/live
  clone "$LIVE" "$LA" "Ada Tester" ada@example.invalid
  clone "$LIVE" "$LB" "Sam Other" sam@example.invalid
  start ada $SCALE "$LA/part.mitcad"
  ui_expect_new "Live trust question: live through mqtt://127.0.0.1:$PORT [Connect, Not Now]" "the trust question" 20
  ui_focus_dialog '^Live Updates$'
  ui_step "connect (Enter)"             ui_key Return
  ui_focus_main
  ui_expect_new "Live: live subscribed" "Ada is live" 20
  ui_expect_new "Edit lock taken: part.mitcad" "Ada takes the edit lock" 20
  start sam $SCALE "$LB/part.mitcad"
  ui_expect_new "Live: live subscribed" "Sam is live (the broker trusted already)" 20
  ui_expect_new "Edit lock held: part.mitcad by Ada Tester" "held by Ada" 20
  ui_focus_dialog '^Edit Lock$'
  ui_step "continue read-only (Alt+C)"  ui_key alt+c
  ui_focus_main
  ui_expect_new "Edit lock: also open: Ada Tester (editing, since " "Sam sees who has it open" 20
  ui_expect_new "Also open: Ada Tester (editing, since " "in the banner" 20
  ui_mark
  request ""
  ui_expect_new "Edit lock request sent: part.mitcad to Ada Tester" "asked" 20
  ui_instance ada
  # Live, the remote is read every 2 minutes of the lock clock (30 s here):
  # the request's live message makes Ada's Mitcad read it at once (its log
  # is this phase's alone).
  ui_expect_new "Live event: live: request request " "the request's live message" 10
  ui_expect_new "Edit lock receipt: part.mitcad for Sam Other" "the receipt at once" 10
  ui_expect_new "Edit lock: also open: Sam Other (read-only, since " "Ada sees Sam has it open" 10
  ui_instance sam
  ui_expect_new "Edit lock request seen by Ada Tester" "Sam sees the receipt" 10
  ui_mark
  ui_instance ada
  ui_stop_app
  echo "ok   Ada's Mitcad killed: its connection's will"
  ui_instance sam
  ui_expect_new "Edit lock dialog: Ada Tester's MitCad lost its connection at " "Sam is asked whether to take the lock" 20
  ui_focus_dialog '^Edit Lock$'
  ui_step "take the edit lock (Alt+T)"  ui_key alt+t
  ui_focus_main
  ui_expect_new "Edit lock taken: part.mitcad from Ada Tester (take_over)" "taken" 20
  ui_expect_new "Read-only: off" "Sam edits"
  expect_holder "$LIVE" sam@example.invalid "the remote's lock is Sam's"
  quit sam
  kill "$BROKER" 2> /dev/null
  wait "$BROKER" 2> /dev/null
fi

ui_finish "UI locks test: Take Over, live updates"

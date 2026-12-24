#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files app/projects
# check-all sources: core/vcs core/ffi/src/vcs.rs core/ffi/src/remote.rs core/ffi/src/diff.rs core/ffi/src/live.rs tools/cli
# Edit locks of a Cloud project's designs (mitcad#89) with two
# instances of Mitcad on clones of one bare repository in a folder (no
# network), checked with the system's git. The lock clock runs faster
# (MITCAD_LOCK_TIME_SCALE), so nothing waits for fixed times:
#   1. Ada opens the design and takes its edit lock; Sam opens it
#      read-only with the question (Continue Read-Only), an edit is
#      refused; Sam asks (Request Edit Access, a message), Ada's Mitcad
#      writes the receipt and asks her, Release saves her change, sends it
#      and hands the lock over; Sam's window is editable with her version.
#   2. Ada asks; Sam declines with a message, which Ada's banner shows.
#   3. Sam's Mitcad is killed: Ada asks again, gets no receipt, and takes
#      the lock ("did not answer"). Then Sam asks Ada and his Mitcad is
#      killed: his request, no longer refreshed, goes stale and is removed
#      by the next Mitcad that sees it (Sam's started again), and Ada's
#      is asked no more.
#   4. Sam opens it read-only again; Ada saves a version, which Sam's
#      window shows ("Updated to Ada Tester's version"), the file left as
#      it was.
# The others are in tools/ui-locks-take-over-test.sh, ui-locks-idle-test.sh
# and ui-locks-replace-test.sh (mitcad#6064).
#
# git's configuration and HOME are the test's own. Runs headless on Xvfb
# (see ui-test-lib.sh, ui-locks-lib.sh); Qt's own file dialogs
# (--no-native-dialogs).
# Usage: tools/ui-locks-test.sh

source "$(dirname "$0")/ui-locks-lib.sh"

ui_start_display

TEAM=$WORK/team.git
make_project "$TEAM" 10 10
A=$WORK/ada/team
B=$WORK/sam/team
clone "$TEAM" "$A" "Ada Tester" ada@example.invalid
clone "$TEAM" "$B" "Sam Other" sam@example.invalid

echo "--- 1. Ada takes the edit lock; Sam opens the design read-only"
start ada $SCALE "$A/part.mitcad" --set d3=25
ui_expect_new "Edit lock taken: part.mitcad" "Ada takes the edit lock" 20
ui_expect_new "Edit lock state: editing, part.mitcad" "Ada edits"
ui_expect_new ", cloud, " "the indicator" > /dev/null
[ "$(lock_refs "$TEAM")" = 1 ] || ui_fail "the remote has $(lock_refs "$TEAM") lock refs"
expect_holder "$TEAM" ada@example.invalid "the remote's lock ref is Ada's"
start sam $SCALE "$B/part.mitcad"
ui_expect_new "Edit lock held: part.mitcad by Ada Tester (since " "held by Ada" 20
ui_expect_new "Edit lock dialog: part.mitcad is being edited by Ada Tester (since " "the question"
ui_expect_new "[Continue Read-Only, Request Edit Access...]" "with its answers"
ui_expect_new "Read-only: on" "Sam's window is read-only"
ui_expect_new "read-only (ada tester)" "the indicator: read-only (Ada)"
ui_focus_dialog '^Edit Lock$'
ui_step "continue read-only (Alt+C)"    ui_key alt+c
ui_focus_main
ui_expect_new "Edit lock dialog: Continue Read-Only" "read-only it is"
ui_expect_new "Lock banner: Read-only: Ada Tester is editing (since " "the banner"
ui_mark
ui_step "edit Extrude1 (timeline)"      ui_double_click_logged "Timeline Extrude1"
ui_expect_new "Read-only: refused editing " "editing a feature is refused"

echo "--- 1. Sam asks, Ada releases, Sam edits Ada's version"
ui_mark
request "May I add a hole?"
ui_expect_new 'Edit lock request sent: part.mitcad to Ada Tester: "May I add a hole?"' "the request sent" 20
ui_expect_new "Lock banner: Read-only: waiting for Ada Tester's answer." "the banner waits"
ui_instance ada
ui_expect_new "Edit lock receipt: part.mitcad for Sam Other" "Ada's Mitcad writes the receipt" 20
ui_expect_new 'Edit lock request: Sam Other asks to edit part.mitcad: "May I add a hole?" [Release (Save First), Release Without Saving, Keep 15 More Minutes, Decline...]' \
  "Ada is asked" 20
ui_instance sam
ui_expect_new "Edit lock request seen by Ada Tester" "Sam sees the receipt" 20
ui_instance ada
ui_mark
ui_focus_dialog '^Edit Access Request$'
ui_step "release (Alt+R)"               ui_key alt+r
ui_focus_main
ui_expect_new "Edit lock request: Release" "Release"
ui_expect_new "Version recorded: part.mitcad " "Ada's change saved as a version" 20
ui_expect_new "Edit lock handed over: part.mitcad to Sam Other" "handed over to Sam" 30
ui_expect_new "Read-only: on" "Ada's window is read-only"
ui_expect_new "Lock banner: You handed the edit lock of part.mitcad to Sam Other. [Request Edit Access...]" \
  "Ada's banner"
expect_holder "$TEAM" sam@example.invalid "the remote's lock is Sam's"
[ "$(in_git "$A" rev-parse HEAD)" = "$(git --git-dir="$TEAM" rev-parse main)" ] || ui_fail "Ada's version was not sent"
echo "ok   Ada's version is on the remote"
ui_instance sam
ui_expect_new "Edit lock granted: part.mitcad by Ada Tester" "Sam has the edit lock" 20
ui_expect_new "Read-only: off" "Sam's window is editable"
ui_expect_new "Sync: fast_forward" "Sam's copy brought up to date" 30
ui_expect_new "Opened $B/part.mitcad" "the design opened again" 30
expect_d3 "$B/part.mitcad" 25.0 "Sam's design is Ada's version"
ui_focus_main

echo "--- 2. Ada asks, Sam declines"
# Both marks before the request: Sam's Mitcad reads it at its next poll, which
# on a loaded machine can come before this script has looked at Ada's log
# again, so a mark set after "request sent" would be past Sam's dialog line.
ui_instance sam
ui_mark
ui_instance ada
ui_mark
request ""
ui_expect_new "Edit lock request sent: part.mitcad to Sam Other" "Ada's request sent" 20
ui_instance sam
ui_expect_new "Edit lock request: Ada Tester asks to edit part.mitcad. [Release, Keep 15 More Minutes, Decline...]" \
  "Sam is asked" 20
ui_focus_dialog '^Edit Access Request$'
ui_step "decline (Alt+D)"               ui_key alt+d
ui_focus_dialog '^Decline$'
ui_step "a message"                     ui_type_text "Not now"
ui_step "OK (Enter)"                    ui_key Return
ui_focus_main
ui_expect_new "Edit lock request of Ada Tester declined: Not now" "declined" 20
ui_instance ada
ui_expect_new "Edit lock request declined by Sam Other: Not now" "Ada learns it" 20
ui_expect_new 'Sam Other declined your request: "Not now" [Request Edit Access...]' "with Sam's message"

echo "--- 3. Sam's Mitcad killed: no receipt, Ada takes the lock"
ui_instance sam
ui_stop_app
echo "ok   Sam's Mitcad killed"
ui_instance ada
ui_mark
request ""
ui_expect_new "Edit lock request sent: part.mitcad to Sam Other" "asked again" 20
ui_expect_new "Edit lock request: Sam Other did not answer (no_receipt): taking the lock" "no receipt" 30
ui_expect_new "Edit lock taken: part.mitcad from Sam Other (no_receipt)" "Ada has the lock" 20
ui_expect_new "Read-only: off" "Ada's window is editable"
expect_holder "$TEAM" ada@example.invalid "the remote's lock is Ada's"

echo "--- 3b. Sam asks, and his Mitcad is killed: the request goes stale and is removed"
start sam $SCALE "$B/part.mitcad"
ui_expect_new "Edit lock held: part.mitcad by Ada Tester" "held by Ada" 20
ui_focus_dialog '^Edit Lock$'
ui_step "continue read-only (Alt+C)"    ui_key alt+c
ui_focus_main
# Ada's mark before Sam asks (see section 2): her poll can read the request
# before this script returns to her log.
ui_instance ada
ui_mark
ui_instance sam
ui_mark
request ""
ui_expect_new "Edit lock request sent: part.mitcad to Ada Tester" "Sam asks" 20
ui_instance ada
ui_expect_new "Edit lock request: Sam Other asks to edit part.mitcad." "Ada is asked" 20
ui_instance sam
ui_stop_app
echo "ok   Sam's Mitcad killed"
[ "$(request_refs "$TEAM")" = 1 ] || ui_fail "the remote has $(request_refs "$TEAM") request refs, not Sam's one"
# Sam's Mitcad started again, its lock clock 80 times as fast: the killed
# session's request, never refreshed, is stale after the idle time (10
# minutes) and two of its polls (2 × 10 s), 7.75 s here, and the new
# session's poll (every 0.125 s) removes it.
start sam 80 "$B/part.mitcad"
ui_expect_new "Edit lock held: part.mitcad by Ada Tester" "held by Ada" 20
ui_focus_dialog '^Edit Lock$'
ui_step "continue read-only (Alt+C)"    ui_key alt+c
ui_focus_main
ui_expect_new "Edit lock: a stale request removed: part.mitcad by Sam Other" "the stale request removed" 40
[ "$(request_refs "$TEAM")" = 0 ] || ui_fail "a request ref is left: $(request_refs "$TEAM")"
echo "ok   no request refs left"
ui_instance ada
ui_expect_new "Edit lock request withdrawn: part.mitcad" "Ada is asked no more" 20
quit sam

echo "--- 4. Sam read-only again: Ada's saved version shows in Sam's window"
start sam $SCALE "$B/part.mitcad"
ui_expect_new "Edit lock held: part.mitcad by Ada Tester" "held by Ada" 20
ui_focus_dialog '^Edit Lock$'
ui_step "continue read-only (Alt+C)"    ui_key alt+c
ui_focus_main
ui_instance ada
ui_mark
ui_step "undo (Ctrl+Z)"                 ui_key ctrl+z
ui_step "save (Ctrl+S)"                 ui_key ctrl+s
ui_expect_new "Version recorded: part.mitcad " "Ada saves a version" 20
ui_expect_new "Remote push: sent 1 version(s) to origin/main" "sent at once" 20
expect_d3 "$A/part.mitcad" 20.0 "Ada's version has d3 20 again"
ui_instance sam
ui_expect_new "Edit lock: a newer version on the remote: checking part.mitcad" "Sam's Mitcad notices it" 30
ui_expect_new "Updated to Ada Tester's version saved at " "Sam's window shows Ada's version" 30
expect_d3 "$B/part.mitcad" 25.0 "Sam's file is as it was"
ui_expect_new "Lock banner: Read-only: Ada Tester is editing" "still read-only"
quit sam
quit ada
ui_expect_new "Edit lock released: part.mitcad" "Ada's lock released on quitting"
[ "$(lock_refs "$TEAM")" = 0 ] || ui_fail "a lock ref is left: $(lock_refs "$TEAM")"
echo "ok   no lock refs left"

ui_finish "UI locks test"

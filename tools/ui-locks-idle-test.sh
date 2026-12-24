#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files app/projects
# check-all sources: core/vcs core/ffi/src/vcs.rs core/ffi/src/remote.rs core/ffi/src/diff.rs core/ffi/src/live.rs tools/cli
# A Cloud project's edit locks (mitcad#89) when nobody works, and with a
# remote that refuses them or is out of reach,
# with two instances of Mitcad on clones of one bare repository in a folder
# (no network), checked with the system's git. The lock clock runs faster
# (MITCAD_LOCK_TIME_SCALE), so nothing waits for fixed times. A part of
# tools/ui-locks-test.sh until mitcad#6064:
#   1. Idle time (a project of 1 minute, the clock 30 times as fast): no
#      unsaved changes, the lock is released (Edit takes it again); with
#      unsaved changes and autosave on, a version is saved first; with
#      autosave off the lock stays, marked idle, and a request gets it at
#      once, the changes staying in the window.
#   2. A remote that refuses lock refs (hidden by its configuration): no
#      lock, Project Settings says so, and no hook of the remote's
#      repository runs (mitcad#940).
#   3. The remote out of reach: the design opens for editing, "Edit lock
#      not confirmed (offline)", and the lock is taken once it answers;
#      Release Edit Lock in the indicator's menu.
#
# git's configuration and HOME are the test's own. Runs headless on Xvfb
# (see ui-test-lib.sh, ui-locks-lib.sh); Qt's own file dialogs
# (--no-native-dialogs).
# Usage: tools/ui-locks-idle-test.sh

source "$(dirname "$0")/ui-locks-lib.sh"

ui_start_display

echo "--- 1. Idle time: released, saved first, or marked idle"
IDLE=$WORK/idle.git
make_project "$IDLE" 1 60
IA=$WORK/ada/idle
IB=$WORK/sam/idle
clone "$IDLE" "$IA" "Ada Tester" ada@example.invalid
clone "$IDLE" "$IB" "Sam Other" sam@example.invalid
# 30 times as fast: the idle time (1 minute) 2 s, polls every 2 s, a
# receipt due within 4 s.
FAST=30
start ada $FAST "$IA/part.mitcad"
ui_expect_new "Edit lock taken: part.mitcad" "taken" 20
ui_expect_new "Edit lock idle: part.mitcad after 1 min without activity (no unsaved changes)" "idle" 30
ui_expect_new "Edit lock released: part.mitcad" "released" 20
ui_expect_new "Lock banner: Your edit lock was released after 1 minute without activity. [Edit]" "the banner"
ui_mark
banner_click "Edit" "edit (banner)"
ui_expect_new "Edit lock taken: part.mitcad" "Edit takes it again" 20
ui_expect_new "Read-only: off" "editable"
quit ada
start ada $FAST "$IA/part.mitcad" --set d3=31
ui_expect_new "Edit lock taken: part.mitcad" "taken, with a change" 20
ui_expect_new "Edit lock idle: part.mitcad after 1 min without activity (unsaved changes)" "idle" 30
ui_expect_new "Edit lock idle: saving part.mitcad" "autosave on: saved first"
ui_expect_new "Version recorded: part.mitcad " "a version" 20
ui_expect_new "Edit lock released: part.mitcad" "released" 30
git --git-dir="$IDLE" log -1 --format=%s main | grep -q "Saved automatically before releasing the edit lock" ||
  ui_fail "the remote's latest version: $(git --git-dir="$IDLE" log -1 --format=%s main)"
echo "ok   the version is on the remote: Saved automatically before releasing the edit lock"
quit ada
# Autosave off.
mkdir -p "$XDG_CONFIG_HOME/Mitcad"
printf '[autosave]\nenabled=false\n' >> "$XDG_CONFIG_HOME/Mitcad/Mitcad.conf"
start ada $FAST "$IA/part.mitcad" --set d3=32
ui_expect_new "Edit lock taken: part.mitcad" "taken, with a change" 20
ui_expect_new "Edit lock idle: part.mitcad kept, marked idle (autosave off)" "autosave off: kept, idle" 30
ui_expect_new "Edit lock state: editing, idle, part.mitcad" "the indicator: idle"
start sam $FAST "$IB/part.mitcad"
ui_expect_new "Edit lock held: part.mitcad by Ada Tester" "held by Ada" 20
ui_expect_new "who is away (idle since " "Ada is away"
ui_focus_dialog '^Edit Lock$'
ui_step "request edit access (Alt+R)"   ui_key alt+r
ui_focus_dialog '^Request Edit Access$'
ui_step "send (Enter)"                  ui_key Return
ui_focus_main
ui_expect_new "Edit lock request sent: part.mitcad to Ada Tester" "asked" 20
ui_expect_new "Edit lock granted: part.mitcad by Ada Tester" "granted at once" 30
ui_expect_new "Read-only: off" "Sam edits"
ui_instance ada
ui_expect_new "Edit lock: Sam Other asks while part.mitcad is idle: handing it over" "Ada's Mitcad hands it over" 20
ui_expect_new "Edit lock handed over: part.mitcad to Sam Other" "handed over" 20
ui_expect_new "Edit lock handed over: the unsaved changes of part.mitcad stay" "Ada's changes stay in her window"
ui_expect_new "Read-only: on" "read-only"
expect_d3 "$IA/part.mitcad" 31.0 "Ada's file has not her unsaved change"
quit sam
ui_instance ada
ui_key ctrl+q
ui_expect_new "Read-only: unsaved changes of part.mitcad asked about" "quitting asks about the changes kept"
ui_focus_dialog '^MitCad$'
ui_key alt+d # Don't Save: Mitcad ends
for _ in $(seq 1 400); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.05
done
kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "ada: Mitcad did not exit"
UI_RUNNER=""
echo "ok   ada quit without saving"

echo "--- 2. A remote that refuses lock refs"
REFUSE=$WORK/refuse.git
make_project "$REFUSE" 10 10
# refs/mitcad hidden: receive-pack refuses to update them by its
# configuration. A hook of the folder's repository never runs for
# MitCad's push (mitcad#940): one that would refuse too leaves a marker.
in_git "$REFUSE" config receive.hideRefs refs/mitcad
cat > "$REFUSE/hooks/pre-receive" << EOF
#!/bin/sh
echo ran > "$WORK/refuse-hook-ran"
exit 1
EOF
chmod +x "$REFUSE/hooks/pre-receive"
RA=$WORK/ada/refuse
clone "$REFUSE" "$RA" "Ada Tester" ada@example.invalid
start ada $SCALE "$RA/part.mitcad"
ui_expect_new "Edit locks: part.mitcad: This remote does not accept MitCad's lock references" "no lock with it" 20
ui_expect_new "Edit lock state: none, part.mitcad" "editable without a lock"
ui_mark
ui_step "project settings (search)"     ui_command "Project Settings"
ui_expect_new "Project Settings: edit locks: This remote does not accept MitCad's lock references" \
  "Project Settings says so" 20
ui_focus_dialog '^Project Settings - refuse$'
ui_step "close (Esc)"                   ui_key Escape
ui_focus_main
quit ada
[ -e "$WORK/refuse-hook-ran" ] && ui_fail "a hook of the remote's repository ran"
echo "ok   no hook of the remote's repository ran"

echo "--- 3. The remote out of reach: editable, the lock taken once it answers"
AWAY=$WORK/away.git
make_project "$AWAY" 10 10
WA=$WORK/ada/away
clone "$AWAY" "$WA" "Ada Tester" ada@example.invalid
mv "$AWAY" "$AWAY.gone"
start ada $SCALE "$WA/part.mitcad"
ui_expect_new "Edit lock not confirmed (" "the lock is not confirmed" 20
ui_expect_new "edit lock not confirmed (offline)" "the indicator says so"
ui_expect_new "Edit lock state: not confirmed, part.mitcad" "editable meanwhile"
mv "$AWAY.gone" "$AWAY"
ui_expect_new "Edit lock taken: part.mitcad" "taken once the remote answers" 30
expect_holder "$AWAY" ada@example.invalid "the remote's lock is Ada's"
indicator_choose "Release Edit Lock"
ui_expect_new "Edit lock released: part.mitcad" "Release Edit Lock" 20
ui_expect_new "Lock banner: You released the edit lock of part.mitcad. [Edit]" "read-only, with Edit"
[ "$(lock_refs "$AWAY")" = 0 ] || ui_fail "a lock ref is left: $(lock_refs "$AWAY")"
echo "ok   no lock refs left"
quit ada

ui_finish "UI locks test: idle time, remotes without locks"

#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files app/projects
# check-all sources: core/vcs core/ffi/src/vcs.rs core/ffi/src/remote.rs core/ffi/src/diff.rs tools/cli
# Save to Project and Insert Component with Local and Cloud projects
# (mitcad#89) through the real UI, on two projects made with mitcad-cli and
# git, a bare repository in a folder standing in for the cloud (no network),
# checked with the system's git. A part of tools/ui-project-test.sh until
# mitcad#6064.
#   1. Save to Project (mitcad#503, File menu after Save As; Move to a Project
#      before) for a loose file (an untitled design after Close, saved
#      outside projects): the picker's New Project... makes its own folder a
#      project; another loose file saved into an existing project chosen in
#      the project picker (mitcad#174): the projects with versions listed by
#      name, a name clash shown in it, a Cloud project's folder chosen, the
#      window showing the project's file and the one it came from still
#      there, the version sent and the design selected in the Projects
#      panel; the File menu without Move to a Project; Save to Project from
#      the command search (Save with Description is off outside a project,
#      mitcad#2634), and Another Folder... for a project typed into the
#      folder dialog. Save As while a project is
#      current: the picker's Another Folder...
#   2. Insert Component (mitcad#176): a design of the current project (the
#      open design not offered) linked, another project's as a copy, and a
#      file through Another File...; two designs of the project chosen at
#      once with Ctrl+click (mitcad#5090), the picker showing the projects
#      of the earlier reads at once: one question, one undo step, both in
#      the Browser.
#
# git's configuration and HOME are the test's own. Runs headless on Xvfb
# (see ui-test-lib.sh, ui-project-lib.sh); Qt's own file dialogs
# (--no-native-dialogs), so paths can be typed into them.
# Usage: tools/ui-project-save-test.sh

source "$(dirname "$0")/ui-project-lib.sh"

make_robot_and_gear
# A project without versions (inside another repository) that MitCad knows:
# Save to Project must not offer it.
OUTER=$WORK/outer
git init -q "$OUTER"
"$CLI" project init "$OUTER/inner" --no-history > "$WORK/cli.log" 2>&1 || { cat "$WORK/cli.log"; ui_fail "mitcad-cli project init"; }
mkdir -p "$UI_CONFIG/Mitcad"
printf '[projects]\nknown=%s\n' "$OUTER/inner" >> "$UI_CONFIG/Mitcad/Mitcad.conf"

ui_start_display
# A design of a project first: the loose files below begin with Close and
# Save As while a project is current.
ui_start_app --no-native-dialogs --open "$ROBOT/Robot arm.mitcad"
UI_MARK=0 # a new log
ui_expect_log "Opened $ROBOT/Robot arm.mitcad" "a project's design opened"
ui_expect_log "Project: local Robot arm at $ROBOT" "its project is the current one"
ui_focus_main

echo "--- Save to Project: a loose file's folder made a project"
LOOSE=$WORK/loose
mkdir -p "$LOOSE"
ui_mark
ui_step "close: untitled (Ctrl+W)"       ui_key ctrl+w
ui_expect_new "Document closed" "an untitled design"
save_as_elsewhere "$LOOSE/part.mitcad"
ui_focus_main
ui_expect_new "Saved $LOOSE/part.mitcad" "saved"
ui_expect_new "Project indicator: not in a project" "a loose file"
ui_expect_new "Version status: none" "no version history there"
indicator_choose "Save to Project..."
ui_expect_new "Project picker Save to Project: a place, reading the projects" "the project picker (mitcad#503)"
ui_focus_dialog '^Save to Project$'
ui_step "a new project (Alt+P)"          ui_key alt+p
ui_expect_new "Project picker Save to Project: new project" "New Project... chosen in the picker"
ui_expect_new "New Project dialog: $LOOSE" "its own folder offered"
ui_focus_dialog '^Save to Project$'
ui_expect_new "New Project dialog: folder $LOOSE: designs" "a folder of designs"
ui_step "create (Enter)"                 ui_key Return
ui_expect_new "Recorded $LOOSE/part.mitcad in the project $LOOSE" "recorded in its folder's project" 20
ui_focus_main
ui_expect_new "Project indicator: loose, local" "the indicator: loose, Local"
first=$(in_git "$LOOSE" log --reverse --format='%s|%an' | head -1)
[ "$first" = "Create project loose|Ada Tester" ] || ui_fail "the first version is '$first'"
expect_git "$LOOSE" "ls-tree --name-only $(in_git "$LOOSE" rev-list --max-parents=0 HEAD) part.mitcad" "part.mitcad" \
  "the design in the first version"
expect_clean "$LOOSE" "git status is clean"

echo "--- Save to Project: into an existing project (the project picker, mitcad#174), the file it came from stays"
STRAY=$WORK/stray
mkdir -p "$STRAY" "$GEAR/parts"
ui_mark
ui_step "close: untitled (Ctrl+W)"       ui_key ctrl+w
ui_expect_new "Document closed" "an untitled design"
save_as_elsewhere "$STRAY/bolt.mitcad"
ui_focus_main
ui_expect_new "Project indicator: not in a project" "a loose file"
ui_mark
ui_step "file menu (Alt+F)"              ui_key alt+f
ui_expect_new "File menu: " "the File menu"
file_menu=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep "File menu: " | tail -1)
# Save to Project left the File menu (mitcad#2628: Save As… chooses the
# place); the project indicator and the command search keep it.
case "$file_menu" in
*"Save As | Revert | Save with Description"*) echo "ok   Save with Description after Save As and Revert" ;;
*) ui_fail "Save with Description is not after Save As: $file_menu" ;;
esac
case "$file_menu" in
*"Save to Project"*) ui_fail "the File menu still has Save to Project: $file_menu" ;;
*) echo "ok   no Save to Project in the File menu" ;;
esac
case "$file_menu" in
*"Move to a Project"*) ui_fail "the File menu still has Move to a Project: $file_menu" ;;
*) echo "ok   no Move to a Project in the File menu" ;;
esac
ui_step "close the menu (Esc)"           ui_key Escape
indicator_choose "Save to Project..."
ui_expect_new "Project picker Save to Project: a place, reading the projects" "the project picker, no folder dialog"
listed=$(picker_listed "Save to Project")
robot=$(picked_project "$ROBOT" local)
gear=$(picked_project "$GEAR" cloud)
[ -n "$robot" ] || ui_fail "the Local project is not listed: $listed"
[ -n "$gear" ] || ui_fail "the Cloud project is not listed: $listed"
echo "ok   the projects listed by their names: $robot (local), $gear (cloud)"
tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -q "^Project picker project .*, $OUTER/inner\$" && ui_fail "a project without versions is offered: $listed"
echo "ok   only projects with versions"
ui_focus_dialog '^Save to Project$'
ui_step "the Local project"              ui_click_logged "Project picker row $robot"
ui_expect_new "Project picker selected $robot" "selected"
ui_expect_new "Project picker target $robot/bolt.mitcad: free" "the design's name offered, free there"
ui_step "the name field"                 ui_click_logged "Project picker name"
ui_step "a name the project has"         type_text "Robot arm"
ui_expect_new "Project picker target $robot/Robot arm.mitcad: exists" "the clash shown in the dialog"
ui_step "another name"                   type_text "bolt"
ui_expect_new "Project picker target $robot/bolt.mitcad: free" "free again"
ui_step "the Cloud project"              ui_click_logged "Project picker row $gear"
ui_step "its folders (+)"                ui_key plus
ui_sync
ui_step "its folder parts"               ui_click_logged "Project picker row $gear/parts/"
ui_expect_new "Project picker selected $gear/parts/" "a folder in the project"
ui_expect_new "Project picker target $gear/parts/bolt.mitcad: free" "the place in the folder"
ui_step "save (Enter)"                   ui_key Return
ui_expect_new "Project picker Save to Project: chose $GEAR/parts/bolt.mitcad" "chosen in the picker"
ui_expect_new "Saved $GEAR/parts/bolt.mitcad" "saved as Save As saves" 20
ui_expect_new "Save to Project: $GEAR/parts/bolt.mitcad saved in $GEAR" "saved in the project" 20
ui_focus_main
# The window shows the project's file; the one it came from stays.
expect_title "bolt.mitcad - MitCad"
[ -f "$GEAR/parts/bolt.mitcad" ] || ui_fail "the design is not in the project"
[ -f "$STRAY/bolt.mitcad" ] || ui_fail "the file it came from is gone"
echo "ok   the file it came from stays"
expect_git "$GEAR" "log -1 --format=%s" "Save bolt.mitcad" "recorded in the Cloud project"
ui_expect_new "Remote push: sent 1 version(s) to origin/main" "sent as Save's versions are" 20
expect_sent "$GEAR" "$EMPTY" "the remote has the saved design"
ui_expect_new "Project indicator: gear, cloud" "the indicator: gear"
for _ in $(seq 1 100); do
  tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -q "^Projects panel selected .*parts/bolt\.mitcad\$" && break
  sleep 0.2
done
tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -q "^Projects panel selected .*parts/bolt\.mitcad\$" ||
  ui_fail "the Projects panel does not show the saved design selected"
echo "ok   the Projects panel shows the saved design selected"

echo "--- Save to Project from the command search: Another Folder... for a project not listed"
NUTS=$WORK/nuts
mkdir -p "$NUTS"
ui_mark
ui_step "close: untitled (Ctrl+W)"       ui_key ctrl+w
ui_expect_new "Document closed" "an untitled design"
# The new untitled design starts with its Component1 active, as every new
# design does (mitcad#898); an import opens with the root active instead
# (mitcad#426).
ui_expect_new "Opened the new design with Component1 active" "the new design has Component1 active"
tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -q "Opened with the root active" &&
  ui_fail "the new design after Close opened with the root active"
save_as_elsewhere "$NUTS/nut.mitcad"
ui_focus_main
ui_expect_new "Project indicator: not in a project" "a loose file"
ui_mark
# Save with Description is for a project's designs only (mitcad#2634): off
# for a loose design, so Save to Project is reached from the search.
ui_step "save to project (search)"       ui_command "Save to Project"
ui_expect_new "Project picker Save to Project: a place, reading the projects" "the command opens the project picker"
ui_focus_dialog '^Save to Project$'
ui_step "another folder (Alt+A)"         ui_key alt+a
ui_expect_new "Project picker Save to Project: another folder" "the folder dialog instead"
ui_step "the project's folder"           type_path "Choose a Project Folder" "$ROBOT"
ui_expect_new "Save to Project: $ROBOT/nut.mitcad saved in $ROBOT" "saved in the project" 20
ui_focus_main
[ -f "$NUTS/nut.mitcad" ] || ui_fail "the file it came from is gone"
echo "ok   the file it came from stays"
expect_git "$ROBOT" "log -1 --format=%s" "Save nut.mitcad" "recorded in the project"
ui_expect_new "Project indicator: Robot arm, local, v1" "the indicator: Robot arm"

echo "--- Insert Component: a design chosen in the project picker (mitcad#176)"
# One more design in each project, committed with git, and one outside.
cp "$WORK/block.mitcad" "$ROBOT/plate.mitcad"
in_git "$ROBOT" add plate.mitcad
in_git "$ROBOT" commit -qm "Add plate.mitcad"
cp "$WORK/block.mitcad" "$GEAR/pin.mitcad"
in_git "$GEAR" add pin.mitcad
in_git "$GEAR" commit -qm "Add pin.mitcad"
# nut.mitcad began as a new design, with its Component1 active
# (mitcad#898): the component goes into Component1, which takes components
# (mitcad#421).
ui_mark
ui_step "insert component (search)"      ui_command "Insert Component"
ui_expect_new "Project picker Insert from a Project: a design, reading the projects" "the project picker"
listed=$(picker_listed "Insert from a Project")
case "$listed" in
"Project picker Insert from a Project: "*" projects: $robot (local)"*) echo "ok   the current project first" ;;
*) ui_fail "the current project is not first: $listed" ;;
esac
ui_focus_dialog '^Insert from a Project$'
ui_expect_new "Project picker row $robot/plate.mitcad at " "the current project expanded"
tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -q "^Project picker row $robot/nut\.mitcad at " &&
  ui_fail "the open design is offered"
echo "ok   the open design is not offered"
ui_step "a design of the project"        ui_click_logged "Project picker row $robot/plate.mitcad"
ui_expect_new "Project picker selected $robot/plate.mitcad" "selected"
ui_step "insert (Enter)"                 ui_key Return
ui_expect_new "Project picker Insert from a Project: chose $ROBOT/plate.mitcad" "chosen in the picker"
ui_focus_dialog '^Insert Component$'
ui_step "linked (Enter)"                 ui_key Return
ui_focus_main
ui_expect_new "(linked) from plate.mitcad" "inserted, linked"
ui_mark
ui_step "insert component (search)"      ui_command "Insert Component"
listed=$(picker_listed "Insert from a Project")
ui_focus_dialog '^Insert from a Project$'
ui_step "another project"                ui_click_logged "Project picker row $gear"
ui_step "its designs (+)"                ui_key plus
ui_sync
ui_step "its design"                     ui_click_logged "Project picker row $gear/pin.mitcad"
ui_expect_new "Project picker selected $gear/pin.mitcad" "a design of another project"
ui_step "insert (Enter)"                 ui_key Return
ui_expect_new "Project picker Insert from a Project: chose $GEAR/pin.mitcad" "chosen in the picker"
ui_focus_dialog '^Insert Component$'
ui_step "a copy (Alt+C)"                 ui_key alt+c
ui_focus_main
ui_expect_new "(copy) from pin.mitcad" "inserted as a copy"
ui_mark
ui_step "insert component (search)"      ui_command "Insert Component"
ui_expect_new "Project picker Insert from a Project: a design, reading the projects" "the project picker"
ui_focus_dialog '^Insert from a Project$'
ui_step "another file (Alt+A)"           ui_key alt+a
ui_expect_new "Project picker Insert from a Project: another file" "the file dialog instead"
ui_step "a design's file"                type_path "Insert Component" "$WORK/block.mitcad"
ui_focus_dialog '^Insert Component$'
ui_step "linked (Enter)"                 ui_key Return
ui_focus_main
ui_expect_new "(linked) from block.mitcad" "inserted from the file dialog"
# Several designs at once (mitcad#5090): the picker shows the projects the
# earlier openings read at once and reads them again behind them (the two
# designs committed now come with that read); Ctrl+click chooses a second
# design; one Linked or Copy question for both; one undo step; both
# components in the Browser.
cp "$WORK/block.mitcad" "$ROBOT/bracket.mitcad"
cp "$WORK/block.mitcad" "$ROBOT/washer.mitcad"
in_git "$ROBOT" add bracket.mitcad washer.mitcad
in_git "$ROBOT" commit -qm "Add bracket.mitcad and washer.mitcad"
ui_mark
ui_step "insert component (search)"      ui_command "Insert Component"
ui_expect_new "Project picker Insert from a Project: shown from earlier reads, " "the projects shown at once"
ui_expect_new "Project picker Insert from a Project: projects read in " "read again behind them" 20
ui_focus_dialog '^Insert from a Project$'
ui_expect_new "Project picker row $robot/washer.mitcad at " "the designs committed meanwhile listed" 20
ui_step "a design of the project"        ui_click_logged "Project picker row $robot/bracket.mitcad"
ui_expect_new "Project picker chosen 1: $robot/bracket.mitcad" "one design chosen"
ui_step "another one (Ctrl+click)"       ctrl_click_logged "Project picker row $robot/washer.mitcad"
ui_expect_new "Project picker chosen 2: $robot/bracket.mitcad | $robot/washer.mitcad" "two designs chosen"
ui_step "insert (Enter)"                 ui_key Return
ui_expect_new "Project picker Insert from a Project: chose 2 designs: $ROBOT/bracket.mitcad | $ROBOT/washer.mitcad" \
  "both chosen in the picker"
ui_expect_new "Insert Component asked: 2 designs: bracket.mitcad, washer.mitcad" "one question for both"
ui_focus_dialog '^Insert Component$'
ui_step "linked (Enter)"                 ui_key Return
ui_focus_main
ui_expect_new "Insert Component: 2 of 2 designs in: bracket.mitcad, washer.mitcad" "both inserted" 30
ui_expect_new "(linked) from washer.mitcad" "linked"
ui_expect_new "Insert Component: one undo step: Insert 2 components" "one undo step"
asked=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -c "^Insert Component asked: ")
[ "$asked" = 1 ] || ui_fail "Linked or Copy asked $asked times for two designs"
echo "ok   Linked or Copy asked once"
for part in bracket washer; do
  at=$(ui_logged_at "Browser Root/Component1:1/$part:1") || ui_failed_within "$at"
  echo "ok   $part:1 in the Browser"
done
ui_key ctrl+q
ui_focus_dialog '^MitCad$'
# Don't Save ends the app: no ui_step, whose sync key may come after the
# app is gone (a late xdotool on a busy machine) and whose crash check then
# took the normal end for a crash (mitcad#825); expect_exit checks the end.
ui_key d
expect_exit "don't save (D): exited"

ui_finish "UI project test: Save to Project, Insert Component"
